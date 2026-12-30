//! The learner's goals (ADR 0020), one per course they take:
//! `workspace.learner_tracks` plus the readiness of each program, evaluated as
//! on the home page. Today, the map, the exams and the statistics read them;
//! `courses` shows and changes them.

use super::{catalog_admin, home};
use axum::http::StatusCode;
use learning_web::{Locale, tracks_page::Track};
use serde::Deserialize;
use sqlx::PgPool;

type Result<T> = std::result::Result<T, StatusCode>;

#[derive(Deserialize)]
struct Listing {
    status: String,
    #[serde(default)]
    tracks: Vec<Track>,
}

/// The learner's active goals with the readiness of each program.
pub(super) async fn listing(pool: &PgPool, token: &str, lang: Locale) -> Result<Vec<Track>> {
    let raw: String = sqlx::query_scalar("SELECT workspace.learner_tracks($1,$2)::text")
        .bind(token)
        .bind(lang.code())
        .fetch_one(pool)
        .await
        .map_err(catalog_admin::database_error)?;
    let listing: Listing =
        serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    match listing.status.as_str() {
        "ok" => {}
        "restricted" => return Err(StatusCode::FORBIDDEN),
        _ => return Err(StatusCode::UNAUTHORIZED),
    }
    let mut tracks = listing.tracks;
    for track in &mut tracks {
        track.readiness =
            home::readiness_percent(pool, token, &track.program, &track.version).await;
    }
    Ok(tracks)
}
