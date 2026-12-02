//! Learner highlights: JSON API for the lesson page, the library and review
//! pages, and the Markdown export. PostgreSQL owns ownership checks and the
//! closed-book restriction through `workspace.mistake_authority`.

use super::{editorial, locale, notebook, render, session_token};
use axum::{
    Form, Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use learning_web::{
    Locale, Page,
    highlights_page::{COLORS, Highlight, HighlightLibrary, HighlightReview},
};
use serde::Deserialize;
use serde_json::Value;
use sqlx::PgPool;
use subtle::ConstantTimeEq;

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route(
            "/api/lessons/{edition}/highlights",
            get(lesson_list).post(create),
        )
        .route("/api/highlights/{id}", post(change))
        .route("/{locale}/highlights", get(library))
        .route("/{locale}/highlights/export.md", get(export))
        .route("/{locale}/highlights/review", get(review))
        .route("/{locale}/highlights/review/{id}", post(reviewed))
        .route("/{locale}/highlights/{id}", post(change_form))
        .layer(DefaultBodyLimit::max(16 * 1024))
}

/// Session-bound key that every highlight write must echo.
pub(super) fn key(token: &str) -> String {
    notebook::form_key(token, "highlights")
}

fn checked(token: &str, csrf: &str) -> Result<(), StatusCode> {
    if bool::from(key(token).as_bytes().ct_eq(csrf.as_bytes())) {
        Ok(())
    } else {
        Err(StatusCode::FORBIDDEN)
    }
}

fn unavailable<E>(_: E) -> StatusCode {
    StatusCode::SERVICE_UNAVAILABLE
}

fn status_code(status: &str) -> StatusCode {
    match status {
        "ok" | "created" | "updated" | "removed" | "reviewed" => StatusCode::OK,
        "restricted" => StatusCode::LOCKED,
        "not_found" => StatusCode::NOT_FOUND,
        "invalid" => StatusCode::UNPROCESSABLE_ENTITY,
        _ => StatusCode::UNAUTHORIZED,
    }
}

