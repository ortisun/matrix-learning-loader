//! Active study time on lessons. PostgreSQL caps every heartbeat by the real
//! time elapsed since the previous one; the browser only reports activity.

use super::{editorial, notebook, session_token};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
};
use learning_web::lesson_page::StudyTime;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use subtle::ConstantTimeEq;

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/api/lessons/{edition}/study-time", post(record))
        .layer(DefaultBodyLimit::max(512))
}

fn csrf(token: &str, edition: &str) -> String {
    notebook::form_key(token, &format!("study-time/{edition}"))
}

#[derive(Deserialize)]
struct Totals {
    lesson_seconds: i64,
    topic_seconds: i64,
    today_seconds: i64,
}

/// Totals rendered with the lesson so the counter works without JavaScript.
pub(super) async fn totals(pool: &PgPool, token: &str, edition: &str) -> Option<StudyTime> {
    let raw: Option<String> =
        sqlx::query_scalar("SELECT workspace.read_study_time($1,$2::uuid)::text")
            .bind(token)
            .bind(edition)
            .fetch_one(pool)
            .await
            .ok()?;
    let totals: Totals = serde_json::from_str(&raw?).ok()?;
    Some(StudyTime {
        lesson_seconds: totals.lesson_seconds,
        topic_seconds: totals.topic_seconds,
        today_seconds: totals.today_seconds,
        csrf: csrf(token, edition),
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Beat {
    seconds: i32,
    csrf: String,
}

#[derive(Deserialize, Serialize)]
struct Recorded {
    status: String,
    #[serde(default)]
    lesson_seconds: i64,
    #[serde(default)]
    topic_seconds: i64,
    #[serde(default)]
    today_seconds: i64,
}

async fn record(
    State(pool): State<PgPool>,
    Path(edition): Path<String>,
    headers: HeaderMap,
    Json(beat): Json<Beat>,
) -> Response {
    let Some(token) = session_token(&headers) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Ok(edition) = editorial::canonical_id(&edition) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !bool::from(csrf(token, &edition).as_bytes().ct_eq(beat.csrf.as_bytes())) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !(0..=120).contains(&beat.seconds) {
        return StatusCode::UNPROCESSABLE_ENTITY.into_response();
    }
    let raw: Result<String, _> =
        sqlx::query_scalar("SELECT workspace.record_study_time($1,$2::uuid,$3)::text")
            .bind(token)
            .bind(&edition)
            .bind(beat.seconds)
            .fetch_one(&pool)
            .await;
    let Ok(Ok(recorded)) = raw.map(|raw| serde_json::from_str::<Recorded>(&raw)) else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let status = match recorded.status.as_str() {
        "recorded" => StatusCode::OK,
        "restricted" => StatusCode::LOCKED,
        "not_found" => StatusCode::NOT_FOUND,
        "invalid" => StatusCode::UNPROCESSABLE_ENTITY,
        _ => StatusCode::UNAUTHORIZED,
    };
    notebook::private((status, Json(recorded)).into_response())
}
