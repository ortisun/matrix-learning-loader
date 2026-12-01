use super::{notebook, session_token};
use axum::{
    Extension, Json,
    extract::{Path, State, rejection::JsonRejection},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Row};
use std::{env, error::Error};
use subtle::ConstantTimeEq;
use terminal_local::Origin;
use terminal_protocol::{SUBPROTOCOL, Ticket, TicketRequest, TicketResponse, WEBSOCKET_PATH};
use uuid::Uuid;

#[derive(Clone)]
pub(super) struct TerminalOrigin {
    header: HeaderValue,
    browser_enabled: bool,
}

impl TerminalOrigin {
    pub fn from_environment() -> Result<Option<Self>, Box<dyn Error>> {
        let browser_enabled = flag("LAB_TERMINAL_BROWSER_ENABLED")?;
        if !flag("LAB_TERMINAL_TICKETS_ENABLED")? {
            if browser_enabled {
                return Err(
                    "LAB_TERMINAL_BROWSER_ENABLED requires LAB_TERMINAL_TICKETS_ENABLED".into(),
                );
            }
            return Ok(None);
        }
        let origin = env::var("LAB_TERMINAL_ORIGIN")?;
        let allow_http = flag("LAB_TERMINAL_ALLOW_LOOPBACK_HTTP")?;
        let mut settings = Self::parse(&origin, allow_http)?;
        settings.browser_enabled = browser_enabled;
        Ok(Some(settings))
    }

    fn parse(origin: &str, allow_http: bool) -> Result<Self, Box<dyn Error>> {
        let origin = Origin::parse(origin, allow_http)?;
        Ok(Self {
            header: HeaderValue::from_str(origin.as_str())?,
            browser_enabled: false,
        })
    }

    fn matches(&self, headers: &HeaderMap) -> bool {
        let mut origins = headers.get_all(header::ORIGIN).iter();
        origins.next() == Some(&self.header) && origins.next().is_none()
    }

    pub fn browser_enabled(&self) -> bool {
        self.browser_enabled
    }
}

fn flag(name: &str) -> Result<bool, Box<dyn Error>> {
    match env::var(name).as_deref() {
        Ok("true") => Ok(true),
        Ok("false") | Err(env::VarError::NotPresent) => Ok(false),
        _ => Err(format!("{name} must be true or false").into()),
    }
}

pub(super) fn csrf(token: &str, attempt: &str) -> String {
    notebook::form_key(token, &format!("terminal/{attempt}"))
}

#[derive(Serialize)]
struct ErrorBody {
    error: TicketFailure,
}

#[derive(Serialize)]
struct TicketFailure {
    code: &'static str,
    message: &'static str,
}

fn reject(status: StatusCode, code: &'static str, message: &'static str) -> Response {
    let mut response = notebook::private(
        (
            status,
            Json(ErrorBody {
                error: TicketFailure { code, message },
            }),
        )
            .into_response(),
    );
    if status == StatusCode::TOO_MANY_REQUESTS {
        response
            .headers_mut()
            .insert(header::RETRY_AFTER, HeaderValue::from_static("60"));
    }
    response
}

fn unavailable() -> Response {
    reject(
        StatusCode::SERVICE_UNAVAILABLE,
        "unavailable",
        "Terminal authorization is unavailable.",
    )
}

