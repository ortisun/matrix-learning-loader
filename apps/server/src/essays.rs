//! Essay questions (ADR 0025): list, read, and submit an answer for grading
//! by the configured model. `learning_domain::essay` checks the answer's
//! length before it is queued; the essay-grading worker grades it.

use super::{authoring, catalog_admin, editorial, locale, notebook, render, session_token};
use axum::{
    Extension, Form, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use learning_domain::essay::{AnswerError, EssayGrade, EssayPrompt, check_answer};
use learning_web::{
    Locale, Page,
    essays_page::{EssayAnswer, EssayList, EssayPage, EssaySummary},
};
use serde::Deserialize;
use sqlx::PgPool;
use uuid::Uuid;

type Result<T> = std::result::Result<T, StatusCode>;

/// Registry ID of the approved essay grading model.
#[derive(Clone)]
pub(super) struct EssayGradingModel(String);

impl EssayGradingModel {
    pub(super) fn from_environment() -> std::result::Result<Option<Self>, &'static str> {
        match std::env::var("ESSAY_GRADING_MODEL") {
            Err(std::env::VarError::NotPresent) => Ok(None),
            Ok(id)
                if (1..=128).contains(&id.len())
                    && id.bytes().all(|byte| {
                        byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-_.".contains(&byte)
                    }) =>
            {
                Ok(Some(Self(id)))
            }
            _ => Err("invalid ESSAY_GRADING_MODEL"),
        }
    }
}

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/essays", get(list))
        .route("/{locale}/essays/{prompt}", get(open).post(submit))
        .layer(DefaultBodyLimit::max(64 * 1024))
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

fn csrf(token: &str, prompt: &str) -> String {
    notebook::form_key(token, &format!("essays/{prompt}"))
}

fn status_error(status: &str) -> StatusCode {
    match status {
        "restricted" => StatusCode::FORBIDDEN,
        "not_found" => StatusCode::NOT_FOUND,
        "conflict" => StatusCode::CONFLICT,
        "invalid" => StatusCode::UNPROCESSABLE_ENTITY,
        "busy" => StatusCode::TOO_MANY_REQUESTS,
        "unavailable" => StatusCode::SERVICE_UNAVAILABLE,
        _ => StatusCode::UNAUTHORIZED,
    }
}

#[derive(Deserialize)]
struct Listing {
    status: String,
    #[serde(default)]
    essays: Vec<EssaySummary>,
}

async fn list(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let raw: String = sqlx::query_scalar("SELECT assessment.essay_list($1,$2)::text")
        .bind(token)
        .bind(lang.code())
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?;
    let listing: Listing =
        serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if listing.status != "ok" {
        return Err(status_error(&listing.status));
    }
    Ok(render(
        lang,
        Page::EssayList(Box::new(EssayList {
            essays: listing.essays,
        })),
    ))
}

#[derive(Deserialize)]
struct ModelLabel {
    provider: String,
    provider_model: String,
}

#[derive(Deserialize)]
struct StoredAnswer {
    answer: String,
    text: String,
    state: String,
    grade: Option<EssayGrade>,
    failure: Option<String>,
    provider_model: String,
    created_at: String,
}

#[derive(Deserialize)]
struct Stored {
    status: String,
    prompt: Option<String>,
    document: Option<EssayPrompt>,
    model: Option<ModelLabel>,
    #[serde(default)]
    answers: Vec<StoredAnswer>,
}

