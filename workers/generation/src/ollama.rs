use reqwest::{Client, RequestBuilder, redirect::Policy};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{fmt, net::IpAddr, time::Duration};
use url::{Host, Url};

const RESPONSE_LIMIT: usize = 64 * 1024;
const SCHEMA_LIMIT: usize = 32 * 1024;
const PROMPT_LIMIT: usize = 64 * 1024;
const NUM_CONTEXT: u32 = 4096;
const NUM_PREDICT: u32 = 300;
const STREAM: bool = false;
const THINK: bool = false;
const CHAT_OPTIONS: Options = Options {
    temperature: 0.0,
    num_ctx: NUM_CONTEXT,
    num_predict: NUM_PREDICT,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Configuration,
    Transport,
    PinMismatch,
    InvalidResponse,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::Configuration => "invalid Ollama configuration",
            Self::Transport => "Ollama is unavailable",
            Self::PinMismatch => "Ollama model pin does not match",
            Self::InvalidResponse => "Ollama returned an invalid response",
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for Error {}

pub struct Ollama {
    client: Client,
    origin: Url,
}

impl Ollama {
    pub fn valid_model_pin(model: &str, digest: &str) -> bool {
        valid_model_tag(model)
            && digest.len() == 64
            && digest
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    }

    pub fn evaluation_configuration() -> Value {
        serde_json::json!({
            "protocol": "ollama-chat/1",
            "stream": STREAM,
            "think": THINK,
            "options": CHAT_OPTIONS,
            "deadline_seconds": crate::PROVIDER_DEADLINE.as_secs()
        })
    }

    pub fn new(origin: &str, timeout: Duration) -> Result<Self, Error> {
        if timeout.is_zero() {
            return Err(Error::Configuration);
        }
        let mut origin = Url::parse(origin).map_err(|_| Error::Configuration)?;
        if !matches!(origin.scheme(), "http" | "https")
            || origin.username() != ""
            || origin.password().is_some()
            || origin.query().is_some()
            || origin.fragment().is_some()
            || origin.path() != "/"
            || !loopback_ip(&origin)
        {
            return Err(Error::Configuration);
        }
        origin.set_path("/");
        let client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .timeout(timeout)
            .build()
            .map_err(|_| Error::Configuration)?;
        Ok(Self { client, origin })
    }

    pub async fn generate(
        &self,
        model: &str,
        digest: &str,
        system: &str,
        user: &str,
        schema: &Value,
    ) -> Result<String, Error> {
        validate_generation_input(model, digest, system, user, schema)?;
        self.verify_pin(model, digest).await?;

        let request = ChatRequest {
            model,
            messages: [
                Message {
                    role: "system",
                    content: system,
                },
                Message {
                    role: "user",
                    content: user,
                },
            ],
            format: schema,
            stream: STREAM,
            think: THINK,
            options: CHAT_OPTIONS,
        };
        let endpoint = self
            .origin
            .join("api/chat")
            .map_err(|_| Error::Configuration)?;
        let response = bounded_response(self.client.post(endpoint).json(&request)).await;

        // The model can be replaced while inference is running. Never accept content
        // until the same manifest pin has been observed again after dispatch.
        let final_pin = self.verify_pin(model, digest).await;
        final_pin?;
        parse_chat(model, &response?)
    }

    async fn verify_pin(&self, model: &str, digest: &str) -> Result<(), Error> {
        let endpoint = self
            .origin
            .join("api/tags")
            .map_err(|_| Error::Configuration)?;
        let body = bounded_response(self.client.get(endpoint)).await?;
        let tags: TagsResponse =
            serde_json::from_slice(&body).map_err(|_| Error::InvalidResponse)?;
        let mut matches = tags
            .models
            .iter()
            .filter(|installed| installed.name == model && installed.model == model);
        let Some(installed) = matches.next() else {
            return Err(Error::PinMismatch);
        };
        if matches.next().is_some() || installed.digest != digest {
            return Err(Error::PinMismatch);
        }
        Ok(())
    }
}

fn loopback_ip(url: &Url) -> bool {
    match url.host() {
        Some(Host::Ipv4(address)) => IpAddr::V4(address).is_loopback(),
        Some(Host::Ipv6(address)) => IpAddr::V6(address).is_loopback(),
        _ => false,
    }
}

fn validate_generation_input(
    model: &str,
    digest: &str,
    system: &str,
    user: &str,
    schema: &Value,
) -> Result<(), Error> {
    if !Ollama::valid_model_pin(model, digest)
        || system.is_empty()
        || user.is_empty()
        || system.len() > PROMPT_LIMIT
        || user.len() > PROMPT_LIMIT
        || !schema.is_object()
        || serde_json::to_vec(schema)
            .map_err(|_| Error::Configuration)?
            .len()
            > SCHEMA_LIMIT
    {
        return Err(Error::Configuration);
    }
    Ok(())
}

fn valid_model_tag(model: &str) -> bool {
    if model.len() > 128 || !model.is_ascii() {
        return false;
    }
    let mut parts = model.split(':');
    let Some(repository) = parts.next() else {
        return false;
    };
    let Some(tag) = parts.next() else {
        return false;
    };
    parts.next().is_none()
        && repository.split('/').all(valid_model_component)
        && valid_model_component(tag)
        && !tag.contains("cloud")
}

fn valid_model_component(component: &str) -> bool {
    component
        .bytes()
        .next()
        .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        && component
            .bytes()
            .last()
            .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        && component.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'.' | b'_' | b'-')
        })
}

