//! Question figures: images of exam questions transcribed from public papers.
//! PostgreSQL decides visibility: figures of approved questions in listed
//! programs for any session, drafts for catalog managers and reviewers.
//! Responses forbid script execution and content sniffing.

use super::session_token;
use axum::{
    Router,
    extract::{Path, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use learning_domain::authoring::valid_question_figure_name;
use sqlx::PgPool;

pub(super) fn router() -> Router<PgPool> {
    Router::new().route("/question-assets/{name}", get(figure))
}

async fn figure(
    State(pool): State<PgPool>,
    Path(name): Path<String>,
    headers: HeaderMap,
) -> Response {
    let Some(token) = session_token(&headers) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if !valid_question_figure_name(&name) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let row: Result<Option<(String, Vec<u8>, String)>, _> =
        sqlx::query_as("SELECT media_type,bytes,sha256 FROM assessment.read_item_figure($1,$2)")
            .bind(token)
            .bind(&name)
            .fetch_optional(&pool)
            .await;
    let Ok(Some((media, bytes, digest))) = row else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if headers
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|tag| tag.trim_matches('"') == digest)
    {
        return StatusCode::NOT_MODIFIED.into_response();
    }
    let mut response = bytes.into_response();
    let response_headers = response.headers_mut();
    for (name, value) in [
        (header::CONTENT_TYPE, media.as_str()),
        (header::CACHE_CONTROL, "private, max-age=3600"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; style-src 'unsafe-inline'; sandbox",
        ),
    ] {
        if let Ok(value) = HeaderValue::from_str(value) {
            response_headers.insert(name, value);
        }
    }
    if let Ok(value) = HeaderValue::from_str(&format!("\"{digest}\"")) {
        response_headers.insert(header::ETAG, value);
    }
    response
}