async fn read(
    pool: &PgPool,
    token: &str,
    prompt: &str,
    model: Option<&EssayGradingModel>,
) -> Result<(String, EssayPrompt, Option<String>, Vec<EssayAnswer>)> {
    let raw: String = sqlx::query_scalar("SELECT assessment.read_essay($1,$2::uuid,$3)::text")
        .bind(token)
        .bind(prompt)
        .bind(model.map(|model| model.0.as_str()))
        .fetch_one(pool)
        .await
        .map_err(catalog_admin::database_error)?;
    let stored: Stored = serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if stored.status != "ok" {
        return Err(status_error(&stored.status));
    }
    let (Some(id), Some(document)) = (stored.prompt, stored.document) else {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    };
    let label = stored.model.map(|model| {
        let provider = match model.provider.as_str() {
            "openai" => "OpenAI",
            _ => "Ollama",
        };
        format!("{provider} · {}", model.provider_model)
    });
    let answers = stored
        .answers
        .into_iter()
        .map(|answer| EssayAnswer {
            answer: answer.answer,
            text: answer.text,
            state: answer.state,
            grade: answer.grade,
            failure: answer.failure,
            provider_model: answer.provider_model,
            created_at: answer.created_at,
        })
        .collect();
    Ok((id, document, label, answers))
}

fn page(
    token: &str,
    id: String,
    document: EssayPrompt,
    model: Option<String>,
    answers: Vec<EssayAnswer>,
) -> EssayPage {
    EssayPage {
        csrf: csrf(token, &id),
        prompt: id,
        title: document.title,
        statement: document.statement,
        max_lines: document.max_lines,
        criteria: document.criteria,
        references: document.references,
        model,
        answers,
        request: Uuid::new_v4().to_string(),
        draft: None,
        problem: None,
    }
}

async fn open(
    State(pool): State<PgPool>,
    model: Option<Extension<EssayGradingModel>>,
    Path((code, prompt)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let prompt = editorial::canonical_id(&prompt)?;
    let (id, document, label, answers) = read(
        &pool,
        token,
        &prompt,
        model.as_ref().map(|Extension(model)| model),
    )
    .await?;
    Ok(render(
        lang,
        Page::Essay(Box::new(page(token, id, document, label, answers))),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AnswerForm {
    csrf: String,
    request: String,
    answer: String,
    #[serde(default)]
    consent: Option<String>,
}

fn problem(lang: Locale, error: AnswerError) -> String {
    match (lang, error) {
        (Locale::English, AnswerError::Empty) => "Write an answer first.".to_owned(),
        (Locale::Portuguese, AnswerError::Empty) => "Escreva uma resposta primeiro.".to_owned(),
        (Locale::English, AnswerError::TooLong { lines, max }) => {
            format!("Your answer fills about {lines} lines; the limit is {max}.")
        }
        (Locale::Portuguese, AnswerError::TooLong { lines, max }) => {
            format!("Sua resposta ocupa cerca de {lines} linhas; o limite é {max}.")
        }
    }
}

async fn submit(
    State(pool): State<PgPool>,
    model: Option<Extension<EssayGradingModel>>,
    Path((code, prompt)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<AnswerForm>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let prompt = editorial::canonical_id(&prompt)?;
    authoring::validate_form_key(&form.csrf, &csrf(token, &prompt))?;
    let request = editorial::canonical_id(&form.request)?;
    let Some(Extension(model)) = model else {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    };
    if form.consent.as_deref() != Some("1") {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let (id, document, label, answers) = read(&pool, token, &prompt, Some(&model)).await?;
    if let Err(error) = check_answer(&document, &form.answer) {
        let mut shown = page(token, id, document, label, answers);
        shown.draft = Some(form.answer);
        shown.problem = Some(problem(lang, error));
        let mut response = render(lang, Page::Essay(Box::new(shown))).into_response();
        *response.status_mut() = StatusCode::UNPROCESSABLE_ENTITY;
        return Ok(response);
    }
    let status: String =
        sqlx::query_scalar("SELECT assessment.submit_essay($1,$2::uuid,$3::uuid,$4,$5)")
            .bind(token)
            .bind(&request)
            .bind(&prompt)
            .bind(&form.answer)
            .bind(&model.0)
            .fetch_one(&pool)
            .await
            .map_err(catalog_admin::database_error)?;
    match status.as_str() {
        "created" | "replayed" => {
            Ok(Redirect::to(&format!("/{code}/essays/{prompt}")).into_response())
        }
        status => Err(status_error(status)),
    }
}
