use super::{authoring, catalog_admin, editorial, library, library_generation, locale, notebook};
use axum::{
    Form, Json, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use learning_web::{
    Locale, Page,
    agent_memory::{
        Entry, MemoryError, MemoryPage, MemoryRow, Source, Unavailable, UnavailableRow,
    },
};
use serde::Deserialize;
use sqlx::PgPool;

type Result<T> = std::result::Result<T, StatusCode>;

const INDEX: &str = "/{locale}/library/memory";
const EXPORT: &str = "/{locale}/library/memory/export";
const FORGET: &str = "/{locale}/library/memory/{id}/forget";
const SAVE: &str = "/{locale}/library/evidence/{evidence}/generations/{receipt}/memory/{ordinal}";

pub(super) fn private_path(path: &str) -> bool {
    matches!(path, INDEX | EXPORT | FORGET | SAVE)
}

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route(INDEX, get(index))
        .route(EXPORT, get(export))
        .route(FORGET, post(forget))
        .route(SAVE, get(preview).post(save))
        .layer(DefaultBodyLimit::max(2048))
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

fn index_path(language: Locale) -> String {
    format!("/{}/library/memory", language.code())
}

fn delete_key(token: &str, language: Locale, id: &str) -> String {
    authoring::form_key(token, "agent-memory-forget", language.code(), id)
}

fn status_error(status: &str) -> StatusCode {
    super::retrieval_evidence::evidence_error(status)
}

fn check_source(source: &Source) -> bool {
    is_id(&source.source_id) && Locale::parse(&source.locale).is_some() && source.revision > 0
}

fn is_id(id: &str) -> bool {
    editorial::canonical_id(id).as_deref() == Ok(id)
}

fn check_entry(entry: &Entry) -> bool {
    is_id(&entry.id)
        && is_id(&entry.evidence_id)
        && is_id(&entry.receipt_id)
        && (1..=2).contains(&entry.ordinal)
        && check_source(&entry.source)
}

#[derive(Deserialize)]
struct List {
    status: String,
    items: Option<Vec<Entry>>,
    unavailable: Option<Vec<Unavailable>>,
}

async fn entries(pool: &PgPool, token: &str) -> Result<(Vec<Entry>, Vec<Unavailable>)> {
    let raw: String = sqlx::query_scalar("SELECT agent_memory.list_claims($1)::text")
        .bind(token)
        .fetch_one(pool)
        .await
        .map_err(catalog_admin::database_error)?;
    let list: List = serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if list.status != "found" {
        return Err(status_error(&list.status));
    }
    match (list.items, list.unavailable) {
        (Some(items), Some(unavailable))
            if items.len() + unavailable.len() <= 24
                && items.iter().all(check_entry)
                && unavailable.iter().all(|entry| is_id(&entry.id)) =>
        {
            Ok((items, unavailable))
        }
        _ => Err(StatusCode::SERVICE_UNAVAILABLE),
    }
}

async fn index(
    State(pool): State<PgPool>,
    Path(language): Path<String>,
    headers: HeaderMap,
) -> Result<Response> {
    let language = locale(&language)?;
    let token = super::session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let (entries, unavailable) = entries(&pool, token).await?;
    let entries = entries
        .into_iter()
        .map(|entry| MemoryRow {
            csrf: delete_key(token, language, &entry.id),
            entry,
        })
        .collect();
    let unavailable = unavailable
        .into_iter()
        .map(|entry| UnavailableRow {
            csrf: delete_key(token, language, &entry.id),
            entry,
        })
        .collect();
    Ok(super::render(
        language,
        Page::AgentMemory(Box::new(MemoryPage::Index {
            entries,
            unavailable,
        })),
    ))
}

async fn export(
    State(pool): State<PgPool>,
    Path(language): Path<String>,
    headers: HeaderMap,
) -> Result<Response> {
    locale(&language)?;
    let token = super::session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let (items, unavailable) = entries(&pool, token).await?;
    Ok((
        [(
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"agent-memory.json\"",
        )],
        Json(serde_json::json!({"version": 1, "items": items, "unavailable": unavailable})),
    )
        .into_response())
}

#[derive(Deserialize)]
struct Focus {
    status: String,
    item: Option<Entry>,
}

pub(super) async fn focus(pool: &PgPool, token: &str, id: &str, evidence: &str) -> Result<Source> {
    let raw: String =
        sqlx::query_scalar("SELECT agent_memory.focus_claim($1,$2::uuid,$3::uuid)::text")
            .bind(token)
            .bind(id)
            .bind(evidence)
            .fetch_one(pool)
            .await
            .map_err(catalog_admin::database_error)?;
    let result: Focus = serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if result.status != "found" {
        return Err(status_error(&result.status));
    }
    result
        .item
        .filter(|entry| entry.id == id && entry.evidence_id == evidence && check_entry(entry))
        .map(|entry| entry.source)
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)
}

struct SaveRoute {
    language: Locale,
    evidence: String,
    receipt: String,
    ordinal: u8,
}

