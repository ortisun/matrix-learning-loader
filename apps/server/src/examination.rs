use super::{
    authoring, catalog_admin, editorial, error_notebook, exam_access, locale, notebook, render,
    session_token,
};
use axum::{
    Extension, Form, Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use learning_domain::examination::{self, AccessProfile, ExamResult, GradingInput};
use learning_web::{
    Locale, Page,
    examination::{
        AccessNotice, Blueprint, CompletionSource, ExamIndex, ExamNotice, Question, QuestionLink,
        SessionView,
    },
};
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Row, postgres::PgPoolOptions};

type Result<T> = std::result::Result<T, StatusCode>;

#[derive(Clone)]
struct GradingPool(PgPool);

pub(super) async fn with_grader(
    router: Router<PgPool>,
) -> std::result::Result<Router<PgPool>, Box<dyn std::error::Error>> {
    match std::env::var("EXAM_GRADING_DATABASE_URL") {
        Ok(url) => {
            let pool = PgPoolOptions::new()
                .max_connections(2)
                .connect_with(exam_access::database_options(&url)?)
                .await?;
            Ok(router.layer(Extension(GradingPool(pool))))
        }
        Err(std::env::VarError::NotPresent) => Ok(router),
        Err(error) => Err(error.into()),
    }
}

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/exams", get(index))
        .route("/{locale}/exams/start", post(start))
        .route("/{locale}/exams/{attempt}", get(open))
        .route("/{locale}/exams/{attempt}/answer", post(save))
        .route("/{locale}/exams/{attempt}/submit", post(submit))
        .layer(DefaultBodyLimit::max(8192))
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

fn attempt_path(lang: Locale, attempt: &str) -> String {
    format!("/{}/exams/{attempt}", lang.code())
}

fn start_csrf(token: &str, blueprint: &str) -> String {
    notebook::form_key(token, &format!("exam-start/{blueprint}"))
}

pub(super) fn retake_csrf(token: &str, blueprint: &str, previous: &str, practical: bool) -> String {
    let kind = if practical { "practical" } else { "theory" };
    notebook::form_key(token, &format!("exam-retake/{kind}/{blueprint}/{previous}"))
}

fn answer_csrf(token: &str, attempt: &str, ordinal: i32) -> String {
    notebook::form_key(token, &format!("exam-answer/{attempt}/{ordinal}"))
}

fn submit_csrf(token: &str, attempt: &str) -> String {
    notebook::form_key(token, &format!("exam-submit/{attempt}"))
}

#[derive(Deserialize)]
struct IndexQuery {
    program: Option<String>,
}

/// One row of `examination.my_exam_history`: kind, exam, program, passing
/// percentage, attempt state, score, maximum, finish day and minutes taken.
type OverviewRow = (
    String,
    String,
    String,
    Option<i32>,
    Option<String>,
    Option<f64>,
    Option<f64>,
    Option<String>,
    Option<i32>,
    Option<String>,
    bool,
);

