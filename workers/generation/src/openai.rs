//! OpenAI Chat Completions adapter for pinned, dated model snapshots.

use reqwest::{Client, RequestBuilder};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fmt, time::Duration};
use url::Url;

const SCHEMA_LIMIT: usize = 32 * 1024;
const PROMPT_LIMIT: usize = 64 * 1024;
const RESPONSE_LIMIT: usize = 256 * 1024;
const MAX_COMPLETION_TOKENS: u32 = 16_000;
const PRODUCTION_ORIGIN: &str = "https://api.openai.com/v1/";

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Configuration,
    Transport,
    PinMismatch,
    InvalidResponse,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Configuration => "configuration",
            Self::Transport => "transport",
            Self::PinMismatch => "pin_mismatch",
            Self::InvalidResponse => "invalid_response",
        })
    }
}

/// Registry digest that binds an OpenAI snapshot ID.
pub fn snapshot_digest(model: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(format!("openai-model:{model}").as_bytes())
    )
}

/// A dated snapshot such as `gpt-5.5-2026-04-23`. Moving aliases are refused.
pub fn valid_snapshot(model: &str) -> bool {
    let Some((family, date)) = model.rsplit_once('-').and_then(|(rest, day)| {
        let (rest, month) = rest.rsplit_once('-')?;
        let (family, year) = rest.rsplit_once('-')?;
        Some((family, format!("{year}-{month}-{day}")))
    }) else {
        return false;
    };
    let bytes = date.as_bytes();
    model.len() <= 128
        && !family.is_empty()
        && family
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b".-".contains(&byte))
        && bytes.len() == 10
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            4 | 7 => *byte == b'-',
            _ => byte.is_ascii_digit(),
        })
}

pub struct OpenAi {
    client: Client,
    origin: Url,
    key: String,
}

impl fmt::Debug for OpenAi {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("OpenAi { key: [redacted] }")
    }
}

#[derive(Serialize)]
struct Message<'a> {
    role: &'static str,
    content: &'a str,
}

impl OpenAi {
    pub fn new(key: String, timeout: Duration) -> Result<Self, Error> {
        Self::with_origin(PRODUCTION_ORIGIN, key, timeout)
    }

    /// Tests use a loopback origin. Production always uses the fixed HTTPS API.
    pub fn with_origin(origin: &str, key: String, timeout: Duration) -> Result<Self, Error> {
        let origin = Url::parse(origin).map_err(|_| Error::Configuration)?;
        let loopback = origin.scheme() == "http"
            && matches!(origin.host_str(), Some("127.0.0.1") | Some("[::1]"));
        if !(origin.as_str() == PRODUCTION_ORIGIN || loopback)
            || !origin.path().ends_with('/')
            || key.len() < 20
            || key.len() > 512
            || !key.bytes().all(|byte| byte.is_ascii_graphic())
        {
            return Err(Error::Configuration);
        }
        let client = Client::builder()
            .timeout(timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| Error::Configuration)?;
        Ok(Self {
            client,
            origin,
            key,
        })
    }

    fn authorized(&self, request: RequestBuilder) -> RequestBuilder {
        request.bearer_auth(&self.key)
    }

    pub async fn generate(
        &self,
        model: &str,
        digest: &str,
        system: &str,
        user: &str,
        schema: &Value,
    ) -> Result<String, Error> {
        if !valid_snapshot(model)
            || digest != snapshot_digest(model)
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
        self.verify_pin(model).await?;
        let body = json!({
            "model": model,
            "messages": [
                Message { role: "system", content: system },
                Message { role: "user", content: user },
            ],
            "response_format": {
                "type": "json_schema",
                "json_schema": {"name": "matrix_output", "strict": true, "schema": schema}
            },
            "max_completion_tokens": MAX_COMPLETION_TOKENS,
            "store": false,
        });
        let endpoint = self
            .origin
            .join("chat/completions")
            .map_err(|_| Error::Configuration)?;
        let response = bounded(self.authorized(self.client.post(endpoint).json(&body))).await;
        // The snapshot must still exist under the same ID after inference.
        self.verify_pin(model).await?;
        parse_chat(model, &response?)
    }

