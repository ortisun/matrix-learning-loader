use rmcp::{
    ClientLifecycleMode, ClientServiceExt, RoleClient,
    model::{PaginatedRequestParams, ProtocolVersion, ReadResourceRequestParams},
    service::ClientCacheConfig,
    transport::async_rw::AsyncRwTransport,
};
use std::{process::Stdio, time::Duration};
use tokio::{process::Command, time::timeout};

use crate::{DATABASE_ENV, GRANT_ENV, MAX_FRAME_BYTES, canonical_uuid, lesson_edition};

const STARTUP_TIMEOUT: Duration = Duration::from_secs(8);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);
const SERVICE_CLOSE_TIMEOUT: Duration = Duration::from_secs(1);
const CHILD_EXIT_TIMEOUT: Duration = Duration::from_secs(2);
const CHILD_KILL_TIMEOUT: Duration = Duration::from_secs(2);

pub enum Request {
    List { cursor: Option<String> },
    Read { uri: String },
}

pub async fn inspect(
    request: Request,
    database_url: String,
    token: String,
) -> Result<serde_json::Value, &'static str> {
    validate(&request)?;

    let executable = std::env::current_exe().map_err(|_| "MCP client executable unavailable")?;
    let mut command = Command::new(executable);
    command
        .arg("serve")
        .env_clear()
        .env(DATABASE_ENV, database_url)
        .env(GRANT_ENV, token)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);

    let mut child = command
        .spawn()
        .map_err(|_| "MCP server process unavailable")?;
    let stdout = match child.stdout.take() {
        Some(stdout) => stdout,
        None => {
            stop_child(&mut child).await;
            return Err("MCP server transport unavailable");
        }
    };
    let stdin = match child.stdin.take() {
        Some(stdin) => stdin,
        None => {
            drop(stdout);
            stop_child(&mut child).await;
            return Err("MCP server transport unavailable");
        }
    };

    let transport = AsyncRwTransport::<RoleClient, _, _>::new_client(stdout, stdin)
        .with_max_line_length(MAX_FRAME_BYTES);
    let startup = ().serve_with_lifecycle(
        transport,
        ClientLifecycleMode::Discover {
            preferred_versions: vec![ProtocolVersion::V_2026_07_28],
        },
    );
    let mut client = match timeout(STARTUP_TIMEOUT, startup).await {
        Ok(Ok(client)) => client,
        Ok(Err(_)) => {
            stop_child(&mut child).await;
            return Err("MCP server initialization failed");
        }
        Err(_) => {
            stop_child(&mut child).await;
            return Err("MCP server initialization timed out");
        }
    };
    client
        .set_response_cache_config(ClientCacheConfig::disabled())
        .await;

    let operation = timeout(REQUEST_TIMEOUT, async {
        match request {
            Request::List { cursor } => {
                let params = cursor
                    .map(|cursor| PaginatedRequestParams::default().with_cursor(Some(cursor)));
                client
                    .list_resources(params)
                    .await
                    .map_err(|_| "MCP resource list failed")
                    .and_then(to_json)
            }
            Request::Read { uri } => client
                .read_resource(ReadResourceRequestParams::new(uri))
                .await
                .map_err(|_| "MCP resource read failed")
                .and_then(to_json),
        }
    })
    .await
    .unwrap_or(Err("MCP resource request timed out"));

    let service_closed = matches!(
        client.close_with_timeout(SERVICE_CLOSE_TIMEOUT).await,
        Ok(Some(_))
    );
    drop(client);
    let child_reaped = stop_child(&mut child).await;
    if !child_reaped || (!service_closed && operation.is_ok()) {
        return Err("MCP client shutdown failed");
    }
    operation
}

fn validate(request: &Request) -> Result<(), &'static str> {
    match request {
        Request::List {
            cursor: Some(cursor),
        } if canonical_uuid(cursor).is_none() => Err("Invalid MCP cursor"),
        Request::Read { uri } if lesson_edition(uri).is_none() => Err("Invalid MCP resource URI"),
        _ => Ok(()),
    }
}

fn to_json<T: serde::Serialize>(value: T) -> Result<serde_json::Value, &'static str> {
    serde_json::to_value(value).map_err(|_| "MCP response unavailable")
}

async fn stop_child(child: &mut tokio::process::Child) -> bool {
    match timeout(CHILD_EXIT_TIMEOUT, child.wait()).await {
        Ok(Ok(_)) => true,
        Ok(Err(_)) => false,
        Err(_) => {
            if child.start_kill().is_err() {
                return false;
            }
            matches!(timeout(CHILD_KILL_TIMEOUT, child.wait()).await, Ok(Ok(_)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_cursor_must_be_a_canonical_uuid() {
        for cursor in [
            "00000000-0000-0000-0000-000000000000",
            "a1234567-0000-4000-a000-000000000001",
        ] {
            assert_eq!(
                validate(&Request::List {
                    cursor: Some(cursor.to_owned())
                }),
                Ok(()),
                "{cursor}"
            );
        }
        for cursor in [
            "A1234567-0000-4000-A000-000000000001",
            "a123456700004000a000000000000001",
            " a1234567-0000-4000-a000-000000000001",
            "next:a1234567-0000-4000-a000-000000000001",
        ] {
            assert_eq!(
                validate(&Request::List {
                    cursor: Some(cursor.to_owned())
                }),
                Err("Invalid MCP cursor"),
                "{cursor}"
            );
        }
    }

    #[test]
    fn read_accepts_only_the_canonical_lesson_namespace() {
        assert_eq!(
            validate(&Request::Read {
                uri: "matrix-learning://lessons/a1234567-0000-4000-a000-000000000001".to_owned()
            }),
            Ok(())
        );
        for uri in [
            "matrix-learning://lessons/A1234567-0000-4000-A000-000000000001",
            "matrix-learning://lessons/a1234567-0000-4000-a000-000000000001/",
            "matrix-learning://lessons/a1234567-0000-4000-a000-000000000001?view=full",
            "matrix-learning://lessons/a1234567-0000-4000-a000-000000000001#body",
            "file:///lessons/a1234567-0000-4000-a000-000000000001",
        ] {
            assert_eq!(
                validate(&Request::Read {
                    uri: uri.to_owned()
                }),
                Err("Invalid MCP resource URI"),
                "{uri}"
            );
        }
    }

    #[tokio::test]
    async fn invalid_input_is_rejected_before_process_startup() {
        assert_eq!(
            inspect(
                Request::Read {
                    uri: "https://example.test/private".to_owned()
                },
                "private-database-url".to_owned(),
                "private-grant-token".to_owned()
            )
            .await,
            Err("Invalid MCP resource URI")
        );
    }
}