async fn bounded_response(request: RequestBuilder) -> Result<Vec<u8>, Error> {
    let mut response = request.send().await.map_err(|_| Error::Transport)?;
    if !response.status().is_success() {
        return Err(Error::Transport);
    }
    if response
        .content_length()
        .is_some_and(|length| length > RESPONSE_LIMIT as u64)
    {
        return Err(Error::InvalidResponse);
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| Error::Transport)? {
        if body.len().saturating_add(chunk.len()) > RESPONSE_LIMIT {
            return Err(Error::InvalidResponse);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn parse_chat(model: &str, body: &[u8]) -> Result<String, Error> {
    let root: Value = serde_json::from_slice(body).map_err(|_| Error::InvalidResponse)?;
    let object = root.as_object().ok_or(Error::InvalidResponse)?;
    if object.keys().any(|key| {
        !matches!(
            key.as_str(),
            "model"
                | "created_at"
                | "message"
                | "done"
                | "done_reason"
                | "total_duration"
                | "load_duration"
                | "prompt_eval_count"
                | "prompt_eval_cached_count"
                | "prompt_eval_duration"
                | "eval_count"
                | "eval_duration"
                | "logprobs"
        )
    }) || object.get("model").and_then(Value::as_str) != Some(model)
        || object.get("done").and_then(Value::as_bool) != Some(true)
        || object.get("done_reason").and_then(Value::as_str) != Some("stop")
    {
        return Err(Error::InvalidResponse);
    }
    let message = object
        .get("message")
        .and_then(Value::as_object)
        .ok_or(Error::InvalidResponse)?;
    if message
        .keys()
        .any(|key| !matches!(key.as_str(), "role" | "content" | "thinking" | "tool_calls"))
        || message.get("role").and_then(Value::as_str) != Some("assistant")
        || message
            .get("thinking")
            .is_some_and(|thinking| !thinking.is_null() && thinking.as_str() != Some(""))
        || message.get("tool_calls").is_some_and(|tool_calls| {
            !tool_calls.is_null()
                && !tool_calls
                    .as_array()
                    .is_some_and(|invocations| invocations.is_empty())
        })
    {
        return Err(Error::InvalidResponse);
    }
    let content = message
        .get("content")
        .and_then(Value::as_str)
        .filter(|content| !content.is_empty())
        .ok_or(Error::InvalidResponse)?;
    serde_json::from_str::<Value>(content).map_err(|_| Error::InvalidResponse)?;
    Ok(content.to_owned())
}

#[derive(Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    messages: [Message<'a>; 2],
    format: &'a Value,
    stream: bool,
    think: bool,
    options: Options,
}

#[derive(Serialize)]
struct Message<'a> {
    role: &'static str,
    content: &'a str,
}

#[derive(Serialize)]
struct Options {
    temperature: f32,
    num_ctx: u32,
    num_predict: u32,
}

#[derive(Deserialize)]
struct TagsResponse {
    models: Vec<InstalledModel>,
}

#[derive(Deserialize)]
struct InstalledModel {
    name: String,
    model: String,
    digest: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        Json, Router,
        extract::State,
        routing::{get, post},
    };
    use serde_json::json;
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    };

    const MODEL: &str = "qwen2.5:0.5b";

    #[derive(Clone)]
    struct FakeOllama {
        chat: Value,
        expected_digest: String,
        final_digest: String,
        tag_calls: Arc<AtomicUsize>,
        requests: Arc<Mutex<Vec<Value>>>,
    }

    impl FakeOllama {
        fn stable(chat: Value) -> Self {
            let digest = "a".repeat(64);
            Self {
                chat,
                expected_digest: digest.clone(),
                final_digest: digest,
                tag_calls: Arc::new(AtomicUsize::new(0)),
                requests: Arc::new(Mutex::new(Vec::new())),
            }
        }
    }

    async fn tags(State(state): State<FakeOllama>) -> Json<Value> {
        let call = state.tag_calls.fetch_add(1, Ordering::SeqCst);
        let digest = if call == 0 {
            &state.expected_digest
        } else {
            &state.final_digest
        };
        Json(json!({
            "models": [{
                "name": MODEL,
                "model": MODEL,
                "digest": digest,
                "size": 400
            }]
        }))
    }

    async fn chat(State(state): State<FakeOllama>, Json(body): Json<Value>) -> Json<Value> {
        state.requests.lock().unwrap().push(body);
        Json(state.chat)
    }

    async fn serve(state: FakeOllama) -> (String, tokio::task::JoinHandle<()>) {
        let application = Router::new()
            .route("/api/tags", get(tags))
            .route("/api/chat", post(chat))
            .with_state(state);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let task = tokio::spawn(async move {
            axum::serve(listener, application).await.unwrap();
        });
        (format!("http://{address}/"), task)
    }

    fn schema() -> Value {
        json!({
            "type": "object",
            "properties": {"answer": {"type": "string"}},
            "required": ["answer"]
        })
    }

    fn success() -> Value {
        json!({
            "model": MODEL,
            "message": {
                "role": "assistant",
                "content": "{\"answer\":\"ok\"}",
                "thinking": "",
                "tool_calls": []
            },
            "done": true,
            "done_reason": "stop",
            "eval_count": 8
        })
    }

    #[test]
    fn origin_requires_an_ip_literal_loopback_root() {
        for origin in [
            "http://localhost:11434/",
            "http://10.0.0.4:11434/",
            "http://127.0.0.1:11434/prefix/",
            "http://user@127.0.0.1:11434/",
            "ftp://127.0.0.1:11434/",
        ] {
            assert!(matches!(
                Ollama::new(origin, Duration::from_secs(1)),
                Err(Error::Configuration)
            ));
        }
        assert!(Ollama::new("http://127.0.0.1:11434/", Duration::from_secs(1)).is_ok());
        assert!(Ollama::new("http://[::1]:11434/", Duration::from_secs(1)).is_ok());
    }

    #[tokio::test]
    async fn sends_separate_messages_and_a_bounded_deterministic_schema_request() {
        let state = FakeOllama::stable(success());
        let observations = state.clone();
        let (origin, server) = serve(state).await;
        let adapter = Ollama::new(&origin, Duration::from_secs(2)).unwrap();

        let output = adapter
            .generate(
                MODEL,
                &"a".repeat(64),
                "system instruction",
                "user evidence",
                &schema(),
            )
            .await
            .unwrap();

        assert_eq!(output, "{\"answer\":\"ok\"}");
        assert_eq!(observations.tag_calls.load(Ordering::SeqCst), 2);
        let requests = observations.requests.lock().unwrap();
        let request = requests.first().unwrap();
        assert_eq!(request["model"], MODEL);
        assert_eq!(
            request["messages"][0],
            json!({"role":"system","content":"system instruction"})
        );
        assert_eq!(
            request["messages"][1],
            json!({"role":"user","content":"user evidence"})
        );
        assert_eq!(request["format"], schema());
        assert_eq!(request["stream"], false);
        assert_eq!(request["think"], false);
        assert_eq!(request["options"]["num_predict"], 300);
        assert_eq!(request["options"]["num_ctx"], 4096);
        assert_eq!(request["options"]["temperature"].as_f64(), Some(0.0));
        assert!(request.get("tools").is_none());
        server.abort();
    }

    #[tokio::test]
    async fn rejects_a_model_replaced_during_generation() {
        let mut state = FakeOllama::stable(success());
        state.final_digest = "b".repeat(64);
        let (origin, server) = serve(state).await;
        let adapter = Ollama::new(&origin, Duration::from_secs(2)).unwrap();

        let result = adapter
            .generate(MODEL, &"a".repeat(64), "system", "user", &schema())
            .await;

        assert_eq!(result, Err(Error::PinMismatch));
        server.abort();
    }

    #[tokio::test]
    async fn rejects_incomplete_tool_and_non_json_assistant_responses() {
        let invalid = [
            json!({
                "model": "other:1",
                "message": {"role":"assistant","content":"{\"answer\":\"ok\"}"},
                "done": true,
                "done_reason": "stop"
            }),
            json!({
                "model": MODEL,
                "message": {"role":"assistant","content":"{\"answer\":\"ok\"}"},
                "done": false,
                "done_reason": "stop"
            }),
            json!({
                "model": MODEL,
                "message": {"role":"assistant","content":"{\"answer\":\"ok\"}"},
                "done": true,
                "done_reason": "length"
            }),
            json!({
                "model": MODEL,
                "message": {"role":"system","content":"{\"answer\":\"ok\"}"},
                "done": true,
                "done_reason": "stop"
            }),
            json!({
                "model": MODEL,
                "message": {"role":"assistant","content":"{\"answer\":\"ok\"}","tool_calls":[{"function":{"name":"unsafe"}}]},
                "done": true,
                "done_reason": "stop"
            }),
            json!({
                "model": MODEL,
                "message": {"role":"assistant","content":"plain text"},
                "done": true,
                "done_reason": "stop"
            }),
            json!({
                "model": MODEL,
                "message": {"role":"assistant","content":"{\"answer\":\"ok\"}"},
                "done": true,
                "done_reason": "stop",
                "unexpected": "field"
            }),
        ];
        for response in invalid {
            let state = FakeOllama::stable(response);
            let (origin, server) = serve(state).await;
            let adapter = Ollama::new(&origin, Duration::from_secs(2)).unwrap();
            let result = adapter
                .generate(MODEL, &"a".repeat(64), "system", "user", &schema())
                .await;
            assert_eq!(result, Err(Error::InvalidResponse));
            server.abort();
        }
    }

    #[tokio::test]
    async fn rejects_oversized_provider_bodies() {
        let mut response = success();
        response["message"]["content"] =
            Value::String(format!("{{\"answer\":\"{}\"}}", "x".repeat(RESPONSE_LIMIT)));
        let state = FakeOllama::stable(response);
        let (origin, server) = serve(state).await;
        let adapter = Ollama::new(&origin, Duration::from_secs(2)).unwrap();

        let result = adapter
            .generate(MODEL, &"a".repeat(64), "system", "user", &schema())
            .await;

        assert_eq!(result, Err(Error::InvalidResponse));
        server.abort();
    }

    #[tokio::test]
    async fn rejects_noncanonical_model_and_digest_before_transport() {
        let adapter = Ollama::new("http://127.0.0.1:1/", Duration::from_millis(20)).unwrap();
        assert_eq!(
            adapter
                .generate("qwen2.5", &"a".repeat(64), "system", "user", &schema())
                .await,
            Err(Error::Configuration)
        );
        assert_eq!(
            adapter
                .generate(MODEL, &"A".repeat(64), "system", "user", &schema())
                .await,
            Err(Error::Configuration)
        );
        assert_eq!(
            adapter
                .generate(
                    "qwen2.5:mycloud",
                    &"a".repeat(64),
                    "system",
                    "user",
                    &schema()
                )
                .await,
            Err(Error::Configuration)
        );
    }
}
