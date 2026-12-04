//! Grades queued essay answers (ADR 0025) with each answer's pinned model.

use generation_worker::{
    Ollama, OpenAi, PROVIDER_DEADLINE,
    essay::{self, Job, Outcome},
    laboratory::OPENAI_DEADLINE,
};
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use std::{env, process::ExitCode, time::Duration};

const DATABASE_TIMEOUT: Duration = Duration::from_secs(5);

/// Adapters configured for this process. An answer names the provider of its
/// pinned model; an unconfigured provider is unavailable for that answer.
struct Providers {
    ollama: Option<Ollama>,
    openai: Option<OpenAi>,
}

async fn once(pool: &PgPool, providers: &Providers) -> Result<&'static str, &'static str> {
    let claimed: Option<String> =
        sqlx::query_scalar("SELECT assessment.claim_essay_grading()::text")
            .fetch_one(pool)
            .await
            .map_err(|_| "claim")?;
    let Some(claimed) = claimed else {
        return Ok("idle");
    };
    let job: Job = serde_json::from_str(&claimed).map_err(|_| "claim-decode")?;
    let outcome = match (job.provider.as_str(), &providers.ollama, &providers.openai) {
        ("ollama", Some(ollama), _) => essay::grade(ollama, &job).await,
        ("openai", _, Some(openai)) => essay::grade(openai, &job).await,
        _ => Outcome::ProviderUnavailable,
    };
    let grade = match &outcome {
        Outcome::Completed(grade) => Some(serde_json::to_string(grade).map_err(|_| "encode")?),
        _ => None,
    };
    let accepted: bool = sqlx::query_scalar(
        "SELECT assessment.finish_essay_grading($1::uuid,$2::uuid,$3,$4::jsonb)",
    )
    .bind(&job.answer_id)
    .bind(&job.lease)
    .bind(outcome.database_status())
    .bind(grade)
    .fetch_one(pool)
    .await
    .map_err(|_| "finish")?;
    if !accepted {
        return Err("finish-rejected");
    }
    Ok(outcome.database_status())
}

async fn run() -> Result<(), &'static str> {
    let run_once = match env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => false,
        [argument] if argument == "--once" => true,
        _ => return Err("argument"),
    };
    let ollama = match env::var("ESSAY_GRADING_OLLAMA_ORIGIN") {
        Ok(origin) => Some(Ollama::new(&origin, PROVIDER_DEADLINE).map_err(|_| "provider-origin")?),
        Err(env::VarError::NotPresent) => None,
        Err(_) => return Err("provider-origin"),
    };
    // ADR 0012: the key stays in this process and is never logged.
    let openai = match env::var("MATRIX_AI_API_KEY") {
        Ok(key) => Some(
            OpenAi::new(key, OPENAI_DEADLINE + Duration::from_secs(5)).map_err(|_| "openai-key")?,
        ),
        Err(env::VarError::NotPresent) => None,
        Err(_) => return Err("openai-key"),
    };
    if ollama.is_none() && openai.is_none() {
        return Err("provider-configuration");
    }
    let providers = Providers { ollama, openai };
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
        match once(&pool, &providers).await {
            Ok("idle") if !run_once => tokio::time::sleep(Duration::from_secs(2)).await,
            Ok(status) => println!("essay-grading-worker status={status}"),
            Err(stage) if run_once => return Err(stage),
            Err(stage) => {
                eprintln!("essay-grading-worker status=error stage={stage}");
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
        if run_once {
            return Ok(());
        }
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(stage) => {
            eprintln!("essay-grading-worker status=error stage={stage}");
            ExitCode::FAILURE
        }
    }
}
