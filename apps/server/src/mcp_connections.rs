use super::{authoring, catalog_admin, editorial, locale, notebook, render, session_token};
use axum::{
    Form, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use learning_web::{
    Locale, Page,
    mcp_connections::{ConnectionsPage, Grant, Issued, Notice, Program},
};
use serde::Deserialize;
use sqlx::{PgPool, Row};

type Result<T> = std::result::Result<T, StatusCode>;

pub(super) const REVOKE: &str = "/{locale}/connections/mcp/{grant}/revoke";

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/connections/mcp", get(index).post(create))
        .route(REVOKE, post(revoke))
        .layer(DefaultBodyLimit::max(1024))
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

fn path(lang: Locale) -> String {
    format!("/{}/connections/mcp", lang.code())
}

fn create_key(token: &str) -> String {
    authoring::form_key(token, "mcp-grant", "create", "")
}

fn revoke_key(token: &str, grant: &str) -> String {
    authoring::form_key(token, "mcp-grant", "revoke", grant)
}

async fn page(
    pool: &PgPool,
    token: &str,
    issued: Option<Issued>,
    notice: Option<Notice>,
) -> Result<ConnectionsPage> {
    let programs = sqlx::query(
        "SELECT public_id::text AS id,name FROM catalog.public_program ORDER BY name,program_id",
    )
    .fetch_all(pool)
    .await
    .map_err(catalog_admin::database_error)?
    .into_iter()
    .map(|row| Program {
        id: row.get("id"),
        name: row.get("name"),
    })
    .collect();
    let grants = sqlx::query(
        "SELECT grant_id::text AS id,program_name,locale,active,revoked_at IS NOT NULL AS revoked,
                to_char(expires_at AT TIME ZONE 'UTC','YYYY-MM-DD HH24:MI \"UTC\"') AS expires_at
         FROM agent_tools.list_mcp_lesson_grants($1)",
    )
    .bind(token)
    .fetch_all(pool)
    .await
    .map_err(catalog_admin::database_error)?
    .into_iter()
    .map(|row| {
        let id: String = row.get("id");
        Grant {
            revoke_csrf: revoke_key(token, &id),
            id,
            program: row.get("program_name"),
            language: row.get("locale"),
            expires_at: row.get("expires_at"),
            active: row.get("active"),
            revoked: row.get("revoked"),
        }
    })
    .collect();
    Ok(ConnectionsPage {
        programs,
        grants,
        create_csrf: create_key(token),
        issued,
        notice,
    })
}

#[derive(Deserialize)]
struct Shown {
    notice: Option<String>,
}

async fn index(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    Query(shown): Query<Shown>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let notice = match shown.notice.as_deref() {
        Some("revoked") => Some(Notice::Revoked),
        Some("not_found") => Some(Notice::NotFound),
        _ => None,
    };
    let page = page(&pool, token, None, notice).await?;
    Ok(render(lang, Page::McpConnections(Box::new(page))))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateForm {
    program: Option<String>,
    language: Option<String>,
    confirm: Option<String>,
    csrf: String,
}

#[derive(Deserialize)]
struct Consent {
    status: String,
    grant_id: Option<String>,
    token: Option<String>,
    expires_at: Option<String>,
}

async fn create(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
    Form(form): Form<CreateForm>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    authoring::validate_form_key(&form.csrf, &create_key(token))?;
    let program = form
        .program
        .as_deref()
        .map(editorial::canonical_id)
        .transpose()
        .ok()
        .flatten();
    let language = form.language.as_deref().and_then(Locale::parse);
    let (Some(program), Some(language), Some("true")) =
        (program, language, form.confirm.as_deref())
    else {
        let page = page(&pool, token, None, Some(Notice::Invalid)).await?;
        return Ok((
            StatusCode::UNPROCESSABLE_ENTITY,
            render(lang, Page::McpConnections(Box::new(page))),
        )
            .into_response());
    };
    let raw: String =
        sqlx::query_scalar("SELECT agent_tools.consent_mcp_lessons($1,$2::uuid,$3)::text")
            .bind(token)
            .bind(&program)
            .bind(language.code())
            .fetch_one(&pool)
            .await
            .map_err(catalog_admin::database_error)?;
    let consent: Consent =
        serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    match consent.status.as_str() {
        "created" => {
            let expires_at: String = sqlx::query_scalar(
                "SELECT to_char($1::timestamptz AT TIME ZONE 'UTC','YYYY-MM-DD HH24:MI \"UTC\"')",
            )
            .bind(consent.expires_at.as_deref())
            .fetch_one(&pool)
            .await
            .map_err(catalog_admin::database_error)?;
            let issued = Issued {
                grant_id: consent.grant_id.ok_or(StatusCode::SERVICE_UNAVAILABLE)?,
                token: consent.token.ok_or(StatusCode::SERVICE_UNAVAILABLE)?,
                expires_at,
            };
            let page = page(&pool, token, Some(issued), None).await?;
            Ok((
                StatusCode::CREATED,
                render(lang, Page::McpConnections(Box::new(page))),
            )
                .into_response())
        }
        "invalid" | "not_found" => {
            let page = page(&pool, token, None, Some(Notice::Invalid)).await?;
            Ok((
                StatusCode::UNPROCESSABLE_ENTITY,
                render(lang, Page::McpConnections(Box::new(page))),
            )
                .into_response())
        }
        "restricted" => Err(StatusCode::LOCKED),
        "unauthenticated" => Err(StatusCode::UNAUTHORIZED),
        _ => Err(StatusCode::FORBIDDEN),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RevokeForm {
    csrf: String,
}

/// Outside the study gate: revoking releases nothing and must keep working
/// during a closed-book exam, as the command-line path does.
async fn revoke(
    State(pool): State<PgPool>,
    Path((code, grant)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<RevokeForm>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let grant = editorial::canonical_id(&grant)?;
    authoring::validate_form_key(&form.csrf, &revoke_key(token, &grant))?;
    let status: String = sqlx::query_scalar("SELECT agent_tools.revoke_mcp_lessons($1,$2::uuid)")
        .bind(token)
        .bind(&grant)
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?;
    match status.as_str() {
        "revoked" | "replayed" => {
            Ok(Redirect::to(&format!("{}?notice=revoked", path(lang))).into_response())
        }
        "not_found" => {
            Ok(Redirect::to(&format!("{}?notice=not_found", path(lang))).into_response())
        }
        "unauthenticated" => Err(StatusCode::UNAUTHORIZED),
        _ => Err(StatusCode::UNPROCESSABLE_ENTITY),
    }
}
