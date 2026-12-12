//! Answers queued "explain another way" requests (ADR 0033) with each
//! request's pinned model, grounded in the topic's published lesson.

use generation_worker::{
    Ollama, OpenAi, PROVIDER_DEADLINE,
    explanation::{self, Job},
    laboratory::OPENAI_DEADLINE,
};
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use std::{env, process::ExitCode, time::Duration};

const DATABASE_TIMEOUT: Duration = Duration::from_secs(5);

async fn once(
    pool: &PgPool,
    ollama: Option<&Ollama>,
    openai: Option<&OpenAi>,
) -> Result<&'static str, &'static str> {
    let claimed: Option<String> =
        sqlx::query_scalar("SELECT job::text FROM workspace.claim_explanation()")
            .fetch_optional(pool)
            .await
            .map_err(|_| "claim")?;
    let Some(raw) = claimed else {
        return Ok("idle");
    };
    let job: Job = serde_json::from_str(&raw).map_err(|_| "claim-decode")?;
    let outcome = match (job.provider.as_str(), ollama, openai) {
        ("ollama", Some(ollama), _) => explanation::explain(ollama, &job).await,
        ("openai", _, Some(openai)) => explanation::explain(openai, &job).await,
        _ => explanation::Outcome::ProviderUnavailable,
    };
    let produced = match &outcome {
        explanation::Outcome::Completed(result) => {
            Some(serde_json::to_string(result).map_err(|_| "encode")?)
        }
        _ => None,
    };
    let accepted: bool =
        sqlx::query_scalar("SELECT workspace.finish_explanation($1::uuid,$2::uuid,$3,$4::jsonb)")
            .bind(&job.explanation)
            .bind(&job.lease)
            .bind(outcome.database_status())
            .bind(produced)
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
    let ollama = match env::var("EXPLAINER_OLLAMA_ORIGIN") {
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
    let database = env::var("DATABASE_URL").map_err(|_| "database-url")?;
    let options = database
        .parse::<PgConnectOptions>()
        .map_err(|_| "database-url")?
        .options([("statement_timeout", "8000")]);
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(DATABASE_TIMEOUT)
        .connect_with(options)
        .await
        .map_err(|_| "database-connect")?;
    loop {
        match once(&pool, ollama.as_ref(), openai.as_ref()).await {
            Ok("idle") if !run_once => tokio::time::sleep(Duration::from_secs(1)).await,
            Ok(status) => println!("topic-explainer-worker status={status}"),
            Err(stage) if run_once => return Err(stage),
            Err(stage) => {
                eprintln!("topic-explainer-worker status=error stage={stage}");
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
            eprintln!("topic-explainer-worker status=error stage={stage}");
            ExitCode::FAILURE
        }
    }
}