async fn call(
    pool: &PgPool,
    sql: &'static str,
    bind: impl FnOnce(SqlQuery<'static>) -> SqlQuery<'static>,
) -> Result<Value, StatusCode> {
    let raw: String = bind(sqlx::query_scalar::<_, String>(sql))
        .fetch_one(pool)
        .await
        .map_err(unavailable)?;
    serde_json::from_str(&raw).map_err(unavailable)
}

type SqlQuery<'q> =
    sqlx::query::QueryScalar<'q, sqlx::Postgres, String, sqlx::postgres::PgArguments>;

fn status_of(value: &Value) -> &str {
    value.get("status").and_then(Value::as_str).unwrap_or("")
}

fn json(value: Value) -> Response {
    let status = status_code(status_of(&value));
    notebook::private((status, Json(value)).into_response())
}

async fn lesson_list(
    State(pool): State<PgPool>,
    Path(edition): Path<String>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let edition = editorial::canonical_id(&edition).map_err(|_| StatusCode::NOT_FOUND)?;
    let value = call(
        &pool,
        "SELECT workspace.lesson_highlights($1,$2::uuid)::text",
        |q| q.bind(token.to_owned()).bind(edition),
    )
    .await?;
    Ok(json(value))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewHighlight {
    csrf: String,
    quote: String,
    #[serde(default)]
    prefix: String,
    #[serde(default)]
    suffix: String,
    color: String,
    #[serde(default)]
    note: Option<String>,
}

async fn create(
    State(pool): State<PgPool>,
    Path(edition): Path<String>,
    headers: HeaderMap,
    Json(new): Json<NewHighlight>,
) -> Result<Response, StatusCode> {
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    checked(token, &new.csrf)?;
    let edition = editorial::canonical_id(&edition).map_err(|_| StatusCode::NOT_FOUND)?;
    let value = call(
        &pool,
        "SELECT workspace.save_highlight($1,$2::uuid,$3,$4,$5,$6,$7)::text",
        |q| {
            q.bind(token.to_owned())
                .bind(edition)
                .bind(new.quote)
                .bind(new.prefix)
                .bind(new.suffix)
                .bind(new.color)
                .bind(new.note)
        },
    )
    .await?;
    Ok(json(value))
}

#[derive(Deserialize)]
struct Change {
    csrf: String,
    action: String,
    #[serde(default)]
    color: Option<String>,
    #[serde(default)]
    note: Option<String>,
}

async fn apply(pool: &PgPool, token: &str, id: &str, change: Change) -> Result<Value, StatusCode> {
    checked(token, &change.csrf)?;
    let id = editorial::canonical_id(id).map_err(|_| StatusCode::NOT_FOUND)?;
    if !matches!(change.action.as_str(), "update" | "remove" | "review") {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    call(
        pool,
        "SELECT workspace.change_highlight($1,$2::uuid,$3,$4,$5)::text",
        |q| {
            q.bind(token.to_owned())
                .bind(id)
                .bind(change.action)
                .bind(change.color.filter(|color| !color.is_empty()))
                .bind(change.note)
        },
    )
    .await
}

async fn change(
    State(pool): State<PgPool>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(change): Json<Change>,
) -> Result<Response, StatusCode> {
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    Ok(json(apply(&pool, token, &id, change).await?))
}

async fn change_form(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
    Form(change): Form<Change>,
) -> Result<Response, StatusCode> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let value = apply(&pool, token, &id, change).await?;
    match status_code(status_of(&value)) {
        StatusCode::OK => Ok(notebook::private(
            Redirect::to(&format!("/{code}/highlights")).into_response(),
        )),
        status => Err(status),
    }
}

struct Listing {
    total: i64,
    due: i64,
    highlights: Vec<Highlight>,
}

async fn listing(
    pool: &PgPool,
    token: &str,
    color: Option<&str>,
    search: &str,
    due_only: bool,
    limit: i32,
) -> Result<Listing, StatusCode> {
    let value = call(
        pool,
        "SELECT workspace.highlight_library($1,$2,$3,$4,$5)::text",
        |q| {
            q.bind(token.to_owned())
                .bind(color.map(str::to_owned))
                .bind(search.to_owned())
                .bind(due_only)
                .bind(limit)
        },
    )
    .await?;
    match status_code(status_of(&value)) {
        StatusCode::OK => {}
        status => return Err(status),
    }
    Ok(Listing {
        total: value.get("total").and_then(Value::as_i64).unwrap_or(0),
        due: value.get("due").and_then(Value::as_i64).unwrap_or(0),
        highlights: serde_json::from_value(value.get("highlights").cloned().unwrap_or_default())
            .map_err(unavailable)?,
    })
}

#[derive(Deserialize)]
struct Filter {
    #[serde(default)]
    color: Option<String>,
    #[serde(default)]
    q: Option<String>,
}

async fn library(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
    Query(filter): Query<Filter>,
) -> Result<Response, StatusCode> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let color = filter
        .color
        .filter(|color| COLORS.contains(&color.as_str()));
    let search: String = filter
        .q
        .unwrap_or_default()
        .trim()
        .chars()
        .take(200)
        .collect();
    let found = listing(&pool, token, color.as_deref(), &search, false, 500).await?;
    Ok(notebook::private(render(
        lang,
        Page::Highlights(HighlightLibrary {
            highlights: found.highlights,
            total: found.total,
            due: found.due,
            color,
            search,
            csrf: key(token),
        }),
    )))
}

async fn review(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let found = listing(&pool, token, None, "", true, 1).await?;
    Ok(notebook::private(render(
        lang,
        Page::HighlightReview(HighlightReview {
            highlight: found.highlights.into_iter().next(),
            due: found.due,
            csrf: key(token),
        }),
    )))
}

#[derive(Deserialize)]
struct Reviewed {
    csrf: String,
}

async fn reviewed(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<Reviewed>,
) -> Result<Response, StatusCode> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let change = Change {
        csrf: form.csrf,
        action: "review".to_owned(),
        color: None,
        note: None,
    };
    let value = apply(&pool, token, &id, change).await?;
    match status_code(status_of(&value)) {
        StatusCode::OK => Ok(notebook::private(
            Redirect::to(&format!("/{code}/highlights/review")).into_response(),
        )),
        status => Err(status),
    }
}

async fn export(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    let lang: Locale = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let found = listing(&pool, token, None, "", false, 1000).await?;
    let body = learning_web::highlights_page::export_markdown(lang, found.highlights);
    Ok(notebook::private(
        (
            [
                (header::CONTENT_TYPE, "text/markdown; charset=utf-8"),
                (
                    header::CONTENT_DISPOSITION,
                    "attachment; filename=\"highlights.md\"",
                ),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            ],
            body,
        )
            .into_response(),
    ))
}

/// Prefill for a flashcard made from a highlight: the note becomes the
/// question and the passage the answer.
pub(super) async fn card_prefill(pool: &PgPool, token: &str, id: &str) -> Option<(String, String)> {
    let id = editorial::canonical_id(id).ok()?;
    let raw: Option<String> =
        sqlx::query_scalar("SELECT workspace.read_highlight($1,$2::uuid)::text")
            .bind(token)
            .bind(id)
            .fetch_one(pool)
            .await
            .ok()?;
    let highlight: Highlight = serde_json::from_str(&raw?).ok()?;
    Some((highlight.note.unwrap_or_default(), highlight.quote))
}
