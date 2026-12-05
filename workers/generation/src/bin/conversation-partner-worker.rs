//! Answers queued conversation partner turns (ADR 0027): transcribes recorded
//! turns with whisper-1, asks the session's pinned model for the reply and
//! drops the audio once each turn is finished.

use generation_worker::{
    Ollama, OpenAi, PROVIDER_DEADLINE,
    conversation::{self, Job, Outcome, TRANSCRIPTION_DEADLINE},
    laboratory::OPENAI_DEADLINE,
};
use sqlx::{
    PgPool, Row,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use std::{env, process::ExitCode, time::Duration};

const DATABASE_TIMEOUT: Duration = Duration::from_secs(5);

/// Adapters configured for this process. A session names the provider of its
/// pinned model; an unconfigured provider is unavailable for that turn.
struct Providers {
    ollama: Option<Ollama>,
    /// Replies from OpenAI models.
    openai: Option<OpenAi>,
    /// Transcription for recorded turns, which may use a different origin.
    transcriber: Option<OpenAi>,
}

async fn once(pool: &PgPool, providers: &Providers) -> Result<&'static str, &'static str> {
    let claimed =
        sqlx::query("SELECT job::text AS job,audio FROM workspace.claim_conversation_turn()")
            .fetch_optional(pool)
            .await
            .map_err(|_| "claim")?;
    let Some(row) = claimed else {
        return Ok("idle");
    };
    let raw: String = row.get("job");
    let audio: Option<Vec<u8>> = row.get("audio");
    let job: Job = serde_json::from_str(&raw).map_err(|_| "claim-decode")?;
    let transcriber = providers.transcriber.as_ref();
    let outcome = match (job.provider.as_str(), &providers.ollama, &providers.openai) {
        ("ollama", Some(ollama), _) => {
            conversation::respond(ollama, transcriber, &job, audio.as_deref()).await
        }
        ("openai", _, Some(openai)) => {
            conversation::respond(openai, transcriber, &job, audio.as_deref()).await
        }
        _ => Outcome::ProviderUnavailable,
    };
    let (heard, words, seconds, reply) = match &outcome {
        Outcome::Completed(heard, reply) => (
            Some(heard.text.clone()),
            heard.words.clone(),
            heard.seconds,
            Some(serde_json::to_string(reply).map_err(|_| "encode")?),
        ),
        _ => (None, None, None, None),
    };
    let accepted: bool = sqlx::query_scalar(
        "SELECT workspace.finish_conversation_turn($1::uuid,$2::uuid,$3,$4,$5::jsonb,$6,$7::jsonb)",
    )
    .bind(&job.turn)
    .bind(&job.lease)
    .bind(outcome.database_status())
    .bind(heard)
    .bind(words)
    .bind(seconds)
    .bind(reply)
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
    let ollama = match env::var("CONVERSATION_OLLAMA_ORIGIN") {
        Ok(origin) => Some(Ollama::new(&origin, PROVIDER_DEADLINE).map_err(|_| "provider-origin")?),
        Err(env::VarError::NotPresent) => None,
        Err(_) => return Err("provider-origin"),
    };
    // ADR 0012: the key stays in this process and is never logged. Tests
    // point transcription at a loopback stand-in.
    let (openai, transcriber) = match env::var("MATRIX_AI_API_KEY") {
        Ok(key) => {
            let timeout = TRANSCRIPTION_DEADLINE + Duration::from_secs(5);
            let transcriber = match env::var("CONVERSATION_OPENAI_ORIGIN") {
                Ok(origin) => OpenAi::with_origin(&origin, key.clone(), timeout),
                Err(_) => OpenAi::new(key.clone(), timeout.max(OPENAI_DEADLINE)),
            }
            .map_err(|_| "openai-configuration")?;
            let openai = OpenAi::new(key, OPENAI_DEADLINE + Duration::from_secs(5))
                .map_err(|_| "openai-key")?;
            (Some(openai), Some(transcriber))
        }
        Err(env::VarError::NotPresent) => (None, None),
        Err(_) => return Err("openai-key"),
    };
    if ollama.is_none() && openai.is_none() {
        return Err("provider-configuration");
    }
    let providers = Providers {
        ollama,
        openai,
        transcriber,
    };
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
        match once(&pool, &providers).await {
            Ok("idle") if !run_once => tokio::time::sleep(Duration::from_secs(1)).await,
            Ok(status) => println!("conversation-partner-worker status={status}"),
            Err(stage) if run_once => return Err(stage),
            Err(stage) => {
                eprintln!("conversation-partner-worker status=error stage={stage}");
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
            eprintln!("conversation-partner-worker status=error stage={stage}");
            ExitCode::FAILURE
        }
    }
}
