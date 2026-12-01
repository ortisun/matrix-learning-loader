use super::{locale, render, session_token};
use axum::{
    Form,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
};
use learning_web::{
    Locale, Page,
    catalog_admin::{Index, ProgramError, ProgramRow},
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use subtle::ConstantTimeEq;
use uuid::Uuid;

const PAGE_SIZE: usize = 30;

type Result<T> = std::result::Result<T, StatusCode>;

pub(super) async fn can_manage(pool: &PgPool, token: &str) -> Result<bool> {
    sqlx::query_scalar("SELECT catalog.can_manage_programs($1)")
        .bind(token)
        .fetch_one(pool)
        .await
        .map_err(database_error)
}

fn form_key(token: &str) -> String {
    let mut digest = Sha256::new();
    digest.update(b"matrix.catalog.create-program.v1:");
    digest.update(token.as_bytes());
    format!("{:x}", digest.finalize())
}

pub(super) fn database_error(error: sqlx::Error) -> StatusCode {
    if error
        .as_database_error()
        .and_then(|error| error.code())
        .as_deref()
        == Some("42501")
    {
        StatusCode::FORBIDDEN
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    }
}

pub(super) fn curriculum_scope(scope: Option<&str>) -> Result<Option<(Uuid, &str)>> {
    let Some(scope) = scope.filter(|scope| !scope.is_empty()) else {
        return Ok(None);
    };
    let bad_scope = StatusCode::UNPROCESSABLE_ENTITY;
    let (program, version) = scope.split_once(':').ok_or(bad_scope)?;
    let program = Uuid::parse_str(program).map_err(|_| bad_scope)?;
    if version.trim().is_empty() || version.len() > 4096 || version.contains('\0') {
        return Err(bad_scope);
    }
    Ok(Some((program, version)))
}

pub(super) async fn require_session(pool: &PgPool, token: &str) -> Result<()> {
    let valid_session: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT FROM identity.resolve_session($1))")
            .bind(token)
            .fetch_one(pool)
            .await
            .map_err(database_error)?;
    if !valid_session {
        return Err(StatusCode::UNAUTHORIZED);
    }
    Ok(())
}

#[derive(Deserialize)]
pub(super) struct Filters {
    after: Option<String>,
    #[serde(default)]
    saved: bool,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Draft {
    program_id: String,
    name: String,
    csrf: String,
}

async fn index(
    pool: &PgPool,
    token: &str,
    after: Option<&str>,
    saved: bool,
    draft: Draft,
    error: Option<ProgramError>,
) -> Result<Index> {
    let mut programs: Vec<(String, String, bool, String)> = sqlx::query_as(
        "SELECT program_id,name,listed,public_id::text
         FROM catalog.admin_programs($1,$2,$3) ORDER BY program_id COLLATE \"C\"",
    )
    .bind(token)
    .bind(after)
    .bind(PAGE_SIZE as i32 + 1)
    .fetch_all(pool)
    .await
    .map_err(database_error)?;
    let next_after = (programs.len() > PAGE_SIZE).then(|| {
        programs.truncate(PAGE_SIZE);
        url::form_urlencoded::byte_serialize(programs[PAGE_SIZE - 1].0.as_bytes()).collect()
    });
    Ok(Index {
        programs: programs
            .into_iter()
            .map(|(program_id, name, listed, public_id)| ProgramRow {
                program_id,
                name,
                listed,
                public_id,
            })
            .collect(),
        next_after,
        csrf: form_key(token),
        program_id: draft.program_id,
        name: draft.name,
        error,
        saved,
    })
}

pub(super) async fn open(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    Query(filters): Query<Filters>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    require_session(&pool, token).await?;
    if filters
        .after
        .as_deref()
        .is_some_and(|cursor| cursor.len() > 8192 || cursor.contains('\0'))
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let view = index(
        &pool,
        token,
        filters.after.as_deref(),
        filters.saved,
        Draft::default(),
        None,
    )
    .await?;
    Ok(render(lang, Page::CatalogAdmin(view)))
}

pub(super) async fn create(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
    Form(draft): Form<Draft>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let expected = form_key(token);
    if !bool::from(expected.as_bytes().ct_eq(draft.csrf.as_bytes())) {
        return Err(StatusCode::FORBIDDEN);
    }
    if draft.program_id.contains('\0') || draft.name.contains('\0') {
        return invalid_form(
            &pool,
            lang,
            token,
            draft,
            StatusCode::UNPROCESSABLE_ENTITY,
            ProgramError::Invalid,
        )
        .await;
    }
    let status: String = sqlx::query_scalar("SELECT catalog.admin_create_program($1,$2,$3)")
        .bind(token)
        .bind(&draft.program_id)
        .bind(&draft.name)
        .fetch_one(&pool)
        .await
        .map_err(database_error)?;
    let (status, error) = match status.as_str() {
        "created" | "replayed" => {
            return Ok(
                Redirect::to(&format!("/{}/admin/programs?saved=true", lang.code()))
                    .into_response(),
            );
        }
        "conflict" => (StatusCode::CONFLICT, ProgramError::Conflict),
        "invalid" => (StatusCode::UNPROCESSABLE_ENTITY, ProgramError::Invalid),
        "unauthenticated" => return Err(StatusCode::UNAUTHORIZED),
        "forbidden" => return Err(StatusCode::FORBIDDEN),
        _ => return Err(StatusCode::INTERNAL_SERVER_ERROR),
    };
    invalid_form(&pool, lang, token, draft, status, error).await
}

async fn invalid_form(
    pool: &PgPool,
    lang: Locale,
    token: &str,
    mut draft: Draft,
    status: StatusCode,
    error: ProgramError,
) -> Result<Response> {
    draft.program_id.retain(|character| character != '\0');
    draft.name.retain(|character| character != '\0');
    let view = index(pool, token, None, false, draft, Some(error)).await?;
    Ok((status, render(lang, Page::CatalogAdmin(view))).into_response())
}
