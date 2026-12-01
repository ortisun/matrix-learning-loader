use generation_worker::{Ollama, OllamaError, PROVIDER_DEADLINE};
use learning_domain::agent_tools::{
    self, READ_APPROVED_PASSAGES_ID, READ_APPROVED_PASSAGES_VERSION, ToolError, ToolInvocation,
};
use learning_domain::generation::{self, Answer, Source};
use learning_telemetry::{ExecutionOutcome, WorkerTelemetry, Workload};
use serde::Deserialize;
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use std::{
    env,
    process::ExitCode,
    time::{Duration, Instant},
};

const DATABASE_TIMEOUT: Duration = Duration::from_secs(5);
const TOOL_AUTHORITY_HORIZON: Duration = Duration::from_secs(35);
const PROVIDER_FINISH_MARGIN: Duration = Duration::from_secs(1);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Job {
    job_id: String,
    lease: String,
    question: String,
    locale: String,
    model_id: String,
    provider_model: String,
    provider_digest: String,
}

enum JobResult {
    Completed(Answer),
    ProviderUnavailable,
    InvalidOutput,
}

enum ProviderFailure {
    Unavailable,
    InvalidResponse,
}

trait GenerationProvider {
    async fn draft(
        &self,
        model: &str,
        digest: &str,
        prompt: &generation::Prompt,
    ) -> Result<String, ProviderFailure>;
}

impl GenerationProvider for Ollama {
    async fn draft(
        &self,
        model: &str,
        digest: &str,
        prompt: &generation::Prompt,
    ) -> Result<String, ProviderFailure> {
        self.generate(model, digest, &prompt.system, &prompt.user, &prompt.schema)
            .await
            .map_err(|error| match error {
                OllamaError::InvalidResponse => ProviderFailure::InvalidResponse,
                _ => ProviderFailure::Unavailable,
            })
    }
}