impl SaveRoute {
    fn parse((language, evidence, receipt, ordinal): (String, String, String, u8)) -> Result<Self> {
        if !(1..=2).contains(&ordinal) {
            return Err(StatusCode::NOT_FOUND);
        }
        Ok(Self {
            language: locale(&language)?,
            evidence: editorial::canonical_id(&evidence)?,
            receipt: editorial::canonical_id(&receipt)?,
            ordinal,
        })
    }

    fn seal(&self, token: &str, request: &str, proof: &str) -> String {
        authoring::form_key(
            token,
            "agent-memory-remember",
            self.language.code(),
            &format!(
                "{}/{}/{}/{request}/{proof}",
                self.evidence, self.receipt, self.ordinal
            ),
        )
    }

    fn view(
        self,
        source: Source,
        request_id: String,
        csrf: String,
        days: u16,
        error: Option<MemoryError>,
    ) -> Response {
        super::render(
            self.language,
            Page::AgentMemory(Box::new(MemoryPage::Save {
                evidence_id: self.evidence,
                receipt_id: self.receipt,
                ordinal: self.ordinal,
                source: Box::new(source),
                request_id,
                csrf,
                days,
                error,
            })),
        )
    }

    async fn source(&self, pool: &PgPool, token: &str) -> Result<Source> {
        let raw: String = sqlx::query_scalar(
            "SELECT retrieval.verified_generation_claim($1,$2::uuid,$3::uuid,$4)::text",
        )
        .bind(token)
        .bind(&self.evidence)
        .bind(&self.receipt)
        .bind(i16::from(self.ordinal))
        .fetch_one(pool)
        .await
        .map_err(catalog_admin::database_error)?;
        let result: SourceRead =
            serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        if result.status != "found" {
            return Err(status_error(&result.status));
        }
        result
            .source
            .filter(check_source)
            .ok_or(StatusCode::SERVICE_UNAVAILABLE)
    }

    fn unavailable(self, status: StatusCode) -> Result<Response> {
        library_generation::inaccessible(self.language, self.evidence, status)
    }
}

#[derive(Deserialize)]
struct SourceRead {
    status: String,
    source: Option<Source>,
}

async fn preview(
    State(pool): State<PgPool>,
    Path(path): Path<(String, String, String, u8)>,
    headers: HeaderMap,
) -> Result<Response> {
    let route = SaveRoute::parse(path)?;
    let token = super::session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let source = match route.source(&pool, token).await {
        Ok(source) => source,
        Err(status) => return route.unavailable(status),
    };
    let proof = serde_json::to_string(&source).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let request = library::new_request_id()?;
    let csrf = route.seal(token, &request, &proof);
    Ok(route.view(source, request, csrf, 30, None))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Remember {
    request_id: String,
    csrf: String,
    days: u16,
    consent: Option<String>,
}

async fn save(
    State(pool): State<PgPool>,
    Path(path): Path<(String, String, String, u8)>,
    headers: HeaderMap,
    Form(form): Form<Remember>,
) -> Result<Response> {
    let route = SaveRoute::parse(path)?;
    let token = super::retrieval_evidence::same_origin_token(&headers)?;
    let request = editorial::canonical_id(&form.request_id)?;
    let source = match route.source(&pool, token).await {
        Ok(source) => source,
        Err(status) => return route.unavailable(status),
    };
    let proof = serde_json::to_string(&source).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    authoring::validate_form_key(&form.csrf, &route.seal(token, &request, &proof))?;
    let status = if form.consent.as_deref() == Some("yes") && matches!(form.days, 7 | 30 | 90) {
        sqlx::query_scalar::<_, String>(
            "SELECT agent_memory.remember_claim($1,$2::uuid,$3::uuid,$4,$5::uuid,$6,$7::jsonb)",
        )
        .bind(token)
        .bind(&route.evidence)
        .bind(&route.receipt)
        .bind(i16::from(route.ordinal))
        .bind(&request)
        .bind(form.days as i16)
        .bind(proof)
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?
    } else {
        "invalid".to_owned()
    };
    let (status, error) = match status.as_str() {
        "created" | "replayed" => {
            return Ok(Redirect::to(&index_path(route.language)).into_response());
        }
        "conflict" => (StatusCode::CONFLICT, MemoryError::Conflict),
        "quota" => (StatusCode::CONFLICT, MemoryError::Quota),
        "invalid" => (StatusCode::UNPROCESSABLE_ENTITY, MemoryError::Invalid),
        status => return route.unavailable(status_error(status)),
    };
    Ok((
        status,
        route.view(source, request, form.csrf, form.days, Some(error)),
    )
        .into_response())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Forget {
    csrf: String,
}

async fn forget(
    State(pool): State<PgPool>,
    Path((language, id)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<Forget>,
) -> Result<Response> {
    let language = locale(&language)?;
    let token = super::retrieval_evidence::same_origin_token(&headers)?;
    let id = editorial::canonical_id(&id)?;
    authoring::validate_form_key(&form.csrf, &delete_key(token, language, &id))?;
    let status: String = sqlx::query_scalar("SELECT agent_memory.forget_claim($1,$2::uuid)")
        .bind(token)
        .bind(id)
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?;
    match status.as_str() {
        "deleted" | "replayed" => Ok(Redirect::to(&index_path(language)).into_response()),
        status => Err(status_error(status)),
    }
}
