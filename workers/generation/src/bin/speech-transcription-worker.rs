//! Transcribes queued speaking-coach recordings (ADR 0026) with per-word
//! timestamps and drops the audio once each recording is finished.

use generation_worker::{OpenAi, OpenAiError, laboratory::OPENAI_DEADLINE};
use sqlx::{
    PgPool, Row,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use std::{env, process::ExitCode, time::Duration};

const DATABASE_TIMEOUT: Duration = Duration::from_secs(5);
/// Long recordings take a while to transcribe; this stays inside the
/// five-minute lease.
const TRANSCRIPTION_DEADLINE: Duration = Duration::from_secs(180);

async fn once(pool: &PgPool, openai: &OpenAi) -> Result<&'static str, &'static str> {
    let claimed = sqlx::query(
        "SELECT recording_id::text,lease_id::text,locale,content_type,audio
           FROM workspace.claim_speech_transcription()",
    )
    .fetch_optional(pool)
    .await
    .map_err(|_| "claim")?;
    let Some(row) = claimed else {
        return Ok("idle");
    };
    let recording: String = row.get("recording_id");
    let lease: String = row.get("lease_id");
    let locale: String = row.get("locale");
    let content_type: String = row.get("content_type");
    let audio: Vec<u8> = row.get("audio");
    let language = if locale == "pt-BR" { "pt" } else { "en" };
    let result = tokio::time::timeout(
        TRANSCRIPTION_DEADLINE,
        openai.transcribe(&audio, &content_type, language),
    )
    .await;
    let (outcome, words, text, duration) = match result {
        Ok(Ok(transcript)) => (
            "completed",
            Some(serde_json::to_string(&transcript.words).map_err(|_| "encode")?),
            Some(transcript.text),
            Some(transcript.duration),
        ),
        Ok(Err(OpenAiError::InvalidResponse)) => ("invalid_output", None, None, None),
        _ => ("provider_unavailable", None, None, None),
    };
    let accepted: bool = sqlx::query_scalar(
        "SELECT workspace.finish_speech_transcription($1::uuid,$2::uuid,$3,$4::jsonb,$5,$6)",
    )
    .bind(&recording)
    .bind(&lease)
    .bind(outcome)
    .bind(words)
    .bind(text)
    .bind(duration)
    .fetch_one(pool)
    .await
    .map_err(|_| "finish")?;
    if !accepted {
        return Err("finish-rejected");
    }
    Ok(outcome)
}

async fn run() -> Result<(), &'static str> {
    let run_once = match env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => false,
        [argument] if argument == "--once" => true,
        _ => return Err("argument"),
    };
    // ADR 0012: the key stays in this process and is never logged. Tests
    // point the adapter at a loopback stand-in.
    let key = env::var("MATRIX_AI_API_KEY").map_err(|_| "openai-key")?;
    let timeout = TRANSCRIPTION_DEADLINE + Duration::from_secs(5);
    let openai = match env::var("SPEECH_OPENAI_ORIGIN") {
        Ok(origin) => OpenAi::with_origin(&origin, key, timeout),
        Err(_) => OpenAi::new(key, timeout.max(OPENAI_DEADLINE)),
    }
    .map_err(|_| "openai-configuration")?;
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
        match once(&pool, &openai).await {
            Ok("idle") if !run_once => tokio::time::sleep(Duration::from_secs(2)).await,
            Ok(status) => println!("speech-transcription-worker status={status}"),
            Err(stage) if run_once => return Err(stage),
            Err(stage) => {
                eprintln!("speech-transcription-worker status=error stage={stage}");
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
            eprintln!("speech-transcription-worker status=error stage={stage}");
            ExitCode::FAILURE
        }
    }
}