async fn index(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    Query(query): Query<IndexQuery>,
    terminal: Option<Extension<super::terminal::TerminalOrigin>>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    catalog_admin::require_session(&pool, token).await?;
    let rows = sqlx::query("SELECT blueprint_id::text,title,program_name,duration_seconds,item_count,attempt_id::text,access_profile FROM examination.list_blueprints_with_profile($1,$2)")
        .bind(token).bind(lang.code()).fetch_all(&pool).await.map_err(catalog_admin::database_error)?;
    let blueprints = rows
        .into_iter()
        .map(|row| {
            let id: String = row.get("blueprint_id");
            let csrf = start_csrf(token, &id);
            Ok(Blueprint {
                id,
                title: row.get("title"),
                program: row.get("program_name"),
                duration_seconds: row.get("duration_seconds"),
                item_count: row.get("item_count"),
                access_profile: profile(row.get("access_profile"))?,
                attempt_id: row.get("attempt_id"),
                csrf,
                program_key: String::new(),
                passing: None,
                outcome: None,
                previous: Vec::new(),
                retake_csrf: None,
            })
        })
        .collect::<Result<Vec<Blueprint>>>()?;
    let mut blueprints = blueprints;
    let terminal_enabled = terminal.is_some_and(|Extension(terminal)| terminal.browser_enabled());
    let mut practical_blueprints =
        super::practical_examination::blueprints(&pool, token, lang, terminal_enabled).await?;
    let overview: Vec<OverviewRow> = sqlx::query_as(
        "SELECT kind,blueprint_id::text,program_id,passing_percent,state,score::float8,maximum::float8,
                to_char(finished_at AT TIME ZONE 'UTC','YYYY-MM-DD HH24:MI:SS.US'),
                (extract(epoch FROM finished_at-started_at)/60)::int,
                attempt_id::text,coalesce(can_retake,false)
           FROM examination.my_exam_history($1,$2)
           ORDER BY started_at DESC,attempt_id DESC",
    )
    .bind(token)
    .bind(lang.code())
    .fetch_all(&pool)
    .await
    .map_err(catalog_admin::database_error)?;
    for (
        kind,
        id,
        program,
        passing,
        state,
        score,
        maximum,
        finished,
        minutes,
        attempt,
        can_retake,
    ) in overview
    {
        let passing = passing.and_then(|passing| u8::try_from(passing).ok());
        let outcome = state.map(|state| learning_web::examination::ExamOutcome {
            state,
            score,
            maximum,
            finished,
            minutes: minutes.map(i64::from),
        });
        let practical = kind == "practical";
        let (current, key, threshold, latest, previous, retake) = if practical {
            let Some(card) = practical_blueprints.iter_mut().find(|card| card.id == id) else {
                continue;
            };
            (
                &card.attempt_id,
                &mut card.program_key,
                &mut card.passing,
                &mut card.outcome,
                &mut card.previous,
                &mut card.retake_csrf,
            )
        } else {
            let Some(card) = blueprints.iter_mut().find(|card| card.id == id) else {
                continue;
            };
            (
                &card.attempt_id,
                &mut card.program_key,
                &mut card.passing,
                &mut card.outcome,
                &mut card.previous,
                &mut card.retake_csrf,
            )
        };
        *key = program;
        *threshold = passing;
        if let (Some(attempt), Some(outcome)) = (attempt, outcome) {
            if current.as_ref() == Some(&attempt) {
                if can_retake && (!practical || terminal_enabled) {
                    *retake = Some(retake_csrf(token, &id, &attempt, practical));
                }
                *latest = Some(outcome);
            } else if outcome.done() {
                previous.push((attempt, outcome));
            }
        }
    }
    let program = query.program.filter(|program| {
        program.len() <= 120
            && program
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    });
    let tracked = super::tracks::listing(&pool, token, lang)
        .await
        .map(|(tracks, _)| tracks.into_iter().map(|track| track.title).collect())
        .unwrap_or_default();
    Ok(render(
        lang,
        Page::ExamIndex(ExamIndex {
            blueprints,
            practical_blueprints,
            program,
            tracked,
        }),
    ))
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
    headers: HeaderMap,
    grader: Option<Extension<GradingPool>>,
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
        Some(attempt) => retake_csrf(token, &blueprint, attempt, false),
        None => start_csrf(token, &blueprint),
    };
    authoring::validate_form_key(&form.csrf, &expected)?;
    if grader.is_none() {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    let (status, attempt): (String, Option<String>) = sqlx::query_as(
        "SELECT status,attempt_id::text FROM examination.start_attempt($1,$2::uuid,$3::uuid)",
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
            Ok(Redirect::to(&attempt_path(lang, &attempt)).into_response())
        }
        "not_found" => Err(StatusCode::NOT_FOUND),
        "busy" => Ok(exam_access::notice(lang, AccessNotice::Busy, None)),
        "restricted" => Ok(exam_access::notice(lang, AccessNotice::Restricted, None)),
        "unauthenticated" => Err(StatusCode::UNAUTHORIZED),
        "invalid" => Err(StatusCode::CONFLICT),
        _ => Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
}

