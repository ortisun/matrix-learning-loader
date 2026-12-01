use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions};
use std::{env, process::Stdio, str::FromStr, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::Command,
    time::{Instant, sleep, timeout},
};
use uuid::Uuid;

const DATABASE_ENV: &str = "MATRIX_MCP_DATABASE_URL";
const GRANT_ENV: &str = "MATRIX_MCP_GRANT_TOKEN";
const APPLICATION_NAME: &str = "matrix_mcp_wire";
const LEARNER: &str = "11111111-1111-4111-8111-111111111111";

#[derive(Debug)]
struct GuardedBackend {
    pid: i32,
    state: String,
    query: String,
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires disposable MCP verification DB"]
async fn blocked_stdio_keeps_policy_guard_until_delivery_is_abandoned() {
    let runtime_url = required_env("TEST_MCP_DATABASE_URL");
    let admin_url = required_env("TEST_MCP_ADMIN_URL");
    let grant = required_env("TEST_MCP_GRANT_TOKEN");
    assert!(
        grant.len() == 64
            && grant
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
        "TEST_MCP_GRANT_TOKEN must be a canonical grant token"
    );
    let edition_text = required_env("TEST_MCP_DELIVERY_EDITION");
    let edition = Uuid::parse_str(&edition_text)
        .ok()
        .filter(|edition| edition.to_string() == edition_text)
        .expect("TEST_MCP_DELIVERY_EDITION must be a canonical lowercase UUID");

    let admin_options = PgConnectOptions::from_str(&admin_url)
        .expect("TEST_MCP_ADMIN_URL must be a PostgreSQL URL")
        .application_name("matrix_mcp_wire_admin");
    let admin = PgPoolOptions::new()
        .max_connections(2)
        .acquire_timeout(Duration::from_secs(3))
        .connect_with(admin_options)
        .await
        .expect("TEST_MCP_ADMIN_URL must reach the disposable verification DB");

    let mut command = Command::new(env!("CARGO_BIN_EXE_matrix-mcp"));
    command
        .arg("serve")
        .env_clear()
        .env(
            DATABASE_ENV,
            with_application_name(&runtime_url, APPLICATION_NAME),
        )
        .env(GRANT_ENV, grant)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let mut child = command.spawn().expect("matrix-mcp serve must start");
    let mut stdin = child.stdin.take().expect("child stdin must be piped");
    let stdout = child.stdout.take().expect("child stdout must be piped");
    let mut stdout = BufReader::new(stdout);

    write_frame(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": {"name": "matrix-mcp-wire-test", "version": "0.1.0"}
            }
        }),
    )
    .await;
    let initialized = read_frame(&mut stdout).await;
    assert_eq!(initialized.get("id"), Some(&json!(1)));
    assert_eq!(
        initialized.pointer("/result/protocolVersion"),
        Some(&json!("2025-11-25")),
        "the raw stdio client must negotiate the requested MCP version"
    );
    write_frame(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized",
            "params": {}
        }),
    )
    .await;

    write_frame(
        &mut stdin,
        &json!({"jsonrpc": "2.0", "id": 3, "method": "resources/list", "params": {}}),
    )
    .await;
    let listing = read_frame(&mut stdout).await;
    let resources = listing
        .pointer("/result/resources")
        .and_then(Value::as_array)
        .expect("the authorized legacy client must receive a resource list");
    assert!(!resources.is_empty());
    assert!(listing.pointer("/result/ttlMs").is_none());
    assert!(listing.pointer("/result/cacheScope").is_none());

    write_frame(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "resources/read",
            "params": {
                "uri": format!("matrix-learning://lessons/{edition}")
            }
        }),
    )
    .await;

    // Deliberately stop polling stdout. The disposable fixture is larger than
    // the pipe, so the response cannot finish while authorization is guarded.
    let backend = wait_for_guarded_backend(&admin, Duration::from_secs(4))
        .await
        .expect("the MCP backend must hold an advisory policy guard while stdout is blocked");
    assert!(
        backend.state == "idle in transaction"
            && backend.query.contains("authorize_mcp_lesson_delivery"),
        "guarded backend {} had unexpected state {:?} and query {:?}",
        backend.pid,
        backend.state,
        backend.query
    );
    assert!(
        !try_exclusive_policy_lock(&admin).await,
        "strict-policy serialization must remain unavailable before delivery completes"
    );
    let approval_lock = sqlx::query(
        "SELECT 1 FROM content.approval approval JOIN content.lesson lesson
         USING(program_id,curriculum_version,lesson_id,locale,revision)
         WHERE lesson.edition_id=$1::uuid FOR UPDATE OF approval NOWAIT",
    )
    .bind(edition.to_string())
    .fetch_one(&admin)
    .await
    .expect_err("the referenced approval must remain locked before delivery completes");
    assert_eq!(
        approval_lock
            .as_database_error()
            .and_then(|error| error.code())
            .as_deref(),
        Some("55P03")
    );

    let status = match timeout(Duration::from_secs(10), child.wait()).await {
        Ok(Ok(status)) => status,
        Ok(Err(error)) => panic!("failed waiting for blocked MCP child: {error}"),
        Err(_) => {
            let _ = child.kill().await;
            panic!("blocked MCP child exceeded its bounded delivery timeout");
        }
    };
    assert!(
        !status.success(),
        "a timed-out educational delivery must not report successful service completion"
    );

    let mut remaining_stdout = Vec::new();
    timeout(
        Duration::from_secs(2),
        stdout.read_to_end(&mut remaining_stdout),
    )
    .await
    .expect("closed child stdout must drain promptly")
    .expect("closed child stdout must remain readable");
    assert!(
        !has_complete_educational_response(&remaining_stdout, 2),
        "the timed-out pipe must not contain a complete educational JSON-RPC response"
    );

    let release_deadline = Instant::now() + Duration::from_secs(4);
    loop {
        if try_exclusive_policy_lock(&admin).await {
            break;
        }
        assert!(
            Instant::now() < release_deadline,
            "the learner policy guard remained held after child termination"
        );
        sleep(Duration::from_millis(25)).await;
    }
}

