use super::{
    authoring, catalog_admin, editorial, exam_access, locale, notebook, render, session_token,
    terminal,
};
use axum::{
    Extension, Form, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use learning_domain::{examination::AccessProfile, practical::practical_grade};
use learning_web::{
    LabCriterionResult, Locale, Page,
    examination::AccessNotice,
    practical_examination::{PracticalBlueprint, PracticalExam, PracticalResult},
};
use serde::Deserialize;
use sqlx::{PgPool, Row};

type Result<T> = std::result::Result<T, StatusCode>;

/// Whether the session can open this practical attempt. The theoretical
/// session route uses it to forward a strict-exam return link.
pub(super) async fn is_readable(pool: &PgPool, token: &str, attempt: &str) -> Result<bool> {
    sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT FROM examination.read_practical_attempt($1,$2::uuid))",
    )
    .bind(token)
    .bind(attempt)
    .fetch_one(pool)
    .await
    .map_err(catalog_admin::database_error)
}

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/exams/practical/start", post(start))
        .route(
            "/{locale}/exams/practical/{attempt}",
            get(open).post(submit),
        )
        .layer(DefaultBodyLimit::max(4096))
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

pub(super) fn path(locale: Locale, attempt: &str) -> String {
    format!("/{}/exams/practical/{attempt}", locale.code())
}

fn start_csrf(token: &str, blueprint: &str) -> String {
    notebook::form_key(token, &format!("practical-exam-start/{blueprint}"))
}

fn submit_csrf(token: &str, attempt: &str) -> String {
    notebook::form_key(token, &format!("practical-exam-submit/{attempt}"))
}

pub(super) async fn blueprints(
    pool: &PgPool,
    token: &str,
    locale: Locale,
    start_available: bool,
) -> Result<Vec<PracticalBlueprint>> {
    let rows = sqlx::query(
        "SELECT blueprint_id::text,title,program_name,duration_seconds,attempt_id::text,access_profile
         FROM examination.list_practical_blueprints_with_profile($1,$2)",
    )
    .bind(token)
    .bind(locale.code())
    .fetch_all(pool)
    .await
    .map_err(catalog_admin::database_error)?;

    rows.into_iter()
        .filter_map(|row| {
            let attempt_id: Option<String> = row.get("attempt_id");
            if attempt_id.is_none() && !start_available {
                return None;
            }
            let id: String = row.get("blueprint_id");
            Some(
                profile(row.get("access_profile")).map(|access_profile| PracticalBlueprint {
                    csrf: start_csrf(token, &id),
                    id,
                    title: row.get("title"),
                    program: row.get("program_name"),
                    duration_seconds: row.get("duration_seconds"),
                    access_profile,
                    attempt_id,
                }),
            )
        })
        .collect()
}

