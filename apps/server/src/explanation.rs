//! "Explain another way" (ADR 0033): queue an explanation of a published
//! lesson in one style and show it once the topic-explainer worker answers.
//! The server names the enabled model with `EXPLAINER_MODEL`; without it the
//! map hides the forms and requests are refused.

use super::{authoring, catalog_admin, editorial, locale, notebook, render, session_token};
use axum::{
    Form, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use learning_domain::explanation::{Explanation, Style};
use learning_web::{Page, explanation_page::ExplanationPage};
use serde::Deserialize;
use sqlx::{PgPool, Row};

type Result<T> = std::result::Result<T, StatusCode>;

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/explanations", post(request))
        .route("/{locale}/explanations/{explanation}", get(open))
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

/// The enabled explainer model, when this server is configured with one.
pub(super) fn model() -> Option<String> {
    std::env::var("EXPLAINER_MODEL")
        .ok()
        .map(|model| model.trim().to_owned())
        .filter(|model| !model.is_empty() && model.len() <= 128)
}

/// The key of the forms that ask for an explanation.
pub(super) fn csrf(token: &str) -> String {
    notebook::form_key(token, "explanations")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RequestForm {
    csrf: String,
    edition: String,
    style: String,
}

async fn request(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
    Form(form): Form<RequestForm>,
) -> Result<Response> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    authoring::validate_form_key(&form.csrf, &csrf(token))?;
    let edition = editorial::canonical_id(&form.edition)?;
    let style = Style::parse(&form.style).ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    let model = model().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let row = sqlx::query(
        "SELECT status,explanation_id::text AS id
           FROM workspace.request_explanation($1,$2::uuid,$3,$4)",
    )
    .bind(token)
    .bind(&edition)
    .bind(style.as_str())
    .bind(&model)
    .fetch_one(&pool)
    .await
    .map_err(catalog_admin::database_error)?;
    match row.get::<&str, _>("status") {
        "ok" => {
            let id: String = row.get("id");
            Ok(Redirect::to(&format!("/{code}/explanations/{id}")).into_response())
        }
        "not_found" => Err(StatusCode::NOT_FOUND),
        "invalid" => Err(StatusCode::UNPROCESSABLE_ENTITY),
        "unavailable" => Err(StatusCode::SERVICE_UNAVAILABLE),
        _ => Err(StatusCode::UNAUTHORIZED),
    }
}

async fn open(
    State(pool): State<PgPool>,
    Path((code, explanation)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let explanation = editorial::canonical_id(&explanation)?;
    let row = sqlx::query(
        "SELECT edition_id::text AS edition,lesson_title,style,state,result::text AS result
           FROM workspace.read_explanation($1,$2::uuid)",
    )
    .bind(token)
    .bind(&explanation)
    .fetch_optional(&pool)
    .await
    .map_err(catalog_admin::database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    let style = Style::parse(row.get("style")).ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
    let result = row
        .get::<Option<&str>, _>("result")
        .map(serde_json::from_str::<Explanation>)
        .transpose()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(render(
        lang,
        Page::Explanation(Box::new(ExplanationPage {
            id: explanation,
            edition: row.get("edition"),
            lesson_title: row.get("lesson_title"),
            style,
            state: row.get("state"),
            result,
            csrf: csrf(token),
        })),
    ))
}
