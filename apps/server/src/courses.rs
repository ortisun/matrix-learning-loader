//! Courses and tracks (ADR 0035): `workspace.courses` answers the catalog,
//! one course and the courses of every track, with the learner's progress when
//! there is a session. The learner's goal for a course is still the enrolment
//! of ADR 0020, `workspace.save_track` and `workspace.archive_track`.

use super::{
    authoring, catalog_admin, editorial, home, locale, notebook, render, session_token, topics,
};
use axum::{
    Form, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use learning_domain::course::{self, LivePractice};
use learning_web::{
    Link, Locale, Page,
    courses_page::{Course, CoursePage, CoursesPage},
};
use serde::Deserialize;
use sqlx::PgPool;
use uuid::Uuid;

type Result<T> = std::result::Result<T, StatusCode>;

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/courses", get(index))
        .route("/{locale}/tracks", get(tracks))
        .route("/{locale}/programs/{id}", get(open))
        .route("/{locale}/programs/{id}/enrolment", post(enrol))
        .route("/{locale}/programs/{id}/leave", post(leave))
}

fn enrol_csrf(token: &str, program: &str) -> String {
    notebook::form_key(token, &format!("programs/{program}/enrolment"))
}

fn leave_csrf(token: &str, program: &str) -> String {
    notebook::form_key(token, &format!("programs/{program}/leave"))
}

#[derive(Deserialize)]
struct Listing {
    status: String,
    #[serde(default)]
    signed_in: bool,
    #[serde(default)]
    courses: Vec<Course>,
}

/// Every course, or only `program`, and whether the answer carries the
/// learner's own progress.
pub(super) async fn load(
    pool: &PgPool,
    token: Option<&str>,
    lang: Locale,
    program: Option<&str>,
) -> Result<(Vec<Course>, bool)> {
    let raw: String = sqlx::query_scalar("SELECT workspace.courses($1,$2,$3::uuid)::text")
        .bind(token)
        .bind(lang.code())
        .bind(program)
        .fetch_one(pool)
        .await
        .map_err(catalog_admin::database_error)?;
    let listing: Listing =
        serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if listing.status != "ok" {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    Ok((listing.courses, listing.signed_in))
}

/// The course a live practice belongs to, for the way back from it.
pub(super) async fn practice_course(pool: &PgPool, practice: LivePractice) -> Option<Link> {
    let (id, title) = sqlx::query_as(
        "SELECT public_id::text,name FROM catalog.public_program WHERE program_id=$1",
    )
    .bind(course::practice_course(practice))
    .fetch_optional(pool)
    .await
    .ok()??;
    Some(Link { id, title })
}

/// The same address shows learner data to a session, so no answer is stored.
fn answer(lang: Locale, page: Page) -> Response {
    notebook::private(render(lang, page))
}

/// The catalog. It is also the home of a visitor.
pub(super) async fn catalog(pool: &PgPool, headers: &HeaderMap, lang: Locale) -> Result<Response> {
    let token = session_token(headers);
    let (courses, signed_in) = load(pool, token, lang, None).await?;
    let request = Uuid::new_v4().to_string();
    let mut page = CoursesPage {
        courses,
        signed_in,
        ..CoursesPage::default()
    };
    if let Some(token) = token.filter(|_| signed_in) {
        (page.personal, page.can_manage, page.can_review) = tokio::try_join!(
            topics::listing(pool, token),
            catalog_admin::can_manage(pool, token),
            editorial::can_review(pool, token)
        )?;
        page.topic_csrf = notebook::form_key(token, &format!("topic/{request}"));
    }
    page.request = request;
    Ok(answer(lang, Page::Courses(Box::new(page))))
}

async fn index(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
) -> Result<Response> {
    catalog(&pool, &headers, locale(&code)?).await
}

async fn tracks(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let (courses, _) = load(&pool, session_token(&headers), lang, None).await?;
    Ok(answer(lang, Page::Tracks(courses)))
}

async fn open(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let id = editorial::canonical_id(&id).map_err(|_| StatusCode::NOT_FOUND)?;
    let token = session_token(&headers);
    let (mut courses, signed_in) = load(&pool, token, lang, Some(&id)).await?;
    let mut page = CoursePage {
        course: courses.pop().ok_or(StatusCode::NOT_FOUND)?,
        signed_in,
        request: Uuid::new_v4().to_string(),
        ..CoursePage::default()
    };
    if let Some(token) = token.filter(|_| signed_in) {
        page.enrol_csrf = enrol_csrf(token, &id);
        page.leave_csrf = leave_csrf(token, &id);
        if let Some(version) = page.course.version.as_deref() {
            page.readiness = home::readiness_percent(&pool, token, &id, version).await;
        }
    }
    Ok(answer(lang, Page::Course(Box::new(page))))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EnrolmentForm {
    csrf: String,
    request: String,
    version: String,
    #[serde(default)]
    exam_date: String,
    #[serde(default)]
    weekly_hours: String,
}

async fn enrol(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<EnrolmentForm>,
) -> Result<Response> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let id = editorial::canonical_id(&id)?;
    authoring::validate_form_key(&form.csrf, &enrol_csrf(token, &id))?;
    let request = editorial::canonical_id(&form.request)?;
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
            .bind(&id)
            .bind(&form.version)
            .bind(exam_date)
            .bind(weekly_hours)
            .fetch_one(&pool)
            .await
            .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
    match status.as_str() {
        "created" | "updated" | "replayed" => {
            Ok(Redirect::to(&format!("/{code}/programs/{id}")).into_response())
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
struct LeaveForm {
    csrf: String,
    track: String,
}

/// Leaving a course archives the goal. Notes, cards and completed lessons stay.
async fn leave(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<LeaveForm>,
) -> Result<Response> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let id = editorial::canonical_id(&id)?;
    authoring::validate_form_key(&form.csrf, &leave_csrf(token, &id))?;
    let track = editorial::canonical_id(&form.track)?;
    let status: String = sqlx::query_scalar("SELECT workspace.archive_track($1,$2::uuid)")
        .bind(token)
        .bind(&track)
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?;
    match status.as_str() {
        "archived" => Ok(Redirect::to(&format!("/{code}/courses")).into_response()),
        "restricted" => Err(StatusCode::FORBIDDEN),
        "not_found" => Err(StatusCode::NOT_FOUND),
        _ => Err(StatusCode::UNAUTHORIZED),
    }
}