fn profile(value: &str) -> Result<AccessProfile> {
    AccessProfile::parse_practical(value).ok_or(StatusCode::SERVICE_UNAVAILABLE)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StartForm {
    blueprint: String,
    csrf: String,
}

async fn start(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    terminal: Option<Extension<terminal::TerminalOrigin>>,
    headers: HeaderMap,
    Form(form): Form<StartForm>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let blueprint = editorial::canonical_id(&form.blueprint)?;
    authoring::validate_form_key(&form.csrf, &start_csrf(token, &blueprint))?;
    if !terminal.is_some_and(|Extension(terminal)| terminal.browser_enabled()) {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }

    let (status, attempt): (String, Option<String>) = sqlx::query_as(
        "SELECT status,attempt_id::text FROM examination.start_practical_attempt($1,$2::uuid)",
    )
    .bind(token)
    .bind(blueprint)
    .fetch_one(&pool)
    .await
    .map_err(catalog_admin::database_error)?;
    match status.as_str() {
        "created" | "replayed" => {
            let attempt = attempt.ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
            Ok(Redirect::to(&path(lang, &attempt)).into_response())
        }
        "restricted" => Ok(exam_access::notice(lang, AccessNotice::Restricted, None)),
        "busy" => Ok(exam_access::notice(lang, AccessNotice::Busy, None)),
        "unauthenticated" => Err(StatusCode::UNAUTHORIZED),
        "not_found" => Err(StatusCode::NOT_FOUND),
        "limit" => Err(StatusCode::TOO_MANY_REQUESTS),
        _ => Err(StatusCode::SERVICE_UNAVAILABLE),
    }
}

fn result(data: &str) -> Result<PracticalResult> {
    let grade = practical_grade(data).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(PracticalResult {
        score: grade.score,
        maximum: grade.maximum,
        criteria: grade
            .criteria
            .into_iter()
            .map(|criterion| LabCriterionResult {
                path: criterion.path,
                earned: criterion.earned,
                possible: criterion.possible,
            })
            .collect(),
    })
}

async fn read(
    pool: &PgPool,
    token: &str,
    attempt: String,
    terminal_available: bool,
) -> Result<PracticalExam> {
    let row = sqlx::query(
        "SELECT title,state,instructions,remaining_seconds,result::text AS result,access_profile
         FROM examination.read_practical_attempt_with_profile($1,$2::uuid)",
    )
    .bind(token)
    .bind(&attempt)
    .fetch_optional(pool)
    .await
    .map_err(catalog_admin::database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    let state: String = row.get("state");
    let ready = state == "ready";
    let report = if state == "completed" {
        let encoded = row
            .get::<Option<&str>, _>("result")
            .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
        Some(result(encoded)?)
    } else {
        None
    };
    Ok(PracticalExam {
        title: row.get("title"),
        state,
        access_profile: profile(row.get("access_profile"))?,
        instructions: row.get("instructions"),
        remaining_seconds: row.get("remaining_seconds"),
        submit_csrf: ready.then(|| submit_csrf(token, &attempt)),
        terminal_csrf: (ready && terminal_available).then(|| terminal::csrf(token, &attempt)),
        id: attempt,
        result: report,
    })
}

async fn open(
    State(pool): State<PgPool>,
    terminal: Option<Extension<terminal::TerminalOrigin>>,
    Path((code, attempt)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let attempt = editorial::canonical_id(&attempt)?;
    let exam = read(
        &pool,
        token,
        attempt,
        terminal.is_some_and(|Extension(terminal)| terminal.browser_enabled()),
    )
    .await?;
    Ok(render(lang, Page::PracticalExam(Box::new(exam))))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SubmitForm {
    csrf: String,
}

async fn submit(
    State(pool): State<PgPool>,
    terminal: Option<Extension<terminal::TerminalOrigin>>,
    Path((code, attempt)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<SubmitForm>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let attempt = editorial::canonical_id(&attempt)?;
    authoring::validate_form_key(&form.csrf, &submit_csrf(token, &attempt))?;
    let status: String =
        sqlx::query_scalar("SELECT examination.submit_practical_attempt($1,$2::uuid)")
            .bind(token)
            .bind(&attempt)
            .fetch_one(&pool)
            .await
            .map_err(catalog_admin::database_error)?;
    match status.as_str() {
        "submitted" | "replayed" => Ok(Redirect::to(&path(lang, &attempt)).into_response()),
        "restricted" => Ok(exam_access::notice(lang, AccessNotice::Restricted, None)),
        "unauthenticated" => Err(StatusCode::UNAUTHORIZED),
        "not_found" => Err(StatusCode::NOT_FOUND),
        "unavailable" => {
            let exam = read(
                &pool,
                token,
                attempt,
                terminal.is_some_and(|Extension(terminal)| terminal.browser_enabled()),
            )
            .await?;
            Ok((
                StatusCode::CONFLICT,
                render(lang, Page::PracticalExam(Box::new(exam))),
            )
                .into_response())
        }
        _ => Err(StatusCode::SERVICE_UNAVAILABLE),
    }
}
