use super::{notebook, render, session_token};
use axum::{
    extract::{FromRequestParts, MatchedPath, RawPathParams, Request, State},
    http::{Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};
use learning_web::{Locale, Page, examination::AccessNotice};
use sqlx::{PgPool, postgres::PgConnectOptions};
use std::time::Duration;
use uuid::Uuid;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);
const COMPLETION_TIMEOUT: Duration = Duration::from_secs(4);

pub(super) fn database_options(url: &str) -> Result<PgConnectOptions, sqlx::Error> {
    // Dropping a request does not cancel a statement already running on the
    // server. Bound the statement below the margin on a live request permit.
    Ok(url.parse::<PgConnectOptions>()?.options([
        ("statement_timeout", "3500"),
        ("idle_in_transaction_session_timeout", "3500"),
    ]))
}

enum Operation {
    Study,
    Resume,
    Attempt(Uuid),
}

impl Operation {
    fn database_scope(self) -> (&'static str, Option<String>) {
        match self {
            Self::Study => ("study", None),
            Self::Resume => ("resume", None),
            Self::Attempt(id) => ("attempt", Some(id.to_string())),
        }
    }
}

pub(super) fn notice(locale: Locale, reason: AccessNotice, attempt: Option<String>) -> Response {
    let status = match reason {
        AccessNotice::Restricted => StatusCode::LOCKED,
        AccessNotice::Busy => StatusCode::CONFLICT,
    };
    notebook::private(
        (status, render(locale, Page::ExamAccess { reason, attempt })).into_response(),
    )
}

fn error(status: StatusCode) -> Response {
    notebook::private(status.into_response())
}

pub(super) async fn enforce(
    State(pool): State<PgPool>,
    path: MatchedPath,
    request: Request,
    next: Next,
) -> Response {
    let route = path.as_str();
    let read_only = matches!(*request.method(), Method::GET | Method::HEAD);
    let posting = request.method() == Method::POST;
    // Starting an exam needs exclusive admission. Its SQL entry point acquires it
    // directly, so a request must not reserve a study permit for its own start.
    if matches!(
        route,
        "/{locale}/exams/start" | "/{locale}/exams/practical/start"
    ) && posting
    {
        return next.run(request).await;
    }
    // Revoking an MCP grant releases nothing and stays available during a
    // closed-book exam. Its SQL function authenticates the exact membership.
    if route == super::mcp_connections::REVOKE && posting {
        return next.run(request).await;
    }
    let public_catalog = matches!(
        route,
        "/{locale}" | "/{locale}/courses" | "/{locale}/tracks" | "/{locale}/programs/{id}"
    );
    let Some(token) = session_token(request.headers()).map(str::to_owned) else {
        return if public_catalog {
            next.run(request).await
        } else {
            error(StatusCode::UNAUTHORIZED)
        };
    };

    let language = request
        .uri()
        .path()
        .split('/')
        .nth(1)
        .and_then(Locale::parse);
    let (mut parts, body) = request.into_parts();
    let operation = match route {
        "/{locale}/exams" if read_only => Operation::Resume,
        "/{locale}/exams/{attempt}" | "/{locale}/exams/practical/{attempt}" if read_only => {
            attempt_operation(&mut parts, "attempt").await
        }
        "/{locale}/exams/{attempt}/answer"
        | "/{locale}/exams/{attempt}/submit"
        | "/{locale}/exams/practical/{attempt}"
            if posting =>
        {
            attempt_operation(&mut parts, "attempt").await
        }
        // A closed-book practical attempt keeps its own terminal. PostgreSQL
        // still decides whether the attempt is the active one.
        "/api/lab-attempts/{id}/terminal-tickets" if posting => {
            attempt_operation(&mut parts, "id").await
        }
        _ => Operation::Study,
    };
    let request = Request::from_parts(parts, body);
    let (kind, attempt) = operation.database_scope();
    let deadline = tokio::time::Instant::now() + REQUEST_TIMEOUT;
    let admission = sqlx::query_as::<_, (String, Option<String>, Option<String>)>(
        "SELECT status,permit_id::text,active_attempt_id::text
         FROM examination.begin_web_request($1,$2,$3::uuid)",
    )
    .bind(&token)
    .bind(kind)
    .bind(attempt);
    let Ok(access) = tokio::time::timeout_at(deadline, admission.fetch_one(&pool)).await else {
        return error(StatusCode::GATEWAY_TIMEOUT);
    };
    let permit = match access {
        Ok((status, Some(permit), _)) if status == "allowed" => permit,
        Ok((status, _, active)) if status == "restricted" => {
            return if let Some(locale) = language.filter(|_| read_only) {
                notice(locale, AccessNotice::Restricted, active)
            } else {
                error(StatusCode::LOCKED)
            };
        }
        Ok((status, _, _)) if status == "unauthenticated" => {
            return if public_catalog {
                next.run(request).await
            } else {
                error(StatusCode::UNAUTHORIZED)
            };
        }
        _ => return error(StatusCode::SERVICE_UNAVAILABLE),
    };

    // Do not return any handler output after the permit expires or its session
    // is revoked. A canceled handler leaves its short lease to expire.
    if tokio::time::Instant::now() >= deadline {
        return error(StatusCode::GATEWAY_TIMEOUT);
    }
    let Ok(response) = tokio::time::timeout_at(deadline, next.run(request)).await else {
        return error(StatusCode::GATEWAY_TIMEOUT);
    };
    let completion =
        sqlx::query_scalar::<_, bool>("SELECT examination.finish_web_request($1,$2::uuid)")
            .bind(&token)
            .bind(permit);
    match tokio::time::timeout_at(deadline + COMPLETION_TIMEOUT, completion.fetch_one(&pool)).await
    {
        Ok(Ok(true)) => response,
        Ok(Ok(false)) => error(StatusCode::UNAUTHORIZED),
        Ok(Err(_)) => error(StatusCode::SERVICE_UNAVAILABLE),
        Err(_) => error(StatusCode::GATEWAY_TIMEOUT),
    }
}

async fn attempt_operation(parts: &mut axum::http::request::Parts, parameter: &str) -> Operation {
    RawPathParams::from_request_parts(parts, &())
        .await
        .ok()
        .and_then(|params| {
            params
                .iter()
                .find(|(name, _)| *name == parameter)
                .and_then(|(_, value)| Uuid::parse_str(value).ok())
        })
        .map_or(Operation::Study, Operation::Attempt)
}
