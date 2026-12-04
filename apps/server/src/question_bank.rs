//! The question bank (ADR 0021): notebooks of approved practice items, graded
//! one at a time with the single-choice evaluator and scored with the
//! program's wrong-answer penalty.

use super::{authoring, catalog_admin, editorial, locale, notebook, render, session_token};
use axum::{
    Form, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use learning_domain::assessment::{
    SINGLE_CHOICE_EXACT_POLICY, SingleChoiceError, SingleChoiceEvaluator, SingleChoiceGrading,
    SingleChoiceOption, SingleChoicePrompt,
};
use learning_domain::net_scoring::{Confidence, Outcome};
use learning_web::{
    Page,
    question_bank::{NotebookPage, QuestionBankPage},
};
use serde::Deserialize;
use sqlx::{PgPool, Row};
use uuid::Uuid;

type Result<T> = std::result::Result<T, StatusCode>;

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/questions", get(bank).post(create))
        .route("/{locale}/questions/{notebook}", get(open))
        .route(
            "/{locale}/questions/{notebook}/items/{ordinal}",
            post(answer),
        )
        .route(
            "/{locale}/questions/{notebook}/items/{ordinal}/mistake",
            post(save_mistake),
        )
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

fn create_csrf(token: &str) -> String {
    notebook::form_key(token, "questions")
}

fn answer_csrf(token: &str, notebook: &str, ordinal: u16) -> String {
    notebook::form_key(token, &format!("questions/{notebook}/items/{ordinal}"))
}

fn mistake_csrf(token: &str, notebook: &str, ordinal: u16) -> String {
    notebook::form_key(
        token,
        &format!("questions/{notebook}/items/{ordinal}/mistake"),
    )
}

fn status_error(status: &str) -> StatusCode {
    match status {
        "restricted" => StatusCode::FORBIDDEN,
        "not_found" => StatusCode::NOT_FOUND,
        "conflict" => StatusCode::CONFLICT,
        "invalid" | "empty" => StatusCode::UNPROCESSABLE_ENTITY,
        _ => StatusCode::UNAUTHORIZED,
    }
}

/// `program-uuid:version`, as the program selectors submit it.
fn program_choice(value: &str) -> Result<(String, String)> {
    let (program, version) = value
        .split_once(':')
        .ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    let version = version.trim();
    if version.is_empty() || version.len() > 64 {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    Ok((editorial::canonical_id(program)?, version.to_owned()))
}

#[derive(Deserialize)]
struct BankQuery {
    program: Option<String>,
}

#[derive(Deserialize)]
struct Bank {
    status: String,
    #[serde(flatten)]
    page: QuestionBankPage,
}

async fn bank(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    Query(query): Query<BankQuery>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let chosen = query
        .program
        .as_deref()
        .filter(|value| !value.is_empty())
        .map(program_choice)
        .transpose()?;
    let (program, version) = chosen.unzip();
    let raw: String =
        sqlx::query_scalar("SELECT assessment.question_bank($1,$2::uuid,$3,$4)::text")
            .bind(token)
            .bind(program)
            .bind(version)
            .bind(lang.code())
            .fetch_one(&pool)
            .await
            .map_err(catalog_admin::database_error)?;
    let Bank { status, mut page } =
        serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if status != "ok" {
        return Err(status_error(&status));
    }
    page.request = Uuid::new_v4().to_string();
    page.csrf = create_csrf(token);
    Ok(render(lang, Page::QuestionPractice(Box::new(page))))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NotebookForm {
    csrf: String,
    request: String,
    program: String,
    /// Empty, `domain:<id>` or `objective:<id>`.
    #[serde(default)]
    scope: String,
    size: u8,
    #[serde(default)]
    only_mistakes: Option<String>,
}

async fn create(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
    Form(form): Form<NotebookForm>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    authoring::validate_form_key(&form.csrf, &create_csrf(token))?;
    let request = editorial::canonical_id(&form.request)?;
    let (program, version) = program_choice(&form.program)?;
    let (domain, objective) = match form.scope.split_once(':') {
        None if form.scope.is_empty() => (None, None),
        Some(("domain", id)) if !id.is_empty() => (Some(id), None),
        Some(("objective", id)) if !id.is_empty() => (None, Some(id)),
        _ => return Err(StatusCode::UNPROCESSABLE_ENTITY),
    };
    if !matches!(form.size, 10 | 20 | 30) {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let raw: String = sqlx::query_scalar(
        "SELECT assessment.create_question_notebook($1,$2::uuid,$3::uuid,$4,$5,$6,$7,$8,$9)::text",
    )
    .bind(token)
    .bind(&request)
    .bind(&program)
    .bind(&version)
    .bind(lang.code())
    .bind(domain)
    .bind(objective)
    .bind(form.only_mistakes.is_some())
    .bind(i32::from(form.size))
    .fetch_one(&pool)
    .await
    .map_err(catalog_admin::database_error)?;
    let created: serde_json::Value =
        serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    match created["status"].as_str().unwrap_or_default() {
        "created" | "replayed" => {
            let notebook = created["notebook"]
                .as_str()
                .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
            Ok(Redirect::to(&format!("/{code}/questions/{notebook}")).into_response())
        }
        status => Err(status_error(status)),
    }
}

#[derive(Deserialize)]
struct Stored {
    status: String,
    #[serde(flatten)]
    page: Option<NotebookPage>,
}

#[derive(Deserialize)]
struct ItemQuery {
    item: Option<u16>,
}

async fn open(
    State(pool): State<PgPool>,
    Path((code, notebook)): Path<(String, String)>,
    Query(query): Query<ItemQuery>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let notebook = editorial::canonical_id(&notebook)?;
    let raw: String =
        sqlx::query_scalar("SELECT assessment.read_question_notebook($1,$2::uuid)::text")
            .bind(token)
            .bind(&notebook)
            .fetch_one(&pool)
            .await
            .map_err(catalog_admin::database_error)?;
    let stored: Stored = serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if stored.status != "ok" {
        return Err(status_error(&stored.status));
    }
    let mut page = stored.page.ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    page.current = match query.item {
        Some(ordinal) => page
            .items
            .iter()
            .position(|item| item.ordinal == ordinal)
            .ok_or(StatusCode::NOT_FOUND)?,
        None => page
            .items
            .iter()
            .position(|item| item.outcome.is_none())
            .unwrap_or(0),
    };
    let ordinal = page
        .items
        .get(page.current)
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?
        .ordinal;
    page.csrf = answer_csrf(token, &page.notebook, ordinal);
    page.mistake_csrf = mistake_csrf(token, &page.notebook, ordinal);
    Ok(render(lang, Page::QuestionNotebook(Box::new(page))))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AnswerForm {
    csrf: String,
    #[serde(default)]
    choice: Option<String>,
    #[serde(default)]
    blank: Option<String>,
    #[serde(default)]
    confidence: Option<String>,
}

async fn answer(
    State(pool): State<PgPool>,
    Path((code, notebook, ordinal)): Path<(String, String, u16)>,
    headers: HeaderMap,
    Form(form): Form<AnswerForm>,
) -> Result<Response> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let notebook = editorial::canonical_id(&notebook)?;
    authoring::validate_form_key(&form.csrf, &answer_csrf(token, &notebook, ordinal))?;
    let confidence = form
        .confidence
        .as_deref()
        .map(|value| Confidence::parse(value).ok_or(StatusCode::UNPROCESSABLE_ENTITY))
        .transpose()?;
    let choice = match (form.blank.is_some(), form.choice) {
        (true, _) => None,
        (false, Some(choice)) => Some(choice),
        (false, None) => return Err(StatusCode::UNPROCESSABLE_ENTITY),
    };
    if choice.is_some() && confidence.is_none() {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let mut tx = pool.begin().await.map_err(catalog_admin::database_error)?;
    let row = sqlx::query(
        "SELECT status,prompt_id,stem,options::text AS options,policy,correct_option_id,
                correct_feedback,incorrect_feedback
           FROM assessment.lock_notebook_item($1,$2::uuid,$3)",
    )
    .bind(token)
    .bind(&notebook)
    .bind(i32::from(ordinal))
    .fetch_one(&mut *tx)
    .await
    .map_err(catalog_admin::database_error)?;
    let status: String = row.get("status");
    let (outcome, feedback) = match (status.as_str(), &choice) {
        ("open", Some(choice)) => {
            if row.get::<&str, _>("policy") != SINGLE_CHOICE_EXACT_POLICY {
                return Err(StatusCode::INTERNAL_SERVER_ERROR);
            }
            let options: Vec<SingleChoiceOption> =
                serde_json::from_str(row.get::<&str, _>("options"))
                    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            let evaluator = SingleChoiceEvaluator::new(
                SingleChoicePrompt {
                    id: row.get("prompt_id"),
                    stem: row.get("stem"),
                    options,
                },
                SingleChoiceGrading::new(
                    row.get::<String, _>("correct_option_id"),
                    row.get::<String, _>("correct_feedback"),
                    row.get::<String, _>("incorrect_feedback"),
                )
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?,
            )
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            let result = evaluator.evaluate(choice).map_err(|error| match error {
                SingleChoiceError::UnknownSelectedOption => StatusCode::UNPROCESSABLE_ENTITY,
                _ => StatusCode::INTERNAL_SERVER_ERROR,
            })?;
            let outcome = if result.score == result.maximum {
                Outcome::Right
            } else {
                Outcome::Wrong
            };
            (outcome, Some(result.feedback.message))
        }
        ("open", None) => (Outcome::Blank, None),
        // Already answered: the record call accepts an identical replay and
        // reports a different answer as a conflict. Its outcome is unknown
        // here, so try both graded outcomes for a choice.
        ("answered", _) => {
            tx.rollback().await.map_err(catalog_admin::database_error)?;
            return replay(&pool, token, &notebook, ordinal, &choice, confidence, &code).await;
        }
        (status, _) => return Err(status_error(status)),
    };
    let stored: String =
        sqlx::query_scalar("SELECT assessment.record_notebook_answer($1,$2::uuid,$3,$4,$5,$6,$7)")
            .bind(token)
            .bind(&notebook)
            .bind(i32::from(ordinal))
            .bind(&choice)
            .bind(choice.as_ref().and(confidence.map(Confidence::as_str)))
            .bind(outcome_str(outcome))
            .bind(feedback)
            .fetch_one(&mut *tx)
            .await
            .map_err(catalog_admin::database_error)?;
    if stored != "recorded" {
        return Err(status_error(&stored));
    }
    tx.commit().await.map_err(catalog_admin::database_error)?;
    Ok(item_redirect(&code, &notebook, ordinal))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MistakeForm {
    csrf: String,
}

/// Save a wrong answer to the error notebook (ADR 0024) and open the entry.
async fn save_mistake(
    State(pool): State<PgPool>,
    Path((code, notebook, ordinal)): Path<(String, String, u16)>,
    headers: HeaderMap,
    Form(form): Form<MistakeForm>,
) -> Result<Response> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let notebook = editorial::canonical_id(&notebook)?;
    authoring::validate_form_key(&form.csrf, &mistake_csrf(token, &notebook, ordinal))?;
    let (status, entry): (String, Option<String>) = sqlx::query_as(
        "SELECT status,entry_id::text FROM workspace.capture_notebook_mistake($1,$2::uuid,$3)",
    )
    .bind(token)
    .bind(&notebook)
    .bind(i32::from(ordinal))
    .fetch_one(&pool)
    .await
    .map_err(catalog_admin::database_error)?;
    match (status.as_str(), entry) {
        ("created" | "replayed", Some(entry)) => {
            Ok(Redirect::to(&format!("/{code}/mistakes/{entry}")).into_response())
        }
        (status, _) => Err(status_error(status)),
    }
}

fn outcome_str(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Right => "right",
        Outcome::Wrong => "wrong",
        Outcome::Blank => "blank",
    }
}

/// A repeated submission of an answered item shows it again when it matches
/// the stored answer and conflicts otherwise.
async fn replay(
    pool: &PgPool,
    token: &str,
    notebook: &str,
    ordinal: u16,
    choice: &Option<String>,
    confidence: Option<Confidence>,
    code: &str,
) -> Result<Response> {
    let raw: String =
        sqlx::query_scalar("SELECT assessment.read_question_notebook($1,$2::uuid)::text")
            .bind(token)
            .bind(notebook)
            .fetch_one(pool)
            .await
            .map_err(catalog_admin::database_error)?;
    let stored: Stored = serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let item = stored
        .page
        .and_then(|page| page.items.into_iter().find(|item| item.ordinal == ordinal))
        .ok_or(StatusCode::NOT_FOUND)?;
    let same = match choice {
        None => item.outcome == Some(Outcome::Blank),
        Some(choice) => {
            item.selected.as_deref() == Some(choice.as_str()) && item.confidence == confidence
        }
    };
    if same {
        Ok(item_redirect(code, notebook, ordinal))
    } else {
        Err(StatusCode::CONFLICT)
    }
}

fn item_redirect(code: &str, notebook: &str, ordinal: u16) -> Response {
    Redirect::to(&format!("/{code}/questions/{notebook}?item={ordinal}")).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn program_choices_need_a_uuid_and_a_version() {
        let id = Uuid::new_v4().to_string();
        assert_eq!(
            program_choice(&format!("{id}:2026.1")),
            Ok((id.clone(), "2026.1".to_owned()))
        );
        assert!(program_choice(&id).is_err());
        assert!(program_choice(&format!("{id}:")).is_err());
        assert!(program_choice("not-a-uuid:1").is_err());
    }
}
