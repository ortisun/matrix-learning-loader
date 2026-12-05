//! Conversation partner turns (ADR 0027): transcribe a recorded turn when
//! needed, then ask the session's pinned model for the reply, validated by
//! `learning_domain::conversation`.

use crate::{
    OpenAi, OpenAiError,
    essay::{GradingProvider, ProviderFailure},
};
use learning_domain::conversation::{
    Exchange, PartnerReply, messages, parse_reply, scenario, valid_learner_text,
};
use serde::Deserialize;
use std::time::Duration;

/// Recordings can take a while to transcribe; this stays inside the
/// five-minute lease together with the reply.
pub const TRANSCRIPTION_DEADLINE: Duration = Duration::from_secs(150);

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Job {
    pub turn: String,
    pub lease: String,
    pub scenario: String,
    pub target_locale: String,
    pub input_kind: String,
    pub typed_text: Option<String>,
    pub content_type: Option<String>,
    pub provider: String,
    pub provider_model: String,
    pub provider_digest: String,
    pub history: Vec<HistoryItem>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryItem {
    pub learner: Option<String>,
    pub partner: Option<String>,
}

/// What the learner said, as text and, for a recording, its timed words.
#[derive(Debug, PartialEq)]
pub struct Heard {
    pub text: String,
    pub words: Option<String>,
    pub seconds: Option<f32>,
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Completed(Heard, PartnerReply),
    ProviderUnavailable,
    InvalidOutput,
}

impl Outcome {
    pub fn database_status(&self) -> &'static str {
        match self {
            Self::Completed(..) => "completed",
            Self::ProviderUnavailable => "provider_unavailable",
            Self::InvalidOutput => "invalid_output",
        }
    }
}

/// Transcription for voice turns, kept behind a trait so tests can stand in.
pub trait Transcriber {
    fn transcribe(
        &self,
        audio: &[u8],
        content_type: &str,
        language: &str,
    ) -> impl std::future::Future<Output = Result<crate::openai::Transcript, OpenAiError>>;
}

impl Transcriber for OpenAi {
    async fn transcribe(
        &self,
        audio: &[u8],
        content_type: &str,
        language: &str,
    ) -> Result<crate::openai::Transcript, OpenAiError> {
        OpenAi::transcribe(self, audio, content_type, language).await
    }
}

/// Why a turn could not be heard; kept small so `Result` stays cheap.
enum Failure {
    Unavailable,
    Invalid,
}

impl From<Failure> for Outcome {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Unavailable => Self::ProviderUnavailable,
            Failure::Invalid => Self::InvalidOutput,
        }
    }
}

async fn hear(
    job: &Job,
    audio: Option<&[u8]>,
    transcriber: Option<&impl Transcriber>,
) -> Result<Heard, Failure> {
    match job.input_kind.as_str() {
        "text" => {
            let text = job.typed_text.clone().ok_or(Failure::Invalid)?;
            Ok(Heard {
                text,
                words: None,
                seconds: None,
            })
        }
        "voice" => {
            let (Some(audio), Some(content_type), Some(transcriber)) =
                (audio, job.content_type.as_deref(), transcriber)
            else {
                return Err(Failure::Unavailable);
            };
            let language = if job.target_locale == "pt-BR" {
                "pt"
            } else {
                "en"
            };
            let transcript = match tokio::time::timeout(
                TRANSCRIPTION_DEADLINE,
                transcriber.transcribe(audio, content_type, language),
            )
            .await
            {
                Ok(Ok(transcript)) => transcript,
                Ok(Err(OpenAiError::InvalidResponse)) => return Err(Failure::Invalid),
                _ => return Err(Failure::Unavailable),
            };
            let words = serde_json::to_string(&transcript.words).map_err(|_| Failure::Invalid)?;
            Ok(Heard {
                text: transcript.text.trim().to_owned(),
                words: Some(words),
                seconds: Some(transcript.duration),
            })
        }
        _ => Err(Failure::Invalid),
    }
}