    async fn verify_pin(&self, model: &str) -> Result<(), Error> {
        let endpoint = self
            .origin
            .join(&format!("models/{model}"))
            .map_err(|_| Error::Configuration)?;
        let body = bounded(self.authorized(self.client.get(endpoint))).await?;
        let value: Value = serde_json::from_slice(&body).map_err(|_| Error::InvalidResponse)?;
        if value.get("id").and_then(Value::as_str) != Some(model) {
            return Err(Error::PinMismatch);
        }
        Ok(())
    }
}

async fn bounded(request: RequestBuilder) -> Result<Vec<u8>, Error> {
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
    if root.get("model").and_then(Value::as_str) != Some(model) {
        return Err(Error::PinMismatch);
    }
    let choices = root
        .get("choices")
        .and_then(Value::as_array)
        .ok_or(Error::InvalidResponse)?;
    let [choice] = choices.as_slice() else {
        return Err(Error::InvalidResponse);
    };
    let message = choice.get("message").ok_or(Error::InvalidResponse)?;
    if choice.get("finish_reason").and_then(Value::as_str) != Some("stop")
        || message.get("role").and_then(Value::as_str) != Some("assistant")
        || message
            .get("refusal")
            .is_some_and(|refusal| !refusal.is_null())
        || message
            .get("tool_calls")
            .is_some_and(|calls| !calls.is_null())
    {
        return Err(Error::InvalidResponse);
    }
    message
        .get("content")
        .and_then(Value::as_str)
        .filter(|content| !content.is_empty())
        .map(str::to_owned)
        .ok_or(Error::InvalidResponse)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        Json, Router,
        extract::{Path, State},
        http::{HeaderMap, StatusCode},
        routing::{get, post},
    };
    use std::sync::{Arc, Mutex};

    const MODEL: &str = "gpt-5.5-2026-04-23";
    const KEY: &str = "sk-test-0123456789abcdefghij";

    #[derive(Clone)]
    struct Fake {
        reply: Value,
        listed: &'static str,
        requests: Arc<Mutex<Vec<Value>>>,
    }

    fn authorized(headers: &HeaderMap) -> bool {
        headers
            .get("authorization")
            .and_then(|value| value.to_str().ok())
            == Some(&format!("Bearer {KEY}"))
    }

    async fn model(
        State(state): State<Fake>,
        Path(id): Path<String>,
        headers: HeaderMap,
    ) -> (StatusCode, Json<Value>) {
        if !authorized(&headers) {
            return (StatusCode::UNAUTHORIZED, Json(json!({})));
        }
        let _ = id;
        (
            StatusCode::OK,
            Json(json!({"id": state.listed, "object": "model"})),
        )
    }

    async fn chat(
        State(state): State<Fake>,
        headers: HeaderMap,
        Json(body): Json<Value>,
    ) -> (StatusCode, Json<Value>) {
        if !authorized(&headers) {
            return (StatusCode::UNAUTHORIZED, Json(json!({})));
        }
        state.requests.lock().unwrap().push(body);
        (StatusCode::OK, Json(state.reply))
    }

    async fn serve(state: Fake) -> String {
        let application = Router::new()
            .route("/v1/models/{id}", get(model))
            .route("/v1/chat/completions", post(chat))
            .with_state(state);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, application).await.unwrap() });
        format!("http://{address}/v1/")
    }

    fn reply(content: &str) -> Value {
        json!({
            "id": "chatcmpl-test", "object": "chat.completion", "model": MODEL,
            "choices": [{"index": 0, "finish_reason": "stop",
                "message": {"role": "assistant", "content": content, "refusal": null, "annotations": []}}],
            "usage": {"total_tokens": 10}
        })
    }

    fn schema() -> Value {
        json!({"type": "object", "additionalProperties": false,
            "required": ["answer"], "properties": {"answer": {"type": "string"}}})
    }

    async fn client(reply: Value, listed: &'static str) -> (OpenAi, Arc<Mutex<Vec<Value>>>) {
        let requests = Arc::new(Mutex::new(Vec::new()));
        let origin = serve(Fake {
            reply,
            listed,
            requests: requests.clone(),
        })
        .await;
        (
            OpenAi::with_origin(&origin, KEY.into(), Duration::from_secs(5)).unwrap(),
            requests,
        )
    }

    #[test]
    fn snapshots_must_be_dated_and_origins_fixed_or_loopback() {
        assert!(valid_snapshot("gpt-5.5-2026-04-23"));
        assert!(valid_snapshot("gpt-5.4-mini-2026-03-17"));
        for alias in [
            "gpt-5.5",
            "gpt-6-sol",
            "gpt-5.5-2026-4-23",
            "GPT-5.5-2026-04-23",
            "",
        ] {
            assert!(!valid_snapshot(alias), "accepted {alias}");
        }
        assert_eq!(snapshot_digest(MODEL).len(), 64);
        for origin in [
            "https://example.com/v1/",
            "http://10.0.0.1/v1/",
            "https://api.openai.com/v2/",
        ] {
            assert_eq!(
                OpenAi::with_origin(origin, KEY.into(), Duration::from_secs(1)).unwrap_err(),
                Error::Configuration
            );
        }
        assert!(OpenAi::new(KEY.into(), Duration::from_secs(1)).is_ok());
        assert_eq!(
            OpenAi::new("short".into(), Duration::from_secs(1)).unwrap_err(),
            Error::Configuration
        );
        assert!(
            !format!(
                "{:?}",
                OpenAi::new(KEY.into(), Duration::from_secs(1)).unwrap()
            )
            .contains(KEY)
        );
    }

    #[tokio::test]
    async fn sends_strict_structured_request_without_storage_and_returns_content() {
        let (openai, requests) = client(reply("{\"answer\":\"ok\"}"), MODEL).await;
        let content = openai
            .generate(MODEL, &snapshot_digest(MODEL), "system", "user", &schema())
            .await
            .unwrap();
        assert_eq!(content, "{\"answer\":\"ok\"}");
        let request = requests.lock().unwrap()[0].clone();
        assert_eq!(request["model"], MODEL);
        assert_eq!(request["store"], false);
        assert_eq!(request["response_format"]["json_schema"]["strict"], true);
        assert_eq!(request["messages"][0]["role"], "system");
        assert_eq!(request["messages"][1]["content"], "user");
    }

    #[tokio::test]
    async fn rejects_pin_mismatch_refusal_and_unfinished_output() {
        let digest = snapshot_digest(MODEL);
        let (moved, _) = client(reply("{}"), "gpt-5.5-2026-06-01").await;
        assert_eq!(
            moved
                .generate(MODEL, &digest, "s", "u", &schema())
                .await
                .unwrap_err(),
            Error::PinMismatch
        );

        let mut other_model = reply("{}");
        other_model["model"] = json!("gpt-5.5-2026-06-01");
        let (swapped, _) = client(other_model, MODEL).await;
        assert_eq!(
            swapped
                .generate(MODEL, &digest, "s", "u", &schema())
                .await
                .unwrap_err(),
            Error::PinMismatch
        );

        let mut refused = reply("");
        refused["choices"][0]["message"]["refusal"] = json!("cannot help");
        let (refusing, _) = client(refused, MODEL).await;
        assert_eq!(
            refusing
                .generate(MODEL, &digest, "s", "u", &schema())
                .await
                .unwrap_err(),
            Error::InvalidResponse
        );

        let mut truncated = reply("{\"answer\":");
        truncated["choices"][0]["finish_reason"] = json!("length");
        let (cut, _) = client(truncated, MODEL).await;
        assert_eq!(
            cut.generate(MODEL, &digest, "s", "u", &schema())
                .await
                .unwrap_err(),
            Error::InvalidResponse
        );

        let (ok, requests) = client(reply("{}"), MODEL).await;
        assert_eq!(
            ok.generate(MODEL, &"0".repeat(64), "s", "u", &schema())
                .await
                .unwrap_err(),
            Error::Configuration
        );
        assert_eq!(
            ok.generate("gpt-5.5", &snapshot_digest("gpt-5.5"), "s", "u", &schema())
                .await
                .unwrap_err(),
            Error::Configuration
        );
        assert!(
            requests.lock().unwrap().is_empty(),
            "invalid configuration must not reach the provider"
        );
    }
}
