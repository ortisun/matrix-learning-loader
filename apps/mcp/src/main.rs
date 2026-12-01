mod client;
mod server;

use serde::{Deserialize, Serialize};
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use std::{env, io::Write, process::ExitCode, time::Duration};
use uuid::Uuid;

pub(crate) const MAX_FRAME_BYTES: usize = 1024 * 1024;
pub(crate) const DATABASE_ENV: &str = "MATRIX_MCP_DATABASE_URL";
pub(crate) const GRANT_ENV: &str = "MATRIX_MCP_GRANT_TOKEN";
const CONSENT_DATABASE_ENV: &str = "MATRIX_MCP_CONSENT_DATABASE_URL";
const SESSION_ENV: &str = "MATRIX_SESSION_TOKEN";
const LESSON_URI_PREFIX: &str = "matrix-learning://lessons/";
const USAGE: &str = "\
matrix-mcp consent PROGRAM_UUID LOCALE --confirm
matrix-mcp revoke GRANT_UUID
matrix-mcp serve
matrix-mcp list [CURSOR]
matrix-mcp read RESOURCE_URI";

type Result<T> = std::result::Result<T, &'static str>;

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let args: Option<Vec<_>> = args.iter().map(|arg| arg.to_str()).collect();
    let result = match args.as_deref() {
        Some(args) => run(args).await,
        None => Err(USAGE),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

async fn run(args: &[&str]) -> Result<()> {
    match args {
        [
            "consent",
            program,
            locale @ ("en-US" | "pt-BR"),
            "--confirm",
        ] => {
            consent(
                canonical_uuid(program).ok_or("Invalid program identifier")?,
                locale,
            )
            .await
        }
        ["revoke", grant] => revoke(canonical_uuid(grant).ok_or("Invalid grant identifier")?).await,
        ["serve"] => {
            let token = grant_token()?;
            server::serve(pool(&runtime_url()?).await?, token).await
        }
        ["list"] => inspect(client::Request::List { cursor: None }).await,
        ["list", cursor] => {
            inspect(client::Request::List {
                cursor: Some((*cursor).to_owned()),
            })
            .await
        }
        ["read", uri] => {
            inspect(client::Request::Read {
                uri: (*uri).to_owned(),
            })
            .await
        }
        ["--help" | "-h"] => {
            println!("{USAGE}");
            Ok(())
        }
        _ => Err(USAGE),
    }
}

pub(crate) fn canonical_uuid(value: &str) -> Option<Uuid> {
    Uuid::parse_str(value)
        .ok()
        .filter(|identifier| identifier.to_string() == value)
}

pub(crate) fn lesson_uri(edition: Uuid) -> String {
    format!("{LESSON_URI_PREFIX}{edition}")
}

pub(crate) fn lesson_edition(uri: &str) -> Option<Uuid> {
    canonical_uuid(uri.strip_prefix(LESSON_URI_PREFIX)?)
}

fn runtime_url() -> Result<String> {
    env::var(DATABASE_ENV).map_err(|_| "MATRIX_MCP_DATABASE_URL is required")
}

fn grant_token() -> Result<String> {
    let token = env::var(GRANT_ENV).map_err(|_| "MATRIX_MCP_GRANT_TOKEN is required")?;
    valid_grant(&token)
        .then_some(token)
        .ok_or("Invalid MCP grant")
}

fn valid_grant(token: &str) -> bool {
    token.len() == 64
        && token
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn consent_configuration() -> Result<(String, String)> {
    let session = env::var(SESSION_ENV).map_err(|_| "MATRIX_SESSION_TOKEN is required")?;
    if session.len() != 64 || !session.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("Invalid learner session");
    }
    let database = env::var(CONSENT_DATABASE_ENV)
        .map_err(|_| "MATRIX_MCP_CONSENT_DATABASE_URL is required")?;
    Ok((database, session))
}

async fn pool(database: &str) -> Result<PgPool> {
    let options = database
        .parse::<PgConnectOptions>()
        .map_err(|_| "Invalid PostgreSQL configuration")?
        .options([
            ("statement_timeout", "3000"),
            ("lock_timeout", "2500"),
            ("idle_in_transaction_session_timeout", "3000"),
        ]);
    PgPoolOptions::new()
        .max_connections(2)
        .acquire_timeout(Duration::from_secs(4))
        .connect_with(options)
        .await
        .map_err(|_| "MCP PostgreSQL connection unavailable")
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
enum Consent {
    Created {
        grant_id: Uuid,
        token: String,
        expires_at: String,
        program_id: Uuid,
        locale: String,
    },
    Unauthenticated,
    Restricted,
    NotFound,
    Invalid,
}

async fn consent(program: Uuid, locale: &str) -> Result<()> {
    let (database, session) = consent_configuration()?;
    let pool = pool(&database).await?;
    let raw: String =
        sqlx::query_scalar("SELECT agent_tools.consent_mcp_lessons($1,$2::uuid,$3)::text")
            .bind(session)
            .bind(program.to_string())
            .bind(locale)
            .fetch_one(&pool)
            .await
            .map_err(|_| "MCP consent operation unavailable")?;
    let consent =
        serde_json::from_str::<Consent>(&raw).map_err(|_| "Invalid MCP consent result")?;
    match &consent {
        Consent::Created {
            token,
            program_id,
            locale: issued_locale,
            ..
        } if valid_grant(token) && *program_id == program && locale == issued_locale => {
            write_json(&consent)
        }
        Consent::Created { .. } => Err("Invalid MCP consent result"),
        Consent::Unauthenticated => Err("Learner session expired"),
        Consent::Restricted => Err("MCP study access is unavailable during a strict exam"),
        Consent::NotFound => Err("Published program unavailable"),
        Consent::Invalid => Err("Invalid MCP consent request"),
    }
}

async fn revoke(grant: Uuid) -> Result<()> {
    let (database, session) = consent_configuration()?;
    let pool = pool(&database).await?;
    let status: String = sqlx::query_scalar("SELECT agent_tools.revoke_mcp_lessons($1,$2::uuid)")
        .bind(session)
        .bind(grant.to_string())
        .fetch_one(&pool)
        .await
        .map_err(|_| "MCP revocation operation unavailable")?;
    match status.as_str() {
        "revoked" | "replayed" => write_json(&serde_json::json!({
            "status": "revoked",
            "grant_id": grant
        })),
        "unauthenticated" => Err("Learner session expired"),
        "not_found" | "invalid" => Err("MCP grant unavailable"),
        _ => Err("MCP revocation operation unavailable"),
    }
}

async fn inspect(request: client::Request) -> Result<()> {
    let output = client::inspect(request, runtime_url()?, grant_token()?).await?;
    write_json(&output)
}

fn write_json(output: &impl Serialize) -> Result<()> {
    let mut stream = std::io::stdout().lock();
    serde_json::to_writer(&mut stream, output).map_err(|_| "MCP output unavailable")?;
    writeln!(stream).map_err(|_| "MCP output unavailable")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lessons_use_one_canonical_resource_namespace() {
        let edition = Uuid::parse_str("a1234567-0000-4000-a000-000000000001").unwrap();
        assert_eq!(lesson_edition(&lesson_uri(edition)), Some(edition));
        for uri in [
            "matrix-learning://lessons/A1234567-0000-4000-A000-000000000001",
            "matrix-learning://lessons/a1234567-0000-4000-a000-000000000001?x=1",
            "file:///lessons/a1234567-0000-4000-a000-000000000001",
            "matrix-learning://lessons/../a1234567-0000-4000-a000-000000000001",
        ] {
            assert_eq!(lesson_edition(uri), None, "{uri}");
        }
    }

    #[tokio::test]
    async fn consent_requires_an_explicit_confirmation_argument() {
        assert_eq!(
            run(&["consent", "a1234567-0000-4000-a000-000000000001", "en-US"]).await,
            Err(USAGE)
        );
    }
}