fn required_env(name: &str) -> String {
    env::var(name).unwrap_or_else(|_| panic!("{name} is required for the ignored delivery test"))
}

fn with_application_name(database_url: &str, application_name: &str) -> String {
    let separator = if database_url.ends_with('?') || database_url.ends_with('&') {
        ""
    } else if database_url.contains('?') {
        "&"
    } else {
        "?"
    };
    format!("{database_url}{separator}application_name={application_name}")
}

async fn write_frame(stdin: &mut tokio::process::ChildStdin, frame: &Value) {
    let mut encoded = serde_json::to_vec(frame).expect("test JSON-RPC frame must serialize");
    encoded.push(b'\n');
    timeout(Duration::from_secs(2), async {
        stdin.write_all(&encoded).await?;
        stdin.flush().await
    })
    .await
    .expect("JSON-RPC request write must remain bounded")
    .expect("JSON-RPC request must reach the child");
}

async fn read_frame(stdout: &mut BufReader<tokio::process::ChildStdout>) -> Value {
    let mut line = String::new();
    let bytes = timeout(Duration::from_secs(8), stdout.read_line(&mut line))
        .await
        .expect("MCP response timed out")
        .expect("MCP response was unreadable");
    assert_ne!(bytes, 0, "MCP child closed before responding");
    serde_json::from_str(&line).expect("MCP response must be JSON")
}

async fn wait_for_guarded_backend(admin: &PgPool, wait: Duration) -> Option<GuardedBackend> {
    let deadline = Instant::now() + wait;
    loop {
        let row: Option<(i32, String, String)> = sqlx::query_as(
            "SELECT activity.pid,activity.state,activity.query
             FROM pg_catalog.pg_stat_activity activity
             WHERE activity.datname=current_database()
               AND activity.application_name=$1
               AND activity.state='idle in transaction'
               AND activity.query LIKE '%authorize_mcp_lesson_delivery%'
               AND EXISTS (
                 SELECT 1 FROM pg_catalog.pg_locks held
                 WHERE held.pid=activity.pid
                   AND held.locktype='advisory'
                   AND held.granted
               )
             ORDER BY activity.backend_start DESC
             LIMIT 1",
        )
        .bind(APPLICATION_NAME)
        .fetch_optional(admin)
        .await
        .expect("admin must inspect the disposable MCP backend");
        if let Some((pid, state, query)) = row {
            return Some(GuardedBackend { pid, state, query });
        }
        if Instant::now() >= deadline {
            return None;
        }
        sleep(Duration::from_millis(25)).await;
    }
}

async fn try_exclusive_policy_lock(admin: &PgPool) -> bool {
    let mut transaction = admin
        .begin()
        .await
        .expect("admin must begin a policy-lock probe");
    let acquired: bool = sqlx::query_scalar(
        "SELECT pg_catalog.pg_try_advisory_xact_lock(
             examination.learner_policy_key($1::uuid)
         )",
    )
    .bind(LEARNER)
    .fetch_one(&mut *transaction)
    .await
    .expect("admin must probe the learner policy lock");
    transaction
        .rollback()
        .await
        .expect("policy-lock probe must roll back");
    acquired
}

fn has_complete_educational_response(bytes: &[u8], request_id: i64) -> bool {
    bytes
        .split_inclusive(|byte| *byte == b'\n')
        .filter(|line| line.last() == Some(&b'\n'))
        .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
        .any(|frame| {
            frame.get("id") == Some(&json!(request_id))
                && frame.pointer("/result/contents").is_some()
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn application_name_preserves_an_existing_query() {
        assert_eq!(
            with_application_name("postgres://localhost/db?sslmode=disable", "wire"),
            "postgres://localhost/db?sslmode=disable&application_name=wire"
        );
    }

    #[test]
    fn only_complete_educational_frames_count_as_delivery() {
        let partial = br#"{"jsonrpc":"2.0","id":2,"result":{"contents":["private"#;
        assert!(!has_complete_educational_response(partial, 2));
        let complete = b"{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"contents\":[]}}\n";
        assert!(has_complete_educational_response(complete, 2));
    }
}
