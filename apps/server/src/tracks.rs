//! The learner's tracks (ADR 0020): `workspace.learner_tracks` plus the
//! readiness of each program, evaluated as on the home page.

use super::{authoring, catalog_admin, editorial, home, locale, notebook, render, session_token};
use axum::{
    Form, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use learning_web::{
    Locale, Page,
    tracks_page::{ProgramChoice, Track, TracksPage},
};
use serde::Deserialize;
use sqlx::PgPool;
use uuid::Uuid;

type Result<T> = std::result::Result<T, StatusCode>;

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/tracks", get(open).post(save))
        .route("/{locale}/tracks/{track}/archive", post(archive))
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

fn create_csrf(token: &str) -> String {
    notebook::form_key(token, "tracks")
}

fn archive_csrf(token: &str, track: &str) -> String {
    notebook::form_key(token, &format!("tracks/{track}/archive"))
}

#[derive(Deserialize)]
struct Listing {
    status: String,
    #[serde(default)]
    tracks: Vec<Track>,
    #[serde(default)]
    programs: Vec<ProgramChoice>,
}

/// The learner's active tracks with the readiness of each program, and the
/// programs a track can follow. Today's plan reads the tracks too.
pub(super) async fn listing(
    pool: &PgPool,
    token: &str,
    lang: Locale,
) -> Result<(Vec<Track>, Vec<ProgramChoice>)> {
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
        track.readiness = home::readiness_profile(pool, token, &track.program, &track.version)
            .await
            .and_then(|profile| profile.index_bps)
            .map(|bps| ((u32::from(bps) + 50) / 100) as u8);
    }
    Ok((tracks, listing.programs))
}

#[derive(Deserialize)]
struct TracksQuery {
    kind: Option<String>,
}

async fn open(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    Query(query): Query<TracksQuery>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let (mut tracks, programs) = listing(&pool, token, lang).await?;
    for track in &mut tracks {
        track.archive_csrf = archive_csrf(token, &track.track);
    }
    let request = Uuid::new_v4().to_string();
    Ok(render(
        lang,
        Page::Tracks(Box::new(TracksPage {
            tracks,
            programs,
            personal: super::topics::listing(&pool, token).await?,
            topic_csrf: notebook::form_key(token, &format!("topic/{request}")),
            request,
            csrf: create_csrf(token),
            kind: learning_web::tracks_page::form_kind(query.kind.as_deref()).to_owned(),
        })),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TrackForm {
    csrf: String,
    request: String,
    /// `program-uuid:version`.
    program: String,
    #[serde(default)]
    exam_date: String,
    #[serde(default)]
    weekly_hours: String,
}

async fn save(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
    Form(form): Form<TrackForm>,
) -> Result<Response> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    authoring::validate_form_key(&form.csrf, &create_csrf(token))?;
    let request = editorial::canonical_id(&form.request)?;
    let (program, version) = form
        .program
        .split_once(':')
        .ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    let program = editorial::canonical_id(program)?;
    let exam_date = Some(form.exam_date.trim()).filter(|date| !date.is_empty());
    let weekly_hours = match form.weekly_hours.trim() {
        "" => None,
        hours => Some(
            hours
                .parse::<i32>()
                .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?,
        ),
    };
    let status: String =
        sqlx::query_scalar("SELECT workspace.save_track($1,$2::uuid,$3::uuid,$4,$5::date,$6)")
            .bind(token)
            .bind(request)
            .bind(program)
            .bind(version)
            .bind(exam_date)
            .bind(weekly_hours)
            .fetch_one(&pool)
            .await
            .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
    match status.as_str() {
        "created" | "updated" | "replayed" => {
            Ok(Redirect::to(&format!("/{code}/tracks")).into_response())
        }
        "invalid" => Err(StatusCode::UNPROCESSABLE_ENTITY),
        "restricted" => Err(StatusCode::FORBIDDEN),
        "not_found" => Err(StatusCode::NOT_FOUND),
        "conflict" => Err(StatusCode::CONFLICT),
        _ => Err(StatusCode::UNAUTHORIZED),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ArchiveForm {
    csrf: String,
}

async fn archive(
    State(pool): State<PgPool>,
    Path((code, track)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<ArchiveForm>,
) -> Result<Response> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let track = editorial::canonical_id(&track)?;
    authoring::validate_form_key(&form.csrf, &archive_csrf(token, &track))?;
    let status: String = sqlx::query_scalar("SELECT workspace.archive_track($1,$2::uuid)")
        .bind(token)
        .bind(&track)
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?;
    match status.as_str() {
        "archived" => Ok(Redirect::to(&format!("/{code}/tracks")).into_response()),
        "restricted" => Err(StatusCode::FORBIDDEN),
        "not_found" => Err(StatusCode::NOT_FOUND),
        _ => Err(StatusCode::UNAUTHORIZED),
    }
}
