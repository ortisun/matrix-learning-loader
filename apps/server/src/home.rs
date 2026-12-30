//! Learner home: `workspace.home_dashboard` plus the readiness evaluation of
//! the focus program. Readiness is best effort; the home renders without it.

use super::lesson_completion;
use learning_domain::readiness::{EvaluatedProfile, ReadinessInput, evaluate};
use learning_web::{
    Locale,
    home_page::{HomeDashboard, ReadinessSummary},
};
use serde::Deserialize;
use sqlx::PgPool;

#[derive(Deserialize)]
struct Envelope {
    status: String,
}

/// The evaluated readiness of one program, or `None` when it has no profile
/// of its own. The home and the statistics page both read it.
pub(super) async fn readiness_profile(
    pool: &PgPool,
    token: &str,
    program: &str,
    version: &str,
) -> Option<EvaluatedProfile> {
    let payload: Option<String> =
        sqlx::query_scalar("SELECT analytics.readiness_input($1,$2::uuid,$3)::text")
            .bind(token)
            .bind(program)
            .bind(version)
            .fetch_one(pool)
            .await
            .ok()?;
    let input: ReadinessInput = serde_json::from_str(&payload?).ok()?;
    let profile = evaluate(input.selected?).ok()?;
    // The function falls back to another profile when this program has none.
    if profile.target.program_id != program || profile.target.version != version {
        return None;
    }
    Some(profile)
}

/// The readiness index in percent, or `None` without a profile or evidence.
pub(super) async fn readiness_percent(
    pool: &PgPool,
    token: &str,
    program: &str,
    version: &str,
) -> Option<u8> {
    let index = readiness_profile(pool, token, program, version)
        .await?
        .index_bps?;
    Some(((u32::from(index) + 50) / 100) as u8)
}

async fn readiness(
    pool: &PgPool,
    token: &str,
    program: &str,
    version: &str,
) -> Option<ReadinessSummary> {
    let profile = readiness_profile(pool, token, program, version).await?;
    Some(ReadinessSummary {
        title: profile.target.title,
        percent: profile
            .index_bps
            .map(|bps| ((u32::from(bps) + 50) / 100) as u8),
        assessed: profile.coverage.assessed,
        total: profile.coverage.total,
    })
}

/// The learner's home, or `None` when the session cannot read it.
pub(super) async fn load(pool: &PgPool, token: &str, locale: Locale) -> Option<HomeDashboard> {
    let raw: String = sqlx::query_scalar("SELECT workspace.home_dashboard($1,$2)::text")
        .bind(token)
        .bind(locale.code())
        .fetch_one(pool)
        .await
        .ok()?;
    let envelope: Envelope = serde_json::from_str(&raw).ok()?;
    if envelope.status != "ok" {
        return None;
    }
    let mut home: HomeDashboard = serde_json::from_str(&raw).ok()?;
    let completed = lesson_completion::completed(pool, token).await;
    for track in &mut home.tracks {
        let count = completed
            .keys()
            .filter(|(program, version, _)| *program == track.program && *version == track.version)
            .count() as i64;
        track.completed = count.min(track.lessons);
    }
    if let Some(track) = home.tracks.iter().find(|track| track.focus) {
        home.readiness = readiness(pool, token, &track.program, &track.version).await;
    }
    Some(home)
}