pub(super) async fn issue(
    State(pool): State<PgPool>,
    Extension(origin): Extension<TerminalOrigin>,
    Path(raw_attempt): Path<String>,
    headers: HeaderMap,
    body: Result<Json<TicketRequest>, JsonRejection>,
) -> Response {
    if !origin.matches(&headers) {
        return reject(
            StatusCode::FORBIDDEN,
            "origin",
            "Terminal request origin was rejected.",
        );
    }
    let Some(token) = session_token(&headers) else {
        return reject(
            StatusCode::UNAUTHORIZED,
            "unauthenticated",
            "Sign in to request a terminal ticket.",
        );
    };
    let Ok(attempt) = Uuid::parse_str(&raw_attempt) else {
        return reject(
            StatusCode::NOT_FOUND,
            "not_found",
            "Attempt does not exist.",
        );
    };
    let attempt = attempt.to_string();
    let request = match body {
        Ok(Json(request)) => request,
        Err(error) => {
            return reject(
                error.status(),
                "invalid",
                "Invalid terminal ticket request.",
            );
        }
    };
    if !bool::from(
        csrf(token, &attempt)
            .as_bytes()
            .ct_eq(request.csrf.as_bytes()),
    ) {
        return reject(
            StatusCode::FORBIDDEN,
            "csrf",
            "Terminal request verification failed.",
        );
    }
    let mut random = [0_u8; 32];
    if getrandom::fill(&mut random).is_err() {
        return unavailable();
    }
    let mut opaque = String::with_capacity(64);
    use std::fmt::Write;
    for byte in random {
        write!(opaque, "{byte:02x}").expect("writing to String succeeds");
    }
    let digest = Sha256::digest(opaque.as_bytes());
    let Ok(ticket) = Ticket::parse(opaque) else {
        return unavailable();
    };
    let row = sqlx::query(
        "SELECT status,
                to_char(ticket_expires_at AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') AS ticket_expires_at,
                to_char(attempt_expires_at AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') AS attempt_expires_at
           FROM simulation.issue_terminal_ticket($1,$2::uuid,$3,$4)",
    )
    .bind(token)
    .bind(attempt)
    .bind(&digest[..])
    .bind(origin.header.to_str().expect("validated configured origin"))
    .fetch_one(&pool)
    .await;
    let Ok(row) = row else {
        return unavailable();
    };
    match row.get::<&str, _>("status") {
        "issued" => notebook::private(
            (
                StatusCode::CREATED,
                Json(TicketResponse {
                    ticket,
                    ticket_expires_at: row.get("ticket_expires_at"),
                    attempt_expires_at: row.get("attempt_expires_at"),
                    websocket_path: WEBSOCKET_PATH.to_owned(),
                    protocol: SUBPROTOCOL.to_owned(),
                }),
            )
                .into_response(),
        ),
        "unauthenticated" => reject(
            StatusCode::UNAUTHORIZED,
            "unauthenticated",
            "Sign in to request a terminal ticket.",
        ),
        "not_found" => reject(
            StatusCode::NOT_FOUND,
            "not_found",
            "Attempt does not exist.",
        ),
        "invalid" => reject(
            StatusCode::BAD_REQUEST,
            "invalid",
            "Invalid terminal ticket request.",
        ),
        "conflict" => reject(
            StatusCode::CONFLICT,
            "conflict",
            "This attempt cannot accept another terminal connection.",
        ),
        "restricted" => reject(
            StatusCode::LOCKED,
            "restricted",
            "Terminal access is unavailable during a strict exam.",
        ),
        "throttled" => reject(
            StatusCode::TOO_MANY_REQUESTS,
            "throttled",
            "Wait before requesting another ticket.",
        ),
        _ => unavailable(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_exact_origins_match() {
        let expected = TerminalOrigin::parse("https://learning.example.test", false).unwrap();
        let mut headers = HeaderMap::new();
        assert!(!expected.matches(&headers));
        headers.insert(
            header::ORIGIN,
            HeaderValue::from_static("https://learning.example.test.evil.test"),
        );
        assert!(!expected.matches(&headers));
        headers.insert(header::ORIGIN, expected.header.clone());
        assert!(expected.matches(&headers));
        headers.append(header::ORIGIN, expected.header.clone());
        assert!(!expected.matches(&headers));
    }

    #[test]
    fn plain_http_is_explicitly_limited_to_loopback() {
        assert!(TerminalOrigin::parse("http://127.0.0.1:8080", false).is_err());
        assert!(TerminalOrigin::parse("http://127.0.0.1:8080", true).is_ok());
        assert!(TerminalOrigin::parse("http://learning.example.test", true).is_err());
        assert!(TerminalOrigin::parse("https://learning.example.test/path", true).is_err());
    }
}
