use super::{locale, render, session_token};
use axum::{
    Form,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
};
use learning_web::{Locale, Page};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Postgres, Transaction};
use subtle::ConstantTimeEq;

type Result<T> = std::result::Result<T, StatusCode>;

pub async fn scoped(pool: &PgPool, token: &str) -> Result<Transaction<'static, Postgres>> {
    let mut tx = pool.begin().await.map_err(unavailable)?;
    sqlx::query("SELECT set_config('learning.tenant', tenant_id::text, true), set_config('learning.user', user_id::text, true) FROM identity.resolve_session($1)")
        .bind(token).fetch_optional(&mut *tx).await.map_err(unavailable)?.ok_or(StatusCode::UNAUTHORIZED)?;
    Ok(tx)
}

fn unavailable(_: sqlx::Error) -> StatusCode {
    StatusCode::SERVICE_UNAVAILABLE
}

// The session secret is random and fixed length. The derived value is scoped to this form.
pub(super) fn form_key(token: &str, edition: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(b"matrix.note.form.v1:");
    hash.update(token.as_bytes());
    hash.update(edition.as_bytes());
    format!("{:x}", hash.finalize())
}

pub(super) async fn context(
    tx: &mut Transaction<'_, Postgres>,
    edition: &str,
    lang: Locale,
) -> Result<String> {
    sqlx::query_scalar(
        "SELECT title FROM content.approved_edition WHERE edition_id::text=$1 AND locale=$2",
    )
    .bind(edition)
    .bind(lang.code())
    .fetch_optional(&mut **tx)
    .await
    .map_err(unavailable)?
    .ok_or(StatusCode::NOT_FOUND)
}

async fn current(
    tx: &mut Transaction<'_, Postgres>,
    edition: &str,
) -> Result<(Option<String>, i32, String)> {
    Ok(sqlx::query_as(
        "SELECT note_id::text,revision,body FROM workspace.note WHERE edition_id=$1::uuid",
    )
    .bind(edition)
    .fetch_optional(&mut **tx)
    .await
    .map_err(unavailable)?
    .unwrap_or_default())
}

pub async fn open(
    State(pool): State<PgPool>,
    Path((code, edition)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let mut tx = scoped(&pool, token).await?;
    let title = context(&mut tx, &edition, lang).await?;
    let (note_id, revision, body) = current(&mut tx, &edition).await?;
    let history = sqlx::query_as("SELECT r.revision,r.body FROM workspace.note_revision r JOIN workspace.note n USING(note_id) WHERE n.edition_id=$1::uuid ORDER BY r.revision DESC LIMIT 20")
        .bind(&edition).fetch_all(&mut *tx).await.map_err(unavailable)?;
    tx.commit().await.map_err(unavailable)?;
    let csrf = form_key(token, &edition);
    Ok(private(render(
        lang,
        Page::Note {
            edition,
            note_id,
            title,
            revision,
            body,
            draft_key: format!("matrix.note.{:x}", Sha256::digest(csrf.as_bytes())),
            csrf,
            conflict: None,
            history,
        },
    )))
}

#[derive(Deserialize)]
pub struct Edit {
    revision: i32,
    body: String,
    csrf: String,
}

pub async fn save(
    State(pool): State<PgPool>,
    Path((code, edition)): Path<(String, String)>,
    headers: HeaderMap,
    Form(edit): Form<Edit>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let csrf = form_key(token, &edition);
    if !bool::from(csrf.as_bytes().ct_eq(edit.csrf.as_bytes())) {
        return Err(StatusCode::FORBIDDEN);
    }
    if edit.revision < 0 || edit.body.trim().is_empty() || edit.body.chars().count() > 65536 {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let mut tx = scoped(&pool, token).await?;
    let title = context(&mut tx, &edition, lang).await?;
    let changed = if edit.revision==0 {
        sqlx::query("INSERT INTO workspace.note(tenant_id,author_id,edition_id,body) VALUES(current_setting('learning.tenant')::uuid,current_setting('learning.user')::uuid,$1::uuid,$2) ON CONFLICT (tenant_id,author_id,edition_id) DO NOTHING")
            .bind(&edition).bind(&edit.body).execute(&mut *tx).await
    } else {
        sqlx::query("UPDATE workspace.note SET body=$2 WHERE edition_id=$1::uuid AND revision=$3 AND body<>$2")
            .bind(&edition).bind(&edit.body).bind(edit.revision).execute(&mut *tx).await
    }.map_err(unavailable)?.rows_affected();
    if changed == 0 {
        let (note_id, revision, saved) = current(&mut tx, &edition).await?;
        if saved != edit.body {
            return Ok(private(
                (
                    StatusCode::CONFLICT,
                    render(
                        lang,
                        Page::Note {
                            edition,
                            note_id,
                            title,
                            revision,
                            body: edit.body,
                            draft_key: format!("matrix.note.{:x}", Sha256::digest(csrf.as_bytes())),
                            csrf,
                            conflict: Some(saved),
                            history: vec![],
                        },
                    ),
                )
                    .into_response(),
            ));
        }
    }
    tx.commit().await.map_err(unavailable)?;
    Ok(private(
        Redirect::to(&format!("/{code}/lessons/{edition}/note")).into_response(),
    ))
}

pub(super) fn private(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, "private, no-store".parse().unwrap());
    response
}
