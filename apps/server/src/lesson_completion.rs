//! Lesson completion (ADR 0013): the learner marks a lesson as done at the
//! end of the lesson page, with a no-script form, and can undo it.

use super::{editorial, locale, notebook, session_token};
use axum::{
    Form, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::post,
};
use serde::Deserialize;
use sqlx::PgPool;
use std::collections::HashMap;
use subtle::ConstantTimeEq;

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/lessons/{edition}/completion", post(change))
        .layer(DefaultBodyLimit::max(1024))
}

/// Session-bound key that the completion form echoes.
pub(super) fn key(token: &str, edition: &str) -> String {
    notebook::form_key(token, &format!("completion/{edition}"))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    completed: String,
    csrf: String,
}

#[derive(Deserialize)]
struct Outcome {
    status: String,
}

async fn change(
    State(pool): State<PgPool>,
    Path((code, edition)): Path<(String, String)>,
    headers: HeaderMap,
    Form(change): Form<Change>,
) -> Result<Response, StatusCode> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let edition = editorial::canonical_id(&edition).map_err(|_| StatusCode::NOT_FOUND)?;
    if !bool::from(
        key(token, &edition)
            .as_bytes()
            .ct_eq(change.csrf.as_bytes()),
    ) {
        return Err(StatusCode::FORBIDDEN);
    }
    let completed = match change.completed.as_str() {
        "true" => true,
        "false" => false,
        _ => return Err(StatusCode::UNPROCESSABLE_ENTITY),
    };
    let raw: String =
        sqlx::query_scalar("SELECT workspace.set_lesson_completion($1,$2::uuid,$3)::text")
            .bind(token)
            .bind(&edition)
            .bind(completed)
            .fetch_one(&pool)
            .await
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let outcome: Outcome =
        serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    match outcome.status.as_str() {
        "ok" => Ok(notebook::private(
            // The completion closes the lesson's practice (questions, the lab
            // of its topic and the review), so a finished lesson leads to the
            // next one.
            Redirect::to(&format!(
                "/{code}/lessons/{edition}#{}",
                if completed {
                    "lesson-pager"
                } else {
                    "lesson-completion"
                }
            ))
            .into_response(),
        )),
        "restricted" => Err(StatusCode::LOCKED),
        "not_found" => Err(StatusCode::NOT_FOUND),
        "invalid" => Err(StatusCode::UNPROCESSABLE_ENTITY),
        _ => Err(StatusCode::UNAUTHORIZED),
    }
}

#[derive(Deserialize)]
struct Completed {
    program: String,
    version: String,
    lesson: String,
    completed_at: String,
}

/// Completed lessons keyed by (public program id, version, lesson id), with
/// the completion time. Empty when the read fails.
pub(super) async fn completed(
    pool: &PgPool,
    token: &str,
) -> HashMap<(String, String, String), String> {
    let raw: Option<String> = sqlx::query_scalar("SELECT workspace.completed_lessons($1)::text")
        .bind(token)
        .fetch_one(pool)
        .await
        .ok()
        .flatten();
    raw.and_then(|raw| serde_json::from_str::<Vec<Completed>>(&raw).ok())
        .unwrap_or_default()
        .into_iter()
        .map(|mark| ((mark.program, mark.version, mark.lesson), mark.completed_at))
        .collect()
}