impl JobResult {
    fn database_result(self) -> Result<(&'static str, Option<String>), &'static str> {
        match self {
            Self::Completed(answer) => serde_json::to_string(&answer)
                .map(|output| ("completed", Some(output)))
                .map_err(|_| "encode-answer"),
            Self::ProviderUnavailable => Ok(("provider_unavailable", None)),
            Self::InvalidOutput => Ok(("invalid_output", None)),
        }
    }
}

async fn answer(
    provider: &impl GenerationProvider,
    job: &Job,
    sources: Result<Vec<Source>, ToolError>,
    dispatch_deadline: tokio::time::Instant,
) -> JobResult {
    let Ok(sources) = sources else {
        return JobResult::InvalidOutput;
    };
    if sources.is_empty() {
        return JobResult::Completed(Answer::insufficient());
    }
    let Ok(prompt) = generation::prompt(&job.locale, &job.question, &sources) else {
        return JobResult::InvalidOutput;
    };
    let now = tokio::time::Instant::now();
    let provider_cutoff = dispatch_deadline
        .checked_sub(PROVIDER_FINISH_MARGIN)
        .unwrap_or(dispatch_deadline);
    if now >= provider_cutoff {
        return JobResult::ProviderUnavailable;
    }
    let provider_deadline = (now + PROVIDER_DEADLINE).min(provider_cutoff);
    let call = provider.draft(&job.provider_model, &job.provider_digest, &prompt);
    match tokio::time::timeout_at(provider_deadline, call).await {
        Ok(Ok(content)) => match generation::validate(&content, &sources) {
            Ok(answer) => JobResult::Completed(answer),
            Err(_) => JobResult::InvalidOutput,
        },
        Ok(Err(ProviderFailure::InvalidResponse)) => JobResult::InvalidOutput,
        _ => JobResult::ProviderUnavailable,
    }
}

async fn once(
    pool: &PgPool,
    provider: &impl GenerationProvider,
    telemetry: &WorkerTelemetry,
) -> Result<&'static str, &'static str> {
    let raw: Option<String> = tokio::time::timeout(
        DATABASE_TIMEOUT,
        sqlx::query_scalar("SELECT retrieval.claim_generation()::text").fetch_one(pool),
    )
    .await
    .map_err(|_| "claim-timeout")?
    .map_err(|_| "claim-database")?;
    let Some(raw) = raw else {
        return Ok("idle");
    };
    let started = Instant::now();
    let result = process_claimed(pool, provider, raw).await;
    telemetry.record(
        Workload::GroundedGeneration,
        execution_outcome(&result),
        started,
    );
    result
}

async fn process_claimed(
    pool: &PgPool,
    provider: &impl GenerationProvider,
    raw: String,
) -> Result<&'static str, &'static str> {
    let job: Job = serde_json::from_str(&raw).map_err(|_| "claim-payload")?;
    if job.model_id.trim().is_empty() {
        return Err("claim-model");
    }
    drop(raw);
    let tool_input = serde_json::json!({"job_id": job.job_id, "lease_id": job.lease}).to_string();
    let invocation = agent_tools::dispatch(
        READ_APPROVED_PASSAGES_ID,
        READ_APPROVED_PASSAGES_VERSION,
        &tool_input,
    )
    .map_err(|_| "tool-input")?;
    let ToolInvocation::ReadApprovedPassages(request) = invocation else {
        return Err("tool-input");
    };
    let descriptor =
        agent_tools::resolve(READ_APPROVED_PASSAGES_ID, READ_APPROVED_PASSAGES_VERSION)
            .map_err(|_| "tool-registry")?;
    let tool_started = tokio::time::Instant::now();
    let dispatch_deadline = tool_started + TOOL_AUTHORITY_HORIZON;
    let raw_sources: Option<String> = tokio::time::timeout(
        descriptor.timeout(),
        sqlx::query_scalar("SELECT retrieval.read_generation_sources($1::uuid,$2::uuid)::text")
            .bind(request.job_id.as_str())
            .bind(request.lease_id.as_str())
            .fetch_one(pool),
    )
    .await
    .map_err(|_| "tool-timeout")?
    .map_err(|_| "tool-database")?;
    let Some(raw_sources) = raw_sources else {
        return Ok("lease-ended");
    };
    let sources = agent_tools::parse_approved_passages_output(&raw_sources);
    let (outcome, payload) = answer(provider, &job, sources, dispatch_deadline)
        .await
        .database_result()?;
    let result: String = tokio::time::timeout(DATABASE_TIMEOUT, async {
        loop {
            let status: String = sqlx::query_scalar(
                "SELECT retrieval.finish_generation($1::uuid,$2::uuid,$3,$4::jsonb)",
            )
            .bind(&job.job_id)
            .bind(&job.lease)
            .bind(outcome)
            .bind(payload.as_deref())
            .fetch_one(pool)
            .await?;
            if status != "busy" {
                return Ok::<_, sqlx::Error>(status);
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .map_err(|_| "finish-timeout")?
    .map_err(|_| "finish-database")?;
    match result.as_str() {
        "completed" | "finished" => Ok(outcome),
        "failed" => Ok("failed"),
        "stale" | "lost" | "expired" | "not_found" => Ok("lease-ended"),
        _ => Err("finish-status"),
    }
}

fn execution_outcome(result: &Result<&'static str, &'static str>) -> ExecutionOutcome {
    match result {
        Ok("completed") => ExecutionOutcome::Succeeded,
        Ok("provider_unavailable" | "invalid_output" | "failed") => ExecutionOutcome::Failed,
        Ok("lease-ended") => ExecutionOutcome::Lost,
        Ok(_) | Err(_) => ExecutionOutcome::Error,
    }
}

async fn run(telemetry: &WorkerTelemetry) -> Result<(), &'static str> {
    let run_once = match env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => false,
        [argument] if argument == "--once" => true,
        _ => return Err("argument"),
    };
    let origin = env::var("RETRIEVAL_GENERATION_OLLAMA_ORIGIN").map_err(|_| "provider-origin")?;
    let ollama = Ollama::new(&origin, PROVIDER_DEADLINE).map_err(|_| "provider-origin")?;
    let database = env::var("DATABASE_URL").map_err(|_| "database-url")?;
    let options = database
        .parse::<PgConnectOptions>()
        .map_err(|_| "database-url")?
        .options([("statement_timeout", "4000")]);
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(DATABASE_TIMEOUT)
        .connect_with(options)
        .await
        .map_err(|_| "database-connect")?;
    loop {
        if telemetry.is_shutting_down() {
            return Ok(());
        }
        let status = once(&pool, &ollama, telemetry).await;
        match status {
            Ok("idle") if !run_once => {
                if telemetry.sleep_or_shutdown(Duration::from_secs(1)).await {
                    return Ok(());
                }
            }
            Ok(outcome) => println!("generation-worker status={outcome}"),
            Err(stage) if run_once => return Err(stage),
            Err(stage) => {
                eprintln!("generation-worker status=error stage={stage}");
                if telemetry.sleep_or_shutdown(Duration::from_secs(2)).await {
                    return Ok(());
                }
            }
        }
        if run_once {
            return Ok(());
        }
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let telemetry = WorkerTelemetry::from_environment("generation-worker");
    let exit_code = match run(&telemetry).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(stage) => {
            eprintln!("generation-worker status=error stage={stage}");
            ExitCode::FAILURE
        }
    };
    telemetry.shutdown().await;
    exit_code
}

#[cfg(test)]
mod tests {
    use super::*;
    use learning_domain::agent_tools::ToolError;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Default)]
    struct FakeProvider {
        calls: AtomicUsize,
    }

    impl GenerationProvider for FakeProvider {
        async fn draft(
            &self,
            _model: &str,
            _digest: &str,
            _prompt: &generation::Prompt,
        ) -> Result<String, ProviderFailure> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            Ok(r#"{"status":"insufficient_evidence","claims":[]}"#.into())
        }
    }

    fn job() -> Job {
        Job {
            job_id: "11111111-1111-4111-8111-111111111111".into(),
            lease: "22222222-2222-4222-8222-222222222222".into(),
            question: "What is approved?".into(),
            locale: "en-US".into(),
            model_id: "verification".into(),
            provider_model: "model".into(),
            provider_digest: "sha256:approved".into(),
        }
    }

    fn source() -> Source {
        Source {
            citation: "S1".into(),
            source_id: "33333333-3333-4333-8333-333333333333".into(),
            revision: 1,
            content_hash: "a".repeat(64),
            title: "Approved title".into(),
            excerpt: "Approved evidence for the grounded draft.".into(),
        }
    }

    #[test]
    fn execution_metrics_classify_generation_acknowledgements() {
        assert!(matches!(
            execution_outcome(&Ok("completed")),
            ExecutionOutcome::Succeeded
        ));
        for outcome in ["provider_unavailable", "invalid_output", "failed"] {
            assert!(matches!(
                execution_outcome(&Ok(outcome)),
                ExecutionOutcome::Failed
            ));
        }
        assert!(matches!(
            execution_outcome(&Ok("lease-ended")),
            ExecutionOutcome::Lost
        ));
        assert!(matches!(
            execution_outcome(&Err("finish-timeout")),
            ExecutionOutcome::Error
        ));
    }

    #[tokio::test]
    async fn empty_tool_output_completes_without_calling_the_provider() {
        let provider = FakeProvider::default();

        let result = answer(
            &provider,
            &job(),
            Ok(Vec::new()),
            tokio::time::Instant::now() + TOOL_AUTHORITY_HORIZON,
        )
        .await;

        assert_eq!(provider.calls.load(Ordering::Relaxed), 0);
        let (outcome, payload) = result.database_result().unwrap();
        assert_eq!(outcome, "completed");
        assert!(payload.unwrap().contains("insufficient_evidence"));
    }

    #[tokio::test]
    async fn rejected_tool_output_fails_without_calling_the_provider() {
        let provider = FakeProvider::default();

        let result = answer(
            &provider,
            &job(),
            Err(ToolError::InvalidOutput),
            tokio::time::Instant::now() + TOOL_AUTHORITY_HORIZON,
        )
        .await;

        assert_eq!(provider.calls.load(Ordering::Relaxed), 0);
        assert_eq!(result.database_result().unwrap(), ("invalid_output", None));
    }

    #[tokio::test]
    async fn expired_tool_authority_fails_without_calling_the_provider() {
        let provider = FakeProvider::default();

        let result = answer(
            &provider,
            &job(),
            Ok(vec![source()]),
            tokio::time::Instant::now() - Duration::from_secs(1),
        )
        .await;

        assert_eq!(provider.calls.load(Ordering::Relaxed), 0);
        assert_eq!(
            result.database_result().unwrap(),
            ("provider_unavailable", None)
        );
    }
}
