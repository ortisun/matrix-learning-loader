//! Laboratory draft generation: one claimed job, one provider call, one
//! composed document validated by the studio parser before it is stored.

use crate::{Ollama, OllamaError, OpenAi, OpenAiError, PROVIDER_DEADLINE};
use std::time::Duration;

/// Hosted reasoning models need longer than the local default, but must still
/// finish inside the two-minute job lease.
pub const OPENAI_DEADLINE: Duration = Duration::from_secs(90);
use learning_domain::agent_tools::LessonSource;
use learning_lab::generated::{self, Proposal, Scope};
use serde::Deserialize;
use std::future::Future;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Job {
    pub request_id: String,
    pub lease: String,
    pub locale: String,
    pub objective: String,
    pub source: String,
    pub code: String,
    pub provider: String,
    pub provider_model: String,
    pub provider_digest: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Canonical scenario document text accepted by `Document::load`.
    Completed(String),
    ProviderUnavailable,
    InvalidOutput,
    /// The registered lesson tool refused or failed; no provider call was made.
    SourceUnavailable,
}

impl Outcome {
    pub fn database_status(&self) -> &'static str {
        match self {
            Self::Completed(_) => "completed",
            Self::ProviderUnavailable => "provider_unavailable",
            Self::InvalidOutput => "invalid_output",
            Self::SourceUnavailable => "unavailable",
        }
    }
}

pub enum ProviderFailure {
    Unavailable,
    InvalidResponse,
}

pub trait DraftProvider {
    fn deadline(&self) -> Duration {
        PROVIDER_DEADLINE
    }

    fn propose(
        &self,
        model: &str,
        digest: &str,
        prompt: &generated::Prompt,
    ) -> impl Future<Output = Result<String, ProviderFailure>>;
}

impl DraftProvider for Ollama {
    async fn propose(
        &self,
        model: &str,
        digest: &str,
        prompt: &generated::Prompt,
    ) -> Result<String, ProviderFailure> {
        self.generate(model, digest, &prompt.system, &prompt.user, &prompt.schema)
            .await
            .map_err(|error| match error {
                OllamaError::InvalidResponse => ProviderFailure::InvalidResponse,
                _ => ProviderFailure::Unavailable,
            })
    }
}

/// `lesson` is the output of the registered `learning.read_approved_lesson`
/// tool for this job's current lease.
impl DraftProvider for OpenAi {
    fn deadline(&self) -> Duration {
        OPENAI_DEADLINE
    }

    async fn propose(
        &self,
        model: &str,
        digest: &str,
        prompt: &generated::Prompt,
    ) -> Result<String, ProviderFailure> {
        self.generate(model, digest, &prompt.system, &prompt.user, &prompt.schema)
            .await
            .map_err(|error| match error {
                OpenAiError::InvalidResponse => ProviderFailure::InvalidResponse,
                _ => ProviderFailure::Unavailable,
            })
    }
}

pub async fn draft(provider: &impl DraftProvider, job: &Job, lesson: &LessonSource) -> Outcome {
    let Ok(prompt) = generated::prompt(&job.locale, &job.objective, &lesson.title, &lesson.excerpt)
    else {
        return Outcome::InvalidOutput;
    };
    let call = provider.propose(&job.provider_model, &job.provider_digest, &prompt);
    let raw = match tokio::time::timeout(provider.deadline(), call).await {
        Ok(Ok(raw)) => raw,
        Ok(Err(ProviderFailure::InvalidResponse)) => return Outcome::InvalidOutput,
        _ => return Outcome::ProviderUnavailable,
    };
    let scope = Scope {
        code: &job.code,
        objective: &job.objective,
        source: &job.source,
        language: &job.locale,
    };
    match Proposal::parse(&raw).and_then(|proposal| proposal.compose(&scope)) {
        Ok(document) => Outcome::Completed(document),
        Err(_) => Outcome::InvalidOutput,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Fake {
        reply: Result<&'static str, bool>,
        calls: AtomicUsize,
    }

    impl DraftProvider for Fake {
        async fn propose(
            &self,
            _model: &str,
            _digest: &str,
            prompt: &generated::Prompt,
        ) -> Result<String, ProviderFailure> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            assert!(prompt.user.contains("Verify a release"));
            match self.reply {
                Ok(text) => Ok(text.to_owned()),
                Err(true) => Err(ProviderFailure::InvalidResponse),
                Err(false) => Err(ProviderFailure::Unavailable),
            }
        }
    }

    fn job() -> Job {
        Job {
            request_id: "00000000-0000-4000-8000-000000000001".into(),
            lease: "00000000-0000-4000-8000-000000000002".into(),
            locale: "en-US".into(),
            objective: "supply-chain-1".into(),
            source: "https://kubernetes.io/docs/tasks/tools/".into(),
            code: "generated-00000000000040008000000000000001".into(),
            provider: "ollama".into(),
            provider_model: "local/model:1".into(),
            provider_digest: "a".repeat(64),
        }
    }

    fn lesson() -> LessonSource {
        LessonSource {
            title: "Verify a release".into(),
            excerpt: "Compare the published digest before installing.".into(),
        }
    }

    const VALID: &str = r#"{"title":"Pick the approved manifest","context":"Two manifests were exported before a change window.","candidates":[{"name":"one.yaml","text":"a: 1\n"},{"name":"two.yaml","text":"a: 2\n"}],"reference":"two.yaml"}"#;

    async fn run(reply: Result<&'static str, bool>) -> Outcome {
        let fake = Fake {
            reply,
            calls: AtomicUsize::new(0),
        };
        let outcome = draft(&fake, &job(), &lesson()).await;
        assert_eq!(fake.calls.load(Ordering::Relaxed), 1);
        outcome
    }

    #[tokio::test]
    async fn valid_proposal_completes_with_the_server_scope() {
        let Outcome::Completed(document) = run(Ok(VALID)).await else {
            panic!("valid proposal was rejected");
        };
        let value: serde_json::Value = serde_json::from_str(&document).unwrap();
        assert_eq!(value["id"], job().code);
        assert_eq!(value["source"], job().source);
        assert_eq!(value["reference_from"], "two.yaml");
    }

    #[tokio::test]
    async fn invalid_or_unavailable_provider_output_is_classified() {
        assert_eq!(run(Ok("{}")).await, Outcome::InvalidOutput);
        assert_eq!(run(Err(true)).await, Outcome::InvalidOutput);
        assert_eq!(run(Err(false)).await, Outcome::ProviderUnavailable);
        assert_eq!(
            Outcome::ProviderUnavailable.database_status(),
            "provider_unavailable"
        );
    }
}