/// Process one claimed turn: hear it, then ask the pinned model for a reply.
pub async fn respond(
    provider: &impl GradingProvider,
    transcriber: Option<&impl Transcriber>,
    job: &Job,
    audio: Option<&[u8]>,
) -> Outcome {
    let Some(scenario) = scenario(&job.scenario) else {
        return Outcome::InvalidOutput;
    };
    if scenario.target != job.target_locale {
        return Outcome::InvalidOutput;
    }
    let heard = match hear(job, audio, transcriber).await {
        Ok(heard) => heard,
        Err(failure) => return failure.into(),
    };
    if !valid_learner_text(&heard.text) {
        // Silence or an over-long recording cannot be answered.
        return Outcome::InvalidOutput;
    }
    let history: Vec<Exchange> = job
        .history
        .iter()
        .filter_map(|item| {
            Some(Exchange {
                learner: item.learner.clone()?,
                partner: item.partner.clone()?,
            })
        })
        .collect();
    let built = messages(scenario, &history, &heard.text);
    let call = provider.grade(
        &job.provider_model,
        &job.provider_digest,
        &built.system,
        &built.user,
        &built.schema,
    );
    let raw = match tokio::time::timeout(provider.deadline(), call).await {
        Ok(Ok(raw)) => raw,
        Ok(Err(ProviderFailure::InvalidResponse)) => return Outcome::InvalidOutput,
        _ => return Outcome::ProviderUnavailable,
    };
    match parse_reply(&heard.text, &raw) {
        Ok(reply) => Outcome::Completed(heard, reply),
        Err(_) => Outcome::InvalidOutput,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::openai::{TimedWord, Transcript};
    use serde_json::{Value, json};
    use std::cell::RefCell;

    struct Model {
        reply: Result<String, ()>,
        seen: RefCell<Vec<String>>,
    }

    impl GradingProvider for Model {
        async fn grade(
            &self,
            _model: &str,
            _digest: &str,
            _system: &str,
            user: &str,
            _schema: &Value,
        ) -> Result<String, ProviderFailure> {
            self.seen.borrow_mut().push(user.to_owned());
            self.reply
                .clone()
                .map_err(|()| ProviderFailure::Unavailable)
        }
    }

    struct Ear(Result<Transcript, ()>);

    impl Transcriber for Ear {
        async fn transcribe(
            &self,
            _: &[u8],
            _: &str,
            language: &str,
        ) -> Result<Transcript, OpenAiError> {
            assert_eq!(language, "en");
            self.0.clone().map_err(|()| OpenAiError::InvalidResponse)
        }
    }

    fn reply() -> String {
        json!({
            "reply": "Sounds good. When can you start?",
            "reply_translation": "Parece bom. Quando você pode começar?",
            "correction": {"has_error": false, "original": "", "corrected": "", "explanation": ""},
            "vocabulary": [{"term": "start", "meaning": "começar"}]
        })
        .to_string()
    }

    fn job(kind: &str) -> Job {
        serde_json::from_value(json!({
            "turn": "t", "lease": "l", "scenario": "job-interview", "target_locale": "en-US",
            "input_kind": kind, "typed_text": if kind == "text" { json!("I work with Kubernetes.") } else { Value::Null },
            "content_type": if kind == "voice" { json!("audio/webm") } else { Value::Null },
            "provider": "ollama", "provider_model": "m", "provider_digest": "d",
            "history": [{"learner": "Hello", "partner": "Hi there"}, {"learner": null, "partner": null}]
        }))
        .unwrap()
    }

    fn model(reply: Result<String, ()>) -> Model {
        Model {
            reply,
            seen: RefCell::new(Vec::new()),
        }
    }

    #[tokio::test]
    async fn typed_turns_go_straight_to_the_model_with_history() {
        let model = model(Ok(reply()));
        let outcome = respond(&model, None::<&Ear>, &job("text"), None).await;
        let Outcome::Completed(heard, reply) = outcome else {
            panic!("expected a reply");
        };
        assert_eq!(heard.text, "I work with Kubernetes.");
        assert!(heard.words.is_none() && reply.correction.is_none());
        let user: Value = serde_json::from_str(&model.seen.borrow()[0]).unwrap();
        assert_eq!(
            user["conversation"].as_array().unwrap().len(),
            1,
            "incomplete history is skipped"
        );
        assert_eq!(user["learner_last_message"], "I work with Kubernetes.");
    }

    #[tokio::test]
    async fn voice_turns_are_transcribed_first() {
        let ear = Ear(Ok(Transcript {
            text: " I led a migration. ".into(),
            duration: 2.5,
            words: vec![TimedWord {
                word: "I".into(),
                start: 0.0,
                end: 0.2,
            }],
        }));
        let model = model(Ok(reply()));
        let outcome = respond(&model, Some(&ear), &job("voice"), Some(b"audio")).await;
        let Outcome::Completed(heard, _) = outcome else {
            panic!("expected a reply");
        };
        assert_eq!(heard.text, "I led a migration.");
        assert_eq!(heard.seconds, Some(2.5));
        assert!(heard.words.unwrap().contains("\"word\":\"I\""));
    }

    #[tokio::test]
    async fn failures_map_to_the_queue_outcomes() {
        let ok = model(Ok(reply()));
        assert_eq!(
            respond(&ok, None::<&Ear>, &job("voice"), Some(b"a")).await,
            Outcome::ProviderUnavailable,
            "a voice turn needs a transcriber"
        );
        let bad_ear = Ear(Err(()));
        assert_eq!(
            respond(&ok, Some(&bad_ear), &job("voice"), Some(b"a")).await,
            Outcome::InvalidOutput
        );
        assert_eq!(
            respond(&model(Err(())), None::<&Ear>, &job("text"), None).await,
            Outcome::ProviderUnavailable
        );
        assert_eq!(
            respond(&model(Ok("{}".into())), None::<&Ear>, &job("text"), None).await,
            Outcome::InvalidOutput
        );
        let mut wrong = job("text");
        wrong.target_locale = "pt-BR".into();
        assert_eq!(
            respond(&ok, None::<&Ear>, &wrong, None).await,
            Outcome::InvalidOutput
        );
        let silent = Ear(Ok(Transcript {
            text: "   ".into(),
            duration: 1.0,
            words: vec![],
        }));
        assert_eq!(
            respond(&ok, Some(&silent), &job("voice"), Some(b"a")).await,
            Outcome::InvalidOutput
        );
    }
}