fn profile(value: &str) -> Result<AccessProfile> {
    AccessProfile::parse(value).ok_or(StatusCode::SERVICE_UNAVAILABLE)
}

fn completion_source(value: Option<&str>) -> Result<Option<CompletionSource>> {
    match value {
        Some("manual") => Ok(Some(CompletionSource::Manual)),
        Some("deadline") => Ok(Some(CompletionSource::Deadline)),
        None => Ok(None),
        Some(_) => Err(StatusCode::SERVICE_UNAVAILABLE),
    }
}

#[derive(Deserialize)]
struct AuthorizedResult {
    #[serde(flatten)]
    raw: ExamResult,
    objective_minimum_bps: Option<u16>,
}

async fn session_view(
    pool: &PgPool,
    token: &str,
    attempt: String,
    ordinal: i32,
    notice: Option<ExamNotice>,
) -> Result<SessionView> {
    let row=sqlx::query("SELECT title,locale,remaining_seconds,state,items::text,result::text,access_profile,completion_source FROM examination.read_attempt_with_completion($1,$2::uuid)")
        .bind(token).bind(&attempt).fetch_optional(pool).await.map_err(catalog_admin::database_error)?
        .ok_or(StatusCode::NOT_FOUND)?;
    let state: String = row.get("state");
    let report = row
        .get::<Option<&str>, _>("result")
        .map(serde_json::from_str::<AuthorizedResult>)
        .transpose()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let qualification = report
        .as_ref()
        .and_then(|report| {
            report
                .objective_minimum_bps
                .map(|minimum| report.raw.objective_qualification(minimum))
        })
        .transpose()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let result = report.map(|report| report.raw);
    let mistake_csrf = result
        .iter()
        .flat_map(|result| &result.items)
        .filter(|item| item.earned == 0 && item.selected.is_some())
        .map(|item| {
            (
                item.ordinal,
                error_notebook::capture_csrf(token, "exam", &attempt, item.ordinal),
            )
        })
        .collect();
    let (nav, question) = if result.is_some() {
        (Vec::new(), None)
    } else {
        let items: Vec<Question> =
            serde_json::from_str(row.get("items")).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let nav = items
            .iter()
            .map(|item| QuestionLink {
                ordinal: item.ordinal,
                answered: item.selected.is_some(),
                flagged: item.flagged,
            })
            .collect();
        let question = items
            .into_iter()
            .find(|item| item.ordinal == ordinal)
            .ok_or(StatusCode::NOT_FOUND)?;
        (nav, Some(question))
    };
    let answer_csrf = answer_csrf(token, &attempt, ordinal);
    let submit_csrf = submit_csrf(token, &attempt);
    Ok(SessionView {
        id: attempt,
        title: row.get("title"),
        state,
        access_profile: profile(row.get("access_profile"))?,
        remaining_seconds: row.get("remaining_seconds"),
        nav,
        question,
        answer_csrf,
        submit_csrf,
        notice,
        result,
        qualification,
        completion_source: completion_source(row.get("completion_source"))?,
        mistake_csrf,
    })
}

#[derive(Deserialize)]
struct Navigation {
    question: Option<i32>,
    #[serde(default)]
    saved: bool,
}

