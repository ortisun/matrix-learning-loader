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
    practical_exam_tasks::ExamTask,
    practical_examination::{PracticalBlueprint, PracticalExam, PracticalResult, ReviewWindow},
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
        .route(
            "/{locale}/exams/practical/{attempt}/tasks/{ordinal}",
            post(save_task),
        )
        .route(
            "/{locale}/exams/practical/{attempt}/review/end",
            post(end_review),
        )
        // A task draft holds up to 16 KiB of notes.
        .layer(DefaultBodyLimit::max(64 * 1024))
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

fn task_csrf(token: &str, attempt: &str, ordinal: u32) -> String {
    notebook::form_key(token, &format!("practical-exam-task/{attempt}/{ordinal}"))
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
                    program_key: String::new(),
                    passing: None,
                    outcome: None,
                    previous: Vec::new(),
                    retake_csrf: None,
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
    previous: Option<String>,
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
    let previous = form
        .previous
        .as_deref()
        .map(editorial::canonical_id)
        .transpose()?;
    let expected = match &previous {
        Some(attempt) => super::examination::retake_csrf(token, &blueprint, attempt, true),
        None => start_csrf(token, &blueprint),
    };
    authoring::validate_form_key(&form.csrf, &expected)?;
    if !terminal.is_some_and(|Extension(terminal)| terminal.browser_enabled()) {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }

    let (status, attempt): (String, Option<String>) = sqlx::query_as(
        "SELECT status,attempt_id::text FROM examination.start_practical_attempt($1,$2::uuid,$3::uuid)",
    )
    .bind(token)
    .bind(blueprint)
    .bind(previous)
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

/// The tasks of a mock exam attempt; empty for a single laboratory.
async fn tasks(pool: &PgPool, token: &str, attempt: &str, open: bool) -> Result<Vec<ExamTask>> {
    let rows = sqlx::query(
        "SELECT ordinal,task_id,title,instructions,context,weight,domain,flagged,draft,revision,
         viewed_seconds,checks::text AS checks
         FROM examination.read_practical_exam_tasks($1,$2::uuid)",
    )
    .bind(token)
    .bind(attempt)
    .fetch_all(pool)
    .await
    .map_err(catalog_admin::database_error)?;
    rows.into_iter()
        .map(|row| {
            let ordinal = u32::try_from(row.get::<i32, _>("ordinal"))
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            let checks = row
                .get::<Option<String>, _>("checks")
                .map(|checks| serde_json::from_str(&checks))
                .transpose()
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            Ok(ExamTask {
                ordinal,
                id: row.get("task_id"),
                title: row.get("title"),
                instructions: row.get("instructions"),
                context: row.get("context"),
                weight: u32::try_from(row.get::<i32, _>("weight")).unwrap_or(0),
                domain: row.get("domain"),
                flagged: row.get("flagged"),
                draft: row.get("draft"),
                revision: row.get("revision"),
                viewed_seconds: u32::try_from(row.get::<i32, _>("viewed_seconds")).unwrap_or(0),
                checks,
                csrf: open.then(|| task_csrf(token, attempt, ordinal)),
                solution: None,
                lesson: None,
            })
        })
        .collect()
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
    let tasks = tasks(pool, token, &attempt, ready).await?;
    // A graded mock exam inside its review window (ADR 0032). The function is
    // owner-scoped; when it cannot be read, the page shows no window.
    let review_window = if report.is_some() && !tasks.is_empty() {
        sqlx::query_as::<_, (i64, bool)>(
            "SELECT ceil(extract(epoch FROM review_until-clock_timestamp()))::bigint,opened
               FROM simulation.my_review_window($1,$2::uuid)",
        )
        .bind(token)
        .bind(&attempt)
        .fetch_optional(pool)
        .await
        .ok()
        .flatten()
        .map(|(seconds_left, opened)| ReviewWindow {
            seconds_left,
            opened,
            end_csrf: review_end_csrf(token, &attempt),
        })
    } else {
        None
    };
    let review_terminal = review_window
        .as_ref()
        .is_some_and(|window| window.opened && terminal_available);
    Ok(PracticalExam {
        current: u32::from(!tasks.is_empty()),
        tasks,
        title: row.get("title"),
        state,
        access_profile: profile(row.get("access_profile"))?,
        instructions: row.get("instructions"),
        remaining_seconds: row.get("remaining_seconds"),
        submit_csrf: ready.then(|| submit_csrf(token, &attempt)),
        terminal_csrf: ((ready && terminal_available) || review_terminal)
            .then(|| terminal::csrf(token, &attempt)),
        id: attempt,
        result: report,
        review: None,
        review_window,
    })
}

fn review_end_csrf(token: &str, attempt: &str) -> String {
    notebook::form_key(token, &format!("exam-review-end/{attempt}"))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReviewForm {
    csrf: String,
}

/// End a graded mock exam's review now; the worker then removes its clusters.
async fn end_review(
    State(pool): State<PgPool>,
    Path((code, attempt)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<ReviewForm>,
) -> Result<Response> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let attempt = editorial::canonical_id(&attempt)?;
    authoring::validate_form_key(&form.csrf, &review_end_csrf(token, &attempt))?;
    let status: String = sqlx::query_scalar("SELECT simulation.end_review($1,$2::uuid)")
        .bind(token)
        .bind(&attempt)
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?;
    match status.as_str() {
        "ended" | "not_found" => Ok(notebook::private(
            Redirect::to(&format!("/{code}/exams/practical/{attempt}")).into_response(),
        )),
        _ => Err(StatusCode::UNAUTHORIZED),
    }
}

#[derive(Deserialize)]
pub(super) struct TaskQuery {
    #[serde(default)]
    task: Option<u32>,
}

async fn open(
    State(pool): State<PgPool>,
    terminal: Option<Extension<terminal::TerminalOrigin>>,
    Path((code, attempt)): Path<(String, String)>,
    axum::extract::Query(query): axum::extract::Query<TaskQuery>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let attempt = editorial::canonical_id(&attempt)?;
    // Opening a task of a running mock exam starts its clock.
    let current = query.task.unwrap_or(1);
    let _: String =
        sqlx::query_scalar("SELECT examination.view_practical_exam_task($1,$2::uuid,$3)")
            .bind(token)
            .bind(&attempt)
            .bind(i32::try_from(current).map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?)
            .fetch_one(&pool)
            .await
            .map_err(catalog_admin::database_error)?;
    let mut exam = read(
        &pool,
        token,
        attempt,
        terminal.is_some_and(|Extension(terminal)| terminal.browser_enabled()),
    )
    .await?;
    if !exam.tasks.is_empty() {
        exam.current = current.clamp(1, exam.tasks.len() as u32);
    }
    super::practical_exam_review::decorate(&pool, token, lang, &mut exam).await?;
    Ok(render(lang, Page::PracticalExam(Box::new(exam))))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TaskForm {
    csrf: String,
    revision: i32,
    #[serde(default)]
    flagged: Option<String>,
    draft: String,
}

/// Save a mock exam task's flag and notes, then return to it.
async fn save_task(
    State(pool): State<PgPool>,
    Path((code, attempt, ordinal)): Path<(String, String, u32)>,
    headers: HeaderMap,
    Form(form): Form<TaskForm>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let attempt = editorial::canonical_id(&attempt)?;
    authoring::validate_form_key(&form.csrf, &task_csrf(token, &attempt, ordinal))?;
    let (status, _): (String, Option<i32>) = sqlx::query_as(
        "SELECT status,revision FROM examination.save_practical_exam_task($1,$2::uuid,$3,$4,$5,$6)",
    )
    .bind(token)
    .bind(&attempt)
    .bind(i32::try_from(ordinal).map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?)
    .bind(form.revision)
    .bind(form.flagged.is_some())
    .bind(&form.draft)
    .fetch_one(&pool)
    .await
    .map_err(catalog_admin::database_error)?;
    match status.as_str() {
        "saved" => {
            Ok(Redirect::to(&format!("{}?task={ordinal}", path(lang, &attempt))).into_response())
        }
        "conflict" => Err(StatusCode::CONFLICT),
        "closed" => Ok(Redirect::to(&path(lang, &attempt)).into_response()),
        "invalid" => Err(StatusCode::UNPROCESSABLE_ENTITY),
        _ => Err(StatusCode::NOT_FOUND),
    }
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
