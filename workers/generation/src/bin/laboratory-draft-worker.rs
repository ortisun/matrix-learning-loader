use generation_worker::{
    Ollama, PROVIDER_DEADLINE,
    laboratory::{self, Job, Outcome},
};
use learning_domain::agent_tools::{
    self, LessonSource, READ_APPROVED_LESSON, READ_APPROVED_LESSON_ID,
    READ_APPROVED_LESSON_VERSION, ToolError, ToolInvocation,
};
use learning_telemetry::{ExecutionOutcome, WorkerTelemetry, Workload};
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use std::{env, process::ExitCode, time::Duration};

const DATABASE_TIMEOUT: Duration = Duration::from_secs(5);

async fn once(
    pool: &PgPool,
    provider: &Ollama,
    telemetry: &WorkerTelemetry,
) -> Result<&'static str, &'static str> {
    let claimed: Option<String> =
        sqlx::query_scalar("SELECT simulation.claim_scenario_generation()::text")
            .fetch_one(pool)
            .await
            .map_err(|_| "claim")?;
    let Some(claimed) = claimed else {
        return Ok("idle");
    };
    let value: serde_json::Value = serde_json::from_str(&claimed).map_err(|_| "claim-decode")?;
    if value.get("skipped").is_some() {
        return Ok("skipped");
    }
    let job: Job = serde_json::from_value(value).map_err(|_| "claim-decode")?;
    let started = std::time::Instant::now();
    let result = process(pool, provider, &job).await;
    telemetry.record(Workload::LaboratoryGeneration, execution(&result), started);
    result
}

fn execution(result: &Result<&'static str, &'static str>) -> ExecutionOutcome {
    match result {
        Ok("completed") => ExecutionOutcome::Succeeded,
        Ok("provider_unavailable") => ExecutionOutcome::Deferred,
        Ok(_) => ExecutionOutcome::Failed,
        Err("finish-rejected") => ExecutionOutcome::Lost,
        Err(_) => ExecutionOutcome::Error,
    }
}

/// Invoke the registered `learning.read_approved_lesson` tool. It runs in its
/// own transaction after the claim committed the authorization record.
async fn read_lesson(pool: &PgPool, job: &Job) -> Result<LessonSource, ToolError> {
    let input =
        serde_json::json!({"request_id": job.request_id, "lease_id": job.lease}).to_string();
    let ToolInvocation::ReadApprovedLesson(request) = agent_tools::dispatch(
        READ_APPROVED_LESSON_ID,
        READ_APPROVED_LESSON_VERSION,
        &input,
    )?
    else {
        return Err(ToolError::Unavailable);
    };
    let call = sqlx::query_scalar::<_, Option<String>>(
        "SELECT simulation.read_scenario_generation_source($1::uuid,$2::uuid)::text",
    )
    .bind(request.request_id.as_str())
    .bind(request.lease_id.as_str())
    .fetch_one(pool);
    let raw = tokio::time::timeout(READ_APPROVED_LESSON.timeout(), call)
        .await
        .map_err(|_| ToolError::TimedOut)?
        .map_err(|_| ToolError::Unavailable)?
        .ok_or(ToolError::PermissionDenied)?;
    agent_tools::parse_approved_lesson_output(&raw)
}

async fn process(
    pool: &PgPool,
    provider: &Ollama,
    job: &Job,
) -> Result<&'static str, &'static str> {
    let outcome = match read_lesson(pool, job).await {
        Ok(lesson) => laboratory::draft(provider, job, &lesson).await,
        Err(error) => {
            eprintln!("laboratory-draft-worker tool={READ_APPROVED_LESSON_ID} error={error}");
            Outcome::SourceUnavailable
        }
    };
    let document = match &outcome {
        Outcome::Completed(text) => Some(text.as_str()),
        _ => None,
    };
    let accepted: bool = sqlx::query_scalar(
        "SELECT simulation.finish_scenario_generation($1::uuid,$2::uuid,$3,$4::jsonb)",
    )
    .bind(&job.request_id)
    .bind(&job.lease)
    .bind(outcome.database_status())
    .bind(document)
    .fetch_one(pool)
    .await
    .map_err(|_| "finish")?;
    if !accepted {
        return Err("finish-rejected");
    }
    Ok(outcome.database_status())
}

async fn run(telemetry: &WorkerTelemetry) -> Result<(), &'static str> {
    let run_once = match env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => false,
        [argument] if argument == "--once" => true,
        _ => return Err("argument"),
    };
    let origin = env::var("LABORATORY_GENERATION_OLLAMA_ORIGIN").map_err(|_| "provider-origin")?;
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
        match once(&pool, &ollama, telemetry).await {
            Ok("idle") if !run_once => {
                if telemetry.sleep_or_shutdown(Duration::from_secs(2)).await {
                    return Ok(());
                }
            }
            Ok(status) => println!("laboratory-draft-worker status={status}"),
            Err(stage) if run_once => return Err(stage),
            Err(stage) => {
                eprintln!("laboratory-draft-worker status=error stage={stage}");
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
    let telemetry = WorkerTelemetry::from_environment("laboratory-draft-worker");
    let exit_code = match run(&telemetry).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(stage) => {
            eprintln!("laboratory-draft-worker status=error stage={stage}");
            ExitCode::FAILURE
        }
    };
    telemetry.shutdown().await;
    exit_code
}
