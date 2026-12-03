//! Curated decks on the lesson page (ADR 0016): list the objective's
//! published decks and copy one into the learner's reviews.

use super::{editorial, locale, notebook, session_token};
use axum::{
    Form, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::post,
};
use learning_web::lesson_page::LessonDeck;
use serde::Deserialize;
use sqlx::PgPool;
use subtle::ConstantTimeEq;

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/lessons/{edition}/decks/{deck}", post(adopt))
        .layer(DefaultBodyLimit::max(1024))
}

pub(super) fn key(token: &str, edition: &str) -> String {
    notebook::form_key(token, &format!("decks/{edition}"))
}

#[derive(Deserialize)]
struct Listed {
    status: String,
    #[serde(default)]
    decks: Vec<LessonDeck>,
}

/// The lesson's published decks with the learner's progress; empty on failure.
pub(super) async fn list(pool: &PgPool, token: &str, edition: &str) -> Vec<LessonDeck> {
    let Ok(edition) = editorial::canonical_id(edition) else {
        return Vec::new();
    };
    let raw: Option<String> = sqlx::query_scalar("SELECT memory.lesson_decks($1,$2::uuid)::text")
        .bind(token)
        .bind(edition)
        .fetch_one(pool)
        .await
        .ok();
    raw.and_then(|raw| serde_json::from_str::<Listed>(&raw).ok())
        .filter(|listed| listed.status == "ok")
        .map(|listed| listed.decks)
        .unwrap_or_default()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Adopt {
    csrf: String,
}

#[derive(Deserialize)]
struct Outcome {
    status: String,
}

async fn adopt(
    State(pool): State<PgPool>,
    Path((code, edition, deck)): Path<(String, String, String)>,
    headers: HeaderMap,
    Form(form): Form<Adopt>,
) -> Result<Response, StatusCode> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let edition = editorial::canonical_id(&edition).map_err(|_| StatusCode::NOT_FOUND)?;
    if !bool::from(key(token, &edition).as_bytes().ct_eq(form.csrf.as_bytes())) {
        return Err(StatusCode::FORBIDDEN);
    }
    let raw: String = sqlx::query_scalar("SELECT memory.adopt_deck($1,$2::uuid,$3)::text")
        .bind(token)
        .bind(&edition)
        .bind(&deck)
        .fetch_one(&pool)
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let outcome: Outcome =
        serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    match outcome.status.as_str() {
        "ok" => Ok(notebook::private(
            Redirect::to(&format!("/{code}/lessons/{edition}#lesson-decks")).into_response(),
        )),
        "restricted" => Err(StatusCode::LOCKED),
        "not_found" => Err(StatusCode::NOT_FOUND),
        _ => Err(StatusCode::UNAUTHORIZED),
    }
}