async fn open(
    State(pool): State<PgPool>,
    Path((code, attempt)): Path<(String, String)>,
    Query(nav): Query<Navigation>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    catalog_admin::require_session(&pool, token).await?;
    let attempt = editorial::canonical_id(&attempt)?;
    let session = match session_view(
        &pool,
        token,
        attempt.clone(),
        nav.question.unwrap_or(1),
        nav.saved.then_some(ExamNotice::Saved),
    )
    .await
    {
        Ok(session) => session,
        // The strict-exam notice links every active attempt through this route.
        Err(StatusCode::NOT_FOUND)
            if super::practical_examination::is_readable(&pool, token, &attempt).await? =>
        {
            let target = super::practical_examination::path(lang, &attempt);
            return Ok(Redirect::to(&target).into_response());
        }
        Err(status) => return Err(status),
    };
    Ok(render(lang, Page::ExamSession(Box::new(session))))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AnswerForm {
    ordinal: i32,
    revision: i32,
    choice: Option<String>,
    flagged: Option<bool>,
    csrf: String,
}

fn accepts_json(headers: &HeaderMap) -> bool {
    let mut values = headers.get_all(header::ACCEPT).iter();
    matches!(
        (values.next(), values.next()),
        (Some(value), None) if value.as_bytes() == b"application/json"
    )
}

fn autosave_choice(choice: Option<&str>) -> Option<&str> {
    choice.map(|choice| {
        if choice.len() > 128 || choice.contains('\0') {
            // Examination option IDs are nonempty, printable ASCII. Preserve
            // the SQL authority check while avoiding an unencodable text bind.
            ""
        } else {
            choice
        }
    })
}

#[derive(Serialize)]
struct AutosaveSuccess {
    revision: i32,
}

#[derive(Serialize)]
struct AutosaveFailure {
    reason: &'static str,
}

fn autosave_response(status: &str, revision: Option<i32>) -> Result<Response> {
    match status {
        "saved" | "replayed" => Ok(Json(AutosaveSuccess {
            revision: revision.ok_or(StatusCode::INTERNAL_SERVER_ERROR)?,
        })
        .into_response()),
        "stale" | "expired" | "submitted" => Ok((
            StatusCode::CONFLICT,
            Json(AutosaveFailure {
                reason: match status {
                    "stale" => "stale",
                    "expired" => "expired",
                    _ => "submitted",
                },
            }),
        )
            .into_response()),
        "invalid" => Ok((
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(AutosaveFailure { reason: "invalid" }),
        )
            .into_response()),
        "restricted" => Err(StatusCode::LOCKED),
        "not_found" => Err(StatusCode::NOT_FOUND),
        "unauthenticated" => Err(StatusCode::UNAUTHORIZED),
        _ => Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
}

async fn save(
    State(pool): State<PgPool>,
    Path((code, attempt)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<AnswerForm>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let attempt = editorial::canonical_id(&attempt)?;
    authoring::validate_form_key(&form.csrf, &answer_csrf(token, &attempt, form.ordinal))?;
    let choice = form.choice.as_deref().filter(|choice| !choice.is_empty());
    let autosave = accepts_json(&headers);
    let (status, revision): (String, Option<i32>) = if autosave {
        sqlx::query_as(
            "SELECT status,revision FROM examination.autosave_answer($1,$2::uuid,$3,$4,$5,$6)",
        )
        .bind(token)
        .bind(&attempt)
        .bind(form.ordinal)
        .bind(form.revision)
        .bind(autosave_choice(choice))
        .bind(form.flagged.unwrap_or(false))
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?
    } else if choice.is_some_and(|choice| choice.len() > 128 || choice.contains('\0')) {
        ("invalid".to_owned(), None)
    } else {
        let status = sqlx::query_scalar("SELECT examination.save_answer($1,$2::uuid,$3,$4,$5,$6)")
            .bind(token)
            .bind(&attempt)
            .bind(form.ordinal)
            .bind(form.revision)
            .bind(choice)
            .bind(form.flagged.unwrap_or(false))
            .fetch_one(&pool)
            .await
            .map_err(catalog_admin::database_error)?;
        (status, None)
    };
    if autosave {
        return autosave_response(&status, revision);
    }
    let (code, notice) = match status.as_str() {
        "saved" | "replayed" => {
            return Ok(Redirect::to(&format!(
                "{}?question={}&saved=true",
                attempt_path(lang, &attempt),
                form.ordinal
            ))
            .into_response());
        }
        "submitted" => {
            return Ok(Redirect::to(&attempt_path(lang, &attempt)).into_response());
        }
        "stale" => (StatusCode::CONFLICT, ExamNotice::Stale),
        "expired" => (StatusCode::CONFLICT, ExamNotice::Expired),
        "invalid" => (StatusCode::UNPROCESSABLE_ENTITY, ExamNotice::Invalid),
        "restricted" => return Err(StatusCode::LOCKED),
        "not_found" => return Err(StatusCode::NOT_FOUND),
        "unauthenticated" => return Err(StatusCode::UNAUTHORIZED),
        _ => return Err(StatusCode::INTERNAL_SERVER_ERROR),
    };
    let session = session_view(&pool, token, attempt, form.ordinal, Some(notice)).await?;
    Ok((code, render(lang, Page::ExamSession(Box::new(session)))).into_response())
}

#[cfg(test)]
mod tests {
    use super::{accepts_json, autosave_choice};
    use axum::http::{HeaderMap, header};

    #[test]
    fn autosave_requires_an_exact_json_accept_header() {
        let mut headers = HeaderMap::new();
        assert!(!accepts_json(&headers));

        headers.insert(header::ACCEPT, "application/json".parse().unwrap());
        assert!(accepts_json(&headers));

        headers.insert(
            header::ACCEPT,
            "application/json, text/html".parse().unwrap(),
        );
        assert!(!accepts_json(&headers));

        headers.insert(
            header::ACCEPT,
            "application/json; charset=utf-8".parse().unwrap(),
        );
        assert!(!accepts_json(&headers));
    }

    #[test]
    fn autosave_replaces_unencodable_or_impossible_nonempty_choices() {
        assert_eq!(autosave_choice(None), None);
        assert_eq!(autosave_choice(Some("least")), Some("least"));
        assert_eq!(autosave_choice(Some("bad\0choice")), Some(""));
        assert_eq!(autosave_choice(Some(&"x".repeat(129))), Some(""));
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SubmitForm {
    csrf: String,
}

async fn submit(
    Path((code, attempt)): Path<(String, String)>,
    headers: HeaderMap,
    grader: Option<Extension<GradingPool>>,
    Form(form): Form<SubmitForm>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let attempt = editorial::canonical_id(&attempt)?;
    authoring::validate_form_key(&form.csrf, &submit_csrf(token, &attempt))?;
    let Extension(GradingPool(pool)) = grader.ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    // Keep the attempt lock from the first read through the terminal write.
    let mut tx = pool.begin().await.map_err(catalog_admin::database_error)?;
    let (status, inputs): (String, Option<String>) = sqlx::query_as(
        "SELECT status,inputs::text FROM examination.prepare_submission($1,$2::uuid)",
    )
    .bind(token)
    .bind(&attempt)
    .fetch_one(&mut *tx)
    .await
    .map_err(catalog_admin::database_error)?;
    match status.as_str() {
        "ready" => {
            let inputs = inputs.ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
            let inputs = serde_json::from_str::<Vec<GradingInput>>(&inputs)
                .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
            let result = examination::grade(inputs).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
            let result =
                serde_json::to_string(&result).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            let recorded: String =
                sqlx::query_scalar("SELECT examination.finish_submission($1,$2::uuid,$3::jsonb)")
                    .bind(token)
                    .bind(&attempt)
                    .bind(result)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(catalog_admin::database_error)?;
            match recorded.as_str() {
                "submitted" | "replayed" => {}
                "conflict" => return Err(StatusCode::CONFLICT),
                "restricted" => return Err(StatusCode::LOCKED),
                "not_found" => return Err(StatusCode::NOT_FOUND),
                "unauthenticated" => return Err(StatusCode::UNAUTHORIZED),
                _ => return Err(StatusCode::SERVICE_UNAVAILABLE),
            }
        }
        "replayed" => {}
        "restricted" => return Err(StatusCode::LOCKED),
        "not_found" => return Err(StatusCode::NOT_FOUND),
        "unauthenticated" => return Err(StatusCode::UNAUTHORIZED),
        _ => return Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
    tx.commit().await.map_err(catalog_admin::database_error)?;
    Ok(Redirect::to(&attempt_path(lang, &attempt)).into_response())
}
