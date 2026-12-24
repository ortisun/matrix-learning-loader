use super::{error_notebook, locale, notebook, render, session, session_token};
use axum::{
    Form,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
};
use learning_domain::assessment::{
    SINGLE_CHOICE_EXACT_POLICY, SingleChoiceError, SingleChoiceEvaluator, SingleChoiceGrading,
    SingleChoiceOutcome, SingleChoicePrompt, SingleChoiceResult,
};
use learning_web::{
    Page,
    assessment::{PracticeAttempt, PracticeList, PracticeOption},
    lesson_page::LessonQuestion,
};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Deserialize;
use sqlx::{PgPool, Row, postgres::PgRow};
use subtle::ConstantTimeEq;
use uuid::Uuid;

type Result<T> = std::result::Result<T, StatusCode>;

const PRACTICE_PAGE_SIZE: u32 = 50;
const MAX_PRACTICE_PAGE: u32 = 10_000;

fn db(_: sqlx::Error) -> StatusCode {
    StatusCode::SERVICE_UNAVAILABLE
}

fn require_session(headers: &HeaderMap) -> Result<&str> {
    session_token(headers).ok_or(StatusCode::UNAUTHORIZED)
}

fn verify_form(token: &str, scope: &str, field: &str) -> Result<()> {
    let expected = notebook::form_key(token, scope);
    if !bool::from(expected.as_bytes().ct_eq(field.as_bytes())) {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(())
}

fn start_scope(edition: &str, item: &str, revision: i32, request: &str) -> String {
    format!("practice-start/{edition}/{item}/{revision}/{request}")
}

fn practice_page(page: Option<u32>) -> Result<(u32, i64)> {
    let page = page.unwrap_or(1);
    if !(1..=MAX_PRACTICE_PAGE).contains(&page) {
        return Err(StatusCode::BAD_REQUEST);
    }
    Ok((page, i64::from((page - 1) * PRACTICE_PAGE_SIZE)))
}

fn parse_prompt(row: &PgRow) -> Result<SingleChoicePrompt> {
    Ok(SingleChoicePrompt {
        id: row.get("prompt_id"),
        stem: row.get("stem"),
        options: serde_json::from_str(row.get::<&str, _>("options"))
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?,
    })
}

pub(super) async fn list(
    State(pool): State<PgPool>,
    Path((code, edition)): Path<(String, String)>,
    Query(query): Query<ListQuery>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = require_session(&headers)?;
    let mut tx = notebook::scoped(&pool, token).await?;
    let title = notebook::context(&mut tx, &edition, lang).await?;
    let (page, offset) = practice_page(query.page)?;
    let mut rows = sqlx::query(
        "SELECT p.item_id,p.revision,p.stem,gen_random_uuid()::text AS request
           FROM assessment.approved_prompt p JOIN content.approved_edition e
                USING(program_id,curriculum_version,objective_id,locale)
          WHERE e.edition_id=$1::uuid
          ORDER BY p.item_id,p.revision DESC LIMIT $2 OFFSET $3",
    )
    .bind(&edition)
    .bind(i64::from(PRACTICE_PAGE_SIZE + 1))
    .bind(offset)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    tx.commit().await.map_err(db)?;
    let has_next = rows.len() > PRACTICE_PAGE_SIZE as usize;
    rows.truncate(PRACTICE_PAGE_SIZE as usize);
    let options = rows
        .into_iter()
        .map(|row| {
            let item: String = row.get("item_id");
            let revision: i32 = row.get("revision");
            let request: String = row.get("request");
            let csrf = notebook::form_key(token, &start_scope(&edition, &item, revision, &request));
            PracticeOption {
                id: item,
                title: row.get("stem"),
                revision,
                request,
                csrf,
            }
        })
        .collect();
    Ok(notebook::private(render(
        lang,
        Page::PracticeList(PracticeList {
            edition,
            title,
            page,
            has_next,
            options,
        }),
    )))
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ListQuery {
    page: Option<u32>,
}

#[derive(Deserialize)]
pub(super) struct Start {
    item: String,
    revision: i32,
    request: String,
    csrf: String,
}

pub(super) async fn start(
    State(pool): State<PgPool>,
    Path((code, edition)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<Start>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = require_session(&headers)?;
    verify_form(
        token,
        &start_scope(&edition, &form.item, form.revision, &form.request),
        &form.csrf,
    )?;
    Uuid::parse_str(&form.request).map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
    let mut tx = notebook::scoped(&pool, token).await?;
    notebook::context(&mut tx, &edition, lang).await?;
    let selected = sqlx::query_scalar::<_, Option<String>>(
        "SELECT assessment.start_attempt($1::uuid,$2::uuid,$3,$4)::text",
    )
    .bind(form.request)
    .bind(edition)
    .bind(form.item)
    .bind(form.revision)
    .fetch_one(&mut *tx)
    .await
    .map_err(
        |error| match error.as_database_error().and_then(|e| e.code()).as_deref() {
            Some("23505") => StatusCode::CONFLICT,
            Some("22023") => StatusCode::UNPROCESSABLE_ENTITY,
            _ => db(error),
        },
    )?
    .ok_or(StatusCode::NOT_FOUND)?;
    tx.commit().await.map_err(db)?;
    Ok(attempt_redirect(&code, &selected))
}

pub(super) async fn open(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = require_session(&headers)?;
    Uuid::parse_str(&id).map_err(|_| StatusCode::NOT_FOUND)?;
    let mut tx = notebook::scoped(&pool, token).await?;
    let row = sqlx::query(
        "SELECT p.edition_id::text,p.item_id AS prompt_id,p.stem,p.options::text,
                p.authoritative_references,r.result::text
           FROM assessment.my_prompt p LEFT JOIN assessment.my_result r USING(attempt_id)
          WHERE p.attempt_id=$1::uuid AND p.locale=$2",
    )
    .bind(&id)
    .bind(&code)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?
    .ok_or(StatusCode::NOT_FOUND)?;
    tx.commit().await.map_err(db)?;
    let result = row
        .get::<Option<String>, _>("result")
        .map(|raw| serde_json::from_str::<SingleChoiceResult>(&raw))
        .transpose()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let source_urls = result
        .as_ref()
        .map(|_| row.get("authoritative_references"))
        .unwrap_or_default();
    let mistake_csrf = result
        .as_ref()
        .filter(|result| result.feedback.outcome == SingleChoiceOutcome::Incorrect)
        .map(|_| error_notebook::capture_csrf(token, "practice", &id, 1));
    let page = PracticeAttempt {
        edition: row.get("edition_id"),
        prompt: parse_prompt(&row)?,
        csrf: notebook::form_key(token, &format!("practice-submit/{id}")),
        id,
        result,
        source_urls,
        mistake_csrf,
    };
    Ok(notebook::private(render(
        lang,
        Page::PracticeAttempt(Box::new(page)),
    )))
}

#[derive(Deserialize)]
pub(super) struct Submission {
    csrf: String,
    choice_id: String,
}

pub(super) async fn submit(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<Submission>,
) -> Result<Response> {
    locale(&code)?;
    let token = require_session(&headers)?;
    Uuid::parse_str(&id).map_err(|_| StatusCode::NOT_FOUND)?;
    verify_form(token, &format!("practice-submit/{id}"), &form.csrf)?;
    let mut tx = notebook::scoped(&pool, token).await?;
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM assessment.my_prompt WHERE attempt_id=$1::uuid AND locale=$2)",
    )
    .bind(&id)
    .bind(&code)
    .fetch_one(&mut *tx)
    .await
    .map_err(db)?;
    if !exists {
        return Err(StatusCode::NOT_FOUND);
    }
    record_choice(&mut tx, &id, &form.choice_id).await?;
    tx.commit().await.map_err(db)?;
    Ok(attempt_redirect(&code, &id))
}

/// Grade a single-choice answer and record it once for an attempt. A replay
/// with the same choice is accepted; a different choice conflicts. Shared by
/// the practice page and questions inside lessons.
pub(super) async fn record_choice(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: &str,
    choice_id: &str,
) -> Result<()> {
    let material = sqlx::query(
        "SELECT prompt_id,stem,options::text,policy,correct_option_id,correct_feedback,incorrect_feedback
           FROM assessment.lock_grading_inputs($1::uuid)",
    )
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?;
    if let Some(row) = material {
        if row.get::<&str, _>("policy") != SINGLE_CHOICE_EXACT_POLICY {
            return Err(StatusCode::INTERNAL_SERVER_ERROR);
        }
        let grading = SingleChoiceGrading::new(
            row.get::<String, _>("correct_option_id"),
            row.get::<String, _>("correct_feedback"),
            row.get::<String, _>("incorrect_feedback"),
        )
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let evaluator = SingleChoiceEvaluator::new(parse_prompt(&row)?, grading)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let result = evaluator.evaluate(choice_id).map_err(|error| match error {
            SingleChoiceError::UnknownSelectedOption => StatusCode::UNPROCESSABLE_ENTITY,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        })?;
        let answer = serde_json::json!({"choice_id": choice_id}).to_string();
        let evidence =
            serde_json::to_string(&result).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let stored = sqlx::query_scalar::<_, bool>(
            "SELECT assessment.record_response($1::uuid,$2::jsonb,$3::jsonb)",
        )
        .bind(id)
        .bind(answer)
        .bind(evidence)
        .fetch_one(&mut **tx)
        .await
        .map_err(db)?;
        if !stored {
            return Err(StatusCode::CONFLICT);
        }
    } else {
        // The attempt lock is held through this read, including when another request won the race.
        let previous = sqlx::query_scalar::<_, String>(
            "SELECT answer->>'choice_id' FROM assessment.my_result WHERE attempt_id=$1::uuid",
        )
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(db)?
        .ok_or(StatusCode::NOT_FOUND)?;
        if previous != choice_id {
            return Err(StatusCode::CONFLICT);
        }
    }
    Ok(())
}

pub(super) const LESSON_QUESTION_LIMIT: i32 = 20;

/// Approved questions for a lesson's objective and language, each with the
/// learner's latest result on that revision and a fresh form request.
pub(super) async fn lesson_questions(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    token: &str,
    edition: &str,
) -> Result<Vec<LessonQuestion>> {
    let edition = &Uuid::parse_str(edition)
        .map_err(|_| StatusCode::NOT_FOUND)?
        .to_string();
    let rows = sqlx::query(
        "SELECT p.item_id AS prompt_id,p.revision,p.stem,p.options::text,gen_random_uuid()::text AS request,
                (SELECT r.result::text FROM assessment.my_result r
                  WHERE r.item_id=p.item_id AND r.revision=p.revision AND r.locale=p.locale
                    AND r.program_id=p.program_id AND r.curriculum_version=p.curriculum_version
                  ORDER BY r.responded_at DESC LIMIT 1) AS result
           FROM assessment.approved_prompt p JOIN content.approved_edition e
                USING(program_id,curriculum_version,objective_id,locale)
          WHERE e.edition_id=$1::uuid
          ORDER BY p.item_id LIMIT $2",
    )
    .bind(edition)
    .bind(LESSON_QUESTION_LIMIT)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    rows.into_iter()
        .map(|row| {
            let item: String = row.get("prompt_id");
            let revision: i32 = row.get("revision");
            let request: String = row.get("request");
            let result = row
                .get::<Option<String>, _>("result")
                .and_then(|raw| serde_json::from_str::<SingleChoiceResult>(&raw).ok());
            Ok(LessonQuestion {
                csrf: notebook::form_key(token, &start_scope(edition, &item, revision, &request)),
                prompt: parse_prompt(&row)?,
                item,
                revision,
                request,
                result,
            })
        })
        .collect()
}

#[derive(Deserialize)]
pub(super) struct LessonAnswer {
    item: String,
    revision: i32,
    request: String,
    choice_id: String,
    csrf: String,
    /// The guided session step to return to instead of the lesson.
    #[serde(default)]
    session: Option<String>,
}

/// Answer a question inside a lesson: start the attempt and record the
/// choice in one transaction, then return to the lesson.
pub(super) async fn answer_in_lesson(
    State(pool): State<PgPool>,
    Path((code, edition)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<LessonAnswer>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = require_session(&headers)?;
    let edition = Uuid::parse_str(&edition)
        .map_err(|_| StatusCode::NOT_FOUND)?
        .to_string();
    verify_form(
        token,
        &start_scope(&edition, &form.item, form.revision, &form.request),
        &form.csrf,
    )?;
    Uuid::parse_str(&form.request).map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
    let mut tx = notebook::scoped(&pool, token).await?;
    notebook::context(&mut tx, &edition, lang).await?;
    let attempt = sqlx::query_scalar::<_, Option<String>>(
        "SELECT assessment.start_attempt($1::uuid,$2::uuid,$3,$4)::text",
    )
    .bind(&form.request)
    .bind(&edition)
    .bind(&form.item)
    .bind(form.revision)
    .fetch_one(&mut *tx)
    .await
    .map_err(
        |error| match error.as_database_error().and_then(|e| e.code()).as_deref() {
            Some("23505") => StatusCode::CONFLICT,
            Some("22023") => StatusCode::UNPROCESSABLE_ENTITY,
            _ => db(error),
        },
    )?
    .ok_or(StatusCode::NOT_FOUND)?;
    record_choice(&mut tx, &attempt, &form.choice_id).await?;
    tx.commit().await.map_err(db)?;
    if let Some(back) = session::return_to(&code, form.session.as_deref()) {
        return Ok(notebook::private(Redirect::to(back).into_response()));
    }
    Ok(notebook::private(
        // The lesson shows the answered question with its feedback.
        Redirect::to(&format!(
            "/{code}/lessons/{edition}?question={}#lesson-questions",
            utf8_percent_encode(&form.item, NON_ALPHANUMERIC)
        ))
        .into_response(),
    ))
}

fn attempt_redirect(code: &str, id: &str) -> Response {
    notebook::private(Redirect::to(&format!("/{code}/assessments/{id}")).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn practice_pages_default_and_advance_in_fifty_question_windows() {
        assert_eq!(practice_page(None), Ok((1, 0)));
        assert_eq!(practice_page(Some(2)), Ok((2, 50)));
    }

    #[test]
    fn practice_pages_reject_invalid_numbers() {
        assert_eq!(practice_page(Some(0)), Err(StatusCode::BAD_REQUEST));
        assert_eq!(practice_page(Some(10_001)), Err(StatusCode::BAD_REQUEST));
    }
}
