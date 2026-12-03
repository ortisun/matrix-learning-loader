//! Learner highlights: JSON API for the lesson page, the "Highlights and
//! notes" page with its resurfacing card, and the Markdown export. PostgreSQL
//! owns ownership checks and the closed-book restriction through
//! `workspace.mistake_authority`.

use super::{editorial, locale, notebook, render, session_token};
use axum::{
    Form, Json, Router,
    extract::{DefaultBodyLimit, Path, RawQuery, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use learning_web::{
    Locale, Page,
    highlights_page::{
        CATEGORIES, Highlight, HighlightFilter, HighlightLibrary, ORDERS, ProgramCount,
    },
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
        .route("/{locale}/highlights/{id}", post(change_form))
        .route(
            "/{locale}/lessons/{edition}/highlight-cards",
            post(cards_from_lesson),
        )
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

type SqlQuery<'q> =
    sqlx::query::QueryScalar<'q, sqlx::Postgres, String, sqlx::postgres::PgArguments>;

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

fn status_of(value: &Value) -> &str {
    value.get("status").and_then(Value::as_str).unwrap_or("")
}

fn json(value: Value) -> Response {
    let status = status_code(status_of(&value));
    notebook::private((status, Json(value)).into_response())
}

fn ok(value: Value) -> Result<Value, StatusCode> {
    match status_code(status_of(&value)) {
        StatusCode::OK => Ok(value),
        status => Err(status),
    }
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
    category: String,
    #[serde(default)]
    style: Option<String>,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    section: Option<String>,
    #[serde(default)]
    position: Option<i16>,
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
        "SELECT workspace.save_highlight($1,$2::uuid,$3,$4,$5,$6,$7,$8,$9,$10)::text",
        |q| {
            q.bind(token.to_owned())
                .bind(edition)
                .bind(new.quote)
                .bind(new.prefix)
                .bind(new.suffix)
                .bind(new.category)
                .bind(new.style)
                .bind(new.note)
                .bind(new.section)
                .bind(new.position)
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
    category: Option<String>,
    #[serde(default)]
    style: Option<String>,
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
        "SELECT workspace.change_highlight($1,$2::uuid,$3,$4,$5,$6)::text",
        |q| {
            q.bind(token.to_owned())
                .bind(id)
                .bind(change.action)
                .bind(change.category.filter(|value| !value.is_empty()))
                .bind(change.style.filter(|value| !value.is_empty()))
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
    ok(apply(&pool, token, &id, change).await?)?;
    Ok(notebook::private(
        Redirect::to(&format!("/{code}/highlights")).into_response(),
    ))
}

/// Highlights of the lesson that have no flashcard yet.
pub(super) async fn without_cards(pool: &PgPool, token: &str, edition: &str) -> Vec<Highlight> {
    let Ok(edition) = editorial::canonical_id(edition) else {
        return Vec::new();
    };
    let Ok(value) = call(
        pool,
        "SELECT workspace.lesson_highlights($1,$2::uuid)::text",
        |q| q.bind(token.to_owned()).bind(edition),
    )
    .await
    else {
        return Vec::new();
    };
    value
        .get("highlights")
        .cloned()
        .and_then(|list| serde_json::from_value::<Vec<Highlight>>(list).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|highlight| highlight.card.is_none())
        .collect()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BulkCards {
    csrf: String,
}

/// Make a flashcard from every highlight of the lesson that has none: the note
/// becomes the question, or the passage becomes a cloze card. Highlights
/// without a note or a term to hide are skipped.
async fn cards_from_lesson(
    State(pool): State<PgPool>,
    Path((code, edition)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<BulkCards>,
) -> Result<Response, StatusCode> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    checked(token, &form.csrf)?;
    let edition = editorial::canonical_id(&edition).map_err(|_| StatusCode::NOT_FOUND)?;
    let pending = without_cards(&pool, token, &edition).await;
    let mut tx = notebook::scoped(&pool, token).await?;
    for highlight in pending {
        let Some(card) = learning_domain::highlight_cards::highlight_card(
            &highlight.quote,
            highlight.note.as_deref(),
        ) else {
            continue;
        };
        let id: String = sqlx::query_scalar(
            "INSERT INTO memory.card(id,edition_id,question,answer,target)
             VALUES(gen_random_uuid(),$1::uuid,$2,$3,0.9) RETURNING id::text",
        )
        .bind(&edition)
        .bind(&card.question)
        .bind(&card.answer)
        .fetch_one(&mut *tx)
        .await
        .map_err(unavailable)?;
        let linked: String =
            sqlx::query_scalar("SELECT workspace.link_highlight_card($1,$2::uuid,$3::uuid)")
                .bind(token)
                .bind(&highlight.id)
                .bind(&id)
                .fetch_one(&mut *tx)
                .await
                .map_err(unavailable)?;
        if linked != "ok" {
            return Err(status_code(&linked));
        }
    }
    tx.commit().await.map_err(unavailable)?;
    Ok(notebook::private(
        Redirect::to(&format!("/{code}/lessons/{edition}#notes-highlights")).into_response(),
    ))
}

/// Filters from a query string such as `?category=trap&category=doubt&note=1`.
fn filter_from(query: Option<&str>) -> HighlightFilter {
    let mut filter = HighlightFilter {
        order: "recent".to_owned(),
        ..HighlightFilter::default()
    };
    for (name, value) in url::form_urlencoded::parse(query.unwrap_or("").as_bytes()) {
        match name.as_ref() {
            "category" if CATEGORIES.contains(&value.as_ref()) => {
                if !filter
                    .categories
                    .iter()
                    .any(|known| known == value.as_ref())
                {
                    filter.categories.push(value.into_owned());
                }
            }
            "program" if !value.is_empty() => {
                filter.program = editorial::canonical_id(&value).ok();
            }
            "q" => filter.search = value.trim().chars().take(200).collect(),
            "note" => filter.with_note = value == "1",
            "order" if ORDERS.contains(&value.as_ref()) => filter.order = value.into_owned(),
            _ => {}
        }
    }
    filter
}

async fn listing(
    pool: &PgPool,
    token: &str,
    filter: &HighlightFilter,
    due_only: bool,
    limit: i32,
) -> Result<Value, StatusCode> {
    let categories = filter.categories.clone();
    let program = filter.program.clone();
    let search = filter.search.clone();
    let with_note = filter.with_note;
    let order = filter.order.clone();
    ok(call(
        pool,
        "SELECT workspace.highlight_library($1,$2,$3::uuid,$4,$5,$6,$7,$8)::text",
        |q| {
            q.bind(token.to_owned())
                .bind(categories)
                .bind(program)
                .bind(search)
                .bind(with_note)
                .bind(due_only)
                .bind(order)
                .bind(limit)
        },
    )
    .await?)
}

fn highlights_of(value: &Value) -> Result<Vec<Highlight>, StatusCode> {
    serde_json::from_value(value.get("highlights").cloned().unwrap_or_default())
        .map_err(unavailable)
}

fn count(value: &Value, name: &str) -> i64 {
    value.get(name).and_then(Value::as_i64).unwrap_or(0)
}

async fn library(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Result<Response, StatusCode> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let filter = filter_from(query.as_deref());
    let found = listing(&pool, token, &filter, false, 500).await?;
    let everything = HighlightFilter {
        order: "recent".to_owned(),
        ..HighlightFilter::default()
    };
    let resurface = highlights_of(&listing(&pool, token, &everything, true, 1).await?)?
        .into_iter()
        .next();
    let counts = CATEGORIES
        .iter()
        .map(|category| {
            found
                .pointer(&format!("/categories/{category}"))
                .and_then(Value::as_i64)
                .unwrap_or(0)
        })
        .collect();
    let programs: Vec<ProgramCount> =
        serde_json::from_value(found.get("programs").cloned().unwrap_or_default())
            .map_err(unavailable)?;
    Ok(notebook::private(render(
        lang,
        Page::Highlights(HighlightLibrary {
            highlights: highlights_of(&found)?,
            total: count(&found, "total"),
            lessons: count(&found, "lessons"),
            due: count(&found, "due"),
            counts,
            programs,
            filter,
            resurface,
            csrf: key(token),
        }),
    )))
}

async fn export(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    let lang: Locale = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let filter = HighlightFilter {
        order: "lesson".to_owned(),
        ..HighlightFilter::default()
    };
    let found = listing(&pool, token, &filter, false, 1000).await?;
    let body = learning_web::highlights_page::export_markdown(lang, highlights_of(&found)?);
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

#[cfg(test)]
mod tests {
    use super::filter_from;

    #[test]
    fn query_filters_keep_known_values_only() {
        let filter = filter_from(Some(
            "category=trap&category=doubt&category=trap&category=evil&note=1&order=lesson&q=+etcd+",
        ));
        assert_eq!(filter.categories, ["trap", "doubt"]);
        assert!(filter.with_note);
        assert_eq!(filter.order, "lesson");
        assert_eq!(filter.search, "etcd");
        assert_eq!(filter.program, None);
        let fallback = filter_from(Some("order=sideways&program=not-a-uuid"));
        assert_eq!(fallback.order, "recent");
        assert_eq!(fallback.program, None);
    }
}
