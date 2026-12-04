//! Essay grading (ADR 0025): one claimed answer, one provider call with the
//! board's criteria, and a grade validated by `learning_domain::essay`.

use crate::{Ollama, OllamaError, OpenAi, OpenAiError, laboratory::OPENAI_DEADLINE};
use learning_domain::essay::{EssayGrade, EssayPrompt, messages, parse_grade};
use serde::Deserialize;
use serde_json::Value;
use std::{future::Future, time::Duration};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Job {
    pub answer_id: String,
    pub lease: String,
    pub answer: String,
    pub document: EssayPrompt,
    pub provider: String,
    pub provider_model: String,
    pub provider_digest: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Completed(EssayGrade),
    ProviderUnavailable,
    InvalidOutput,
}

impl Outcome {
    pub fn database_status(&self) -> &'static str {
        match self {
            Self::Completed(_) => "completed",
            Self::ProviderUnavailable => "provider_unavailable",
            Self::InvalidOutput => "invalid_output",
        }
    }
}

pub enum ProviderFailure {
    Unavailable,
    InvalidResponse,
}

pub trait GradingProvider {
    fn deadline(&self) -> Duration {
        crate::PROVIDER_DEADLINE
    }

    fn grade(
        &self,
        model: &str,
        digest: &str,
        system: &str,
        user: &str,
        schema: &Value,
    ) -> impl Future<Output = Result<String, ProviderFailure>>;
}

impl GradingProvider for Ollama {
    async fn grade(
        &self,
        model: &str,
        digest: &str,
        system: &str,
        user: &str,
        schema: &Value,
    ) -> Result<String, ProviderFailure> {
        self.generate(model, digest, system, user, schema)
            .await
            .map_err(|error| match error {
                OllamaError::InvalidResponse => ProviderFailure::InvalidResponse,
                _ => ProviderFailure::Unavailable,
            })
    }
}

impl GradingProvider for OpenAi {
    fn deadline(&self) -> Duration {
        OPENAI_DEADLINE
    }

    async fn grade(
        &self,
        model: &str,
        digest: &str,
        system: &str,
        user: &str,
        schema: &Value,
    ) -> Result<String, ProviderFailure> {
        self.generate(model, digest, system, user, schema)
            .await
            .map_err(|error| match error {
                OpenAiError::InvalidResponse => ProviderFailure::InvalidResponse,
                _ => ProviderFailure::Unavailable,
            })
    }
}

pub async fn grade(provider: &impl GradingProvider, job: &Job) -> Outcome {
    if job.document.validate().is_err() {
        return Outcome::InvalidOutput;
    }
    let built = messages(&job.document, &job.answer);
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
    match parse_grade(&job.document, &raw) {
        Ok(grade) => Outcome::Completed(grade),
        Err(_) => Outcome::InvalidOutput,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct Fixed {
        reply: Result<&'static str, bool>,
        seen: Mutex<Option<String>>,
    }

    impl GradingProvider for Fixed {
        async fn grade(
            &self,
            _model: &str,
            _digest: &str,
            _system: &str,
            user: &str,
            _schema: &Value,
        ) -> Result<String, ProviderFailure> {
            *self.seen.lock().unwrap() = Some(user.to_owned());
            match self.reply {
                Ok(text) => Ok(text.to_owned()),
                Err(true) => Err(ProviderFailure::InvalidResponse),
                Err(false) => Err(ProviderFailure::Unavailable),
            }
        }
    }

    fn job() -> Job {
        let document: EssayPrompt = serde_json::from_str(include_str!(
            "../../../content/programs/concursos/analista-ti/essays/governanca-de-dados.pt-BR.json"
        ))
        .unwrap();
        Job {
            answer_id: "a".into(),
            lease: "l".into(),
            answer: "Governança de dados é ...".into(),
            document,
            provider: "ollama".into(),
            provider_model: "m".into(),
            provider_digest: "d".into(),
        }
    }

    fn provider(reply: Result<&'static str, bool>) -> Fixed {
        Fixed {
            reply,
            seen: Mutex::new(None),
        }
    }

    #[tokio::test]
    async fn a_valid_reply_becomes_a_grade() {
        let fixed = provider(Ok(r#"{"criteria":[
            {"id":"estrutura","score":8,"comment":"Boa estrutura."},
            {"id":"conceito","score":7.5,"comment":"Conceito correto."},
            {"id":"principios","score":5,"comment":"Faltou explicar o segundo princípio."},
            {"id":"compartilhamento","score":10,"comment":"Medida adequada."}],
            "summary":"Bom texto."}"#));
        let Outcome::Completed(grade) = grade(&fixed, &job()).await else {
            panic!("expected a grade");
        };
        assert_eq!(grade.total_tenths(), 305);
        assert!(
            fixed
                .seen
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .contains("Governança de dados é")
        );
    }

    #[tokio::test]
    async fn invalid_or_missing_replies_fail_safely() {
        let over = provider(Ok(r#"{"criteria":[
            {"id":"estrutura","score":11,"comment":"a"},{"id":"conceito","score":1,"comment":"b"},
            {"id":"principios","score":1,"comment":"c"},{"id":"compartilhamento","score":1,"comment":"d"}],
            "summary":"e"}"#));
        assert_eq!(grade(&over, &job()).await, Outcome::InvalidOutput);
        assert_eq!(
            grade(&provider(Err(true)), &job()).await,
            Outcome::InvalidOutput
        );
        assert_eq!(
            grade(&provider(Err(false)), &job()).await,
            Outcome::ProviderUnavailable
        );
    }
}
