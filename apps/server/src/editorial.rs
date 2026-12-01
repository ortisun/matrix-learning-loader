use super::{authoring, catalog_admin, locale, render, session_token};
use axum::{
    Form, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use learning_web::{
    Locale, Page,
    editorial::{EditorialError, Listing, Review, ReviewItem, ReviewQueue},
};
use serde::Deserialize;
use sqlx::{PgPool, Row, postgres::PgRow};
use uuid::{Builder, Uuid};

type Result<T> = std::result::Result<T, StatusCode>;

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/review", get(queue))
        .route(
            "/{locale}/review/programs/{program}/lessons/{edition}",
            get(open_review).post(approve),
        )
        .route(
            "/{locale}/admin/programs/{program}/listing",
            get(open_listing).post(change_listing),
        )
        .layer(DefaultBodyLimit::max(32 * 1024))
        .layer(axum::middleware::map_response(|response: Response| async {
            super::notebook::private(response)
        }))
}

pub(super) async fn can_review(pool: &PgPool, token: &str) -> Result<bool> {
    sqlx::query_scalar("SELECT content.can_review($1)")
        .bind(token)
        .fetch_one(pool)
        .await
        .map_err(catalog_admin::database_error)
}

pub(super) fn canonical_id(id: &str) -> Result<String> {
    Uuid::parse_str(id)
        .map(|id| id.to_string())
        .map_err(|_| StatusCode::NOT_FOUND)
}

fn review_path(lang: Locale, program: &str, edition: &str) -> String {
    format!(
        "/{}/review/programs/{program}/lessons/{edition}",
        lang.code()
    )
}

fn listing_path(lang: Locale, program: &str) -> String {
    format!("/{}/admin/programs/{program}/listing", lang.code())
}

fn review_item(row: &PgRow, program_id: String) -> ReviewItem {
    ReviewItem {
        program_id,
        program_name: row.get("program_name"),
        edition_id: row.get("edition_id"),
        curriculum_version: row.get("curriculum_version"),
        lesson_id: row.get("lesson_id"),
        revision: row.get("revision"),
        language: row.get("locale"),
        title: row.get("title"),
    }
}

async fn queue(
    State(pool): State<PgPool>,
    Path(lang): Path<String>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&lang)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    catalog_admin::require_session(&pool, token).await?;
    let rows = sqlx::query(
        "SELECT program_public_id::text,program_name,edition_id::text,curriculum_version,
                lesson_id,revision,locale,title FROM content.reviewer_queue($1)",
    )
    .bind(token)
    .fetch_all(&pool)
    .await
    .map_err(catalog_admin::database_error)?;
    let items = rows
        .iter()
        .map(|row| review_item(row, row.get("program_public_id")))
        .collect();
    Ok(render(lang, Page::EditorialQueue(ReviewQueue { items })))
}

async fn review_page(pool: &PgPool, token: &str, program: String, edition: &str) -> Result<Review> {
    let row = sqlx::query(
        "SELECT program_name,edition_id::text,curriculum_version,objective_id,lesson_id,revision,
                locale,title,body,source_urls,material_digest,approval_rationale,own_draft
         FROM content.reviewer_edition($1,$2::uuid,$3::uuid)",
    )
    .bind(token)
    .bind(&program)
    .bind(edition)
    .fetch_optional(pool)
    .await
    .map_err(catalog_admin::database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    let csrf = authoring::form_key(token, "editorial-review", &program, edition);
    let provenance =
        super::generated_lessons::load_provenance(pool, token, &program, edition).await?;
    Ok(Review {
        item: review_item(&row, program),
        objective: row.get("objective_id"),
        body: row.get("body"),
        sources: row.get("source_urls"),
        provenance,
        digest: row.get("material_digest"),
        approval: row.get("approval_rationale"),
        own_draft: row.get("own_draft"),
        csrf,
        rationale: String::new(),
        error: None,
        saved: false,
    })
}

#[derive(Deserialize)]
pub(super) struct Notice {
    #[serde(default)]
    pub(super) saved: bool,
}

async fn open_review(
    State(pool): State<PgPool>,
    Path((lang, program, edition)): Path<(String, String, String)>,
    Query(notice): Query<Notice>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&lang)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    catalog_admin::require_session(&pool, token).await?;
    let mut review = review_page(
        &pool,
        token,
        canonical_id(&program)?,
        &canonical_id(&edition)?,
    )
    .await?;
    review.saved = notice.saved && review.approval.is_some();
    Ok(render(lang, Page::ReviewEdition(review)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ApprovalForm {
    digest: String,
    rationale: String,
    csrf: String,
}

pub(super) fn error_status(status: &str) -> Result<(StatusCode, EditorialError)> {
    match status {
        "invalid" => Ok((StatusCode::UNPROCESSABLE_ENTITY, EditorialError::Invalid)),
        "conflict" => Ok((StatusCode::CONFLICT, EditorialError::Conflict)),
        "stale" => Ok((StatusCode::CONFLICT, EditorialError::Stale)),
        "needs_approval" => Ok((StatusCode::CONFLICT, EditorialError::NeedsApproval)),
        "self_review" => Ok((StatusCode::FORBIDDEN, EditorialError::SelfReview)),
        "unauthenticated" => Err(StatusCode::UNAUTHORIZED),
        "forbidden" => Err(StatusCode::FORBIDDEN),
        "not_found" => Err(StatusCode::NOT_FOUND),
        _ => Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
}

pub(super) fn valid_rationale(rationale: &str) -> bool {
    !rationale.trim().is_empty() && rationale.chars().count() <= 2000 && !rationale.contains('\0')
}

async fn approve(
    State(pool): State<PgPool>,
    Path((lang, program, edition)): Path<(String, String, String)>,
    headers: HeaderMap,
    Form(input): Form<ApprovalForm>,
) -> Result<Response> {
    let lang = locale(&lang)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = canonical_id(&program)?;
    let edition = canonical_id(&edition)?;
    let key = authoring::form_key(token, "editorial-review", &program, &edition);
    authoring::validate_form_key(&input.csrf, &key)?;
    let status: String = if valid_rationale(&input.rationale)
        && input.digest.len() == 64
        && input.digest.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        sqlx::query_scalar("SELECT content.approve_browser_edition($1,$2::uuid,$3::uuid,$4,$5)")
            .bind(token)
            .bind(&program)
            .bind(&edition)
            .bind(&input.digest)
            .bind(input.rationale.trim())
            .fetch_one(&pool)
            .await
            .map_err(catalog_admin::database_error)?
    } else {
        "invalid".to_owned()
    };
    if matches!(status.as_str(), "created" | "replayed") {
        return Ok(Redirect::to(&format!(
            "{}?saved=true",
            review_path(lang, &program, &edition)
        ))
        .into_response());
    }
    let (status, error) = error_status(&status)?;
    let mut review = review_page(&pool, token, program, &edition).await?;
    review.rationale = input.rationale.replace('\0', "");
    review.error = Some(error);
    Ok((status, render(lang, Page::ReviewEdition(review))).into_response())
}

fn listing_key(token: &str, program: &str, request: &str, version: i64) -> String {
    authoring::form_key(
        token,
        "program-listing",
        program,
        &format!("{request}:{version}"),
    )
}

async fn listing_page(pool: &PgPool, token: &str, program_id: String) -> Result<Listing> {
    let (program_name, listed, version, approved_editions) =
        sqlx::query_as::<_, (String, bool, i64, i64)>(
            "SELECT * FROM catalog.browser_listing($1,$2::uuid)",
        )
        .bind(token)
        .bind(&program_id)
        .fetch_optional(pool)
        .await
        .map_err(catalog_admin::database_error)?
        .ok_or(StatusCode::NOT_FOUND)?;
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let request_id = Builder::from_random_bytes(random).into_uuid().to_string();
    let csrf = listing_key(token, &program_id, &request_id, version);
    Ok(Listing {
        program_id,
        program_name,
        listed,
        version,
        approved_editions,
        request_id,
        csrf,
        rationale: String::new(),
        error: None,
        saved: false,
    })
}

async fn open_listing(
    State(pool): State<PgPool>,
    Path((lang, program)): Path<(String, String)>,
    Query(notice): Query<Notice>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&lang)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    catalog_admin::require_session(&pool, token).await?;
    let mut listing = listing_page(&pool, token, canonical_id(&program)?).await?;
    listing.saved = notice.saved;
    Ok(render(lang, Page::CatalogListing(listing)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListingForm {
    version: i64,
    request_id: String,
    listed: bool,
    rationale: String,
    csrf: String,
}

async fn change_listing(
    State(pool): State<PgPool>,
    Path((lang, program)): Path<(String, String)>,
    headers: HeaderMap,
    Form(input): Form<ListingForm>,
) -> Result<Response> {
    let lang = locale(&lang)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = canonical_id(&program)?;
    let request_id = canonical_id(&input.request_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let key = listing_key(token, &program, &request_id, input.version);
    authoring::validate_form_key(&input.csrf, &key)?;
    let status: String = if valid_rationale(&input.rationale) {
        sqlx::query_scalar("SELECT catalog.set_browser_listing($1,$2::uuid,$3,$4::uuid,$5,$6)")
            .bind(token)
            .bind(&program)
            .bind(input.version)
            .bind(request_id)
            .bind(input.listed)
            .bind(input.rationale.trim())
            .fetch_one(&pool)
            .await
            .map_err(catalog_admin::database_error)?
    } else {
        "invalid".to_owned()
    };
    if matches!(status.as_str(), "changed" | "replayed" | "no_change") {
        return Ok(
            Redirect::to(&format!("{}?saved=true", listing_path(lang, &program))).into_response(),
        );
    }
    let (status, error) = error_status(&status)?;
    let mut listing = listing_page(&pool, token, program).await?;
    // A stale form might now represent the opposite action. Require a fresh rationale.
    if !matches!(error, EditorialError::Stale | EditorialError::Conflict) {
        listing.rationale = input.rationale.replace('\0', "");
    }
    listing.error = Some(error);
    Ok((status, render(lang, Page::CatalogListing(listing))).into_response())
}
