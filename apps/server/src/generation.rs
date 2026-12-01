use super::{catalog_admin, editorial, notebook, retrieval_evidence, session_token};
use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use learning_domain::retrieval::validate_question;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

type Result<T> = std::result::Result<T, StatusCode>;

#[derive(Clone)]
pub(super) struct GenerationModel(String);

impl GenerationModel {
    pub(super) fn from_environment() -> std::result::Result<Option<Self>, &'static str> {
        match std::env::var("RETRIEVAL_GENERATION_MODEL") {
            Err(std::env::VarError::NotPresent) => Ok(None),
            Ok(id)
                if (1..=128).contains(&id.len())
                    && id.bytes().all(|byte| {
                        byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-_.".contains(&byte)
                    }) =>
            {
                Ok(Some(Self(id)))
            }
            _ => Err("invalid RETRIEVAL_GENERATION_MODEL"),
        }
    }
}

/// Availability only controls UI affordances; enqueue retains database authorization and replay.
pub(super) async fn model_available(pool: &PgPool, model: Option<&GenerationModel>) -> bool {
    let Some(model) = model else {
        return false;
    };
    match sqlx::query_scalar::<_, bool>("SELECT retrieval.generation_model_available($1)")
        .bind(&model.0)
        .fetch_one(pool)
        .await
    {
        Ok(available) => available,
        Err(_) => {
            eprintln!("Generation availability lookup failed; generation controls are hidden.");
            false
        }
    }
}

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route(
            "/api/retrieval/evidence-sets/{evidence}/generations",
            post(enqueue).layer(DefaultBodyLimit::max(8192)),
        )
        .route(
            "/api/retrieval/evidence-sets/{evidence}/generations/{receipt}",
            get(read),
        )
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    request_id: String,
    question: String,
    consent: bool,
}

#[derive(Deserialize)]
pub(super) struct Outcome {
    pub(super) status: String,
    job: Option<Value>,
}

impl Outcome {
    pub(super) fn job<T: DeserializeOwned>(self) -> Result<T> {
        let job = self.job.ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
        serde_json::from_value(job).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)
    }
}

pub(super) fn status_error(status: &str) -> StatusCode {
    match status {
        "busy" | "conflict" => StatusCode::CONFLICT,
        "unavailable" => StatusCode::SERVICE_UNAVAILABLE,
        "consent_required" => StatusCode::FORBIDDEN,
        _ => retrieval_evidence::evidence_error(status),
    }
}

fn response(outcome: Outcome) -> Result<Response> {
    let status = match outcome.status.as_str() {
        "accepted" | "replayed" => StatusCode::ACCEPTED,
        "found" => StatusCode::OK,
        status => return Err(status_error(status)),
    };
    let job = outcome.job.ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    Ok((status, Json(job)).into_response())
}

async fn enqueue(
    State(pool): State<PgPool>,
    Path(evidence): Path<String>,
    model: Option<Extension<GenerationModel>>,
    headers: HeaderMap,
    Json(request): Json<Request>,
) -> Result<Response> {
    let token = retrieval_evidence::same_origin_token(&headers)?;
    if !request.consent {
        return Err(StatusCode::FORBIDDEN);
    }
    let evidence = editorial::canonical_id(&evidence)?;
    let receipt = Uuid::parse_str(&request.request_id)
        .map_err(|_| StatusCode::BAD_REQUEST)?
        .to_string();
    response(
        submit_job(
            &pool,
            token,
            &evidence,
            &receipt,
            &request.question,
            model.as_ref().map(|Extension(model)| model),
            request.consent,
        )
        .await?,
    )
}

pub(super) async fn submit_job(
    pool: &PgPool,
    token: &str,
    evidence: &str,
    receipt: &str,
    question: &str,
    model: Option<&GenerationModel>,
    consent: bool,
) -> Result<Outcome> {
    if !consent {
        return Err(StatusCode::FORBIDDEN);
    }
    let question = question.trim();
    validate_question(question).map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
    let model = model.ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let raw: String = sqlx::query_scalar(
        "SELECT retrieval.enqueue_generation($1,$2::uuid,$3::uuid,$4,$5,$6)::text",
    )
    .bind(token)
    .bind(evidence)
    .bind(receipt)
    .bind(question)
    .bind(&model.0)
    .bind(consent)
    .fetch_one(pool)
    .await
    .map_err(catalog_admin::database_error)?;
    serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)
}

async fn read(
    State(pool): State<PgPool>,
    Path((evidence, receipt)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let evidence = editorial::canonical_id(&evidence)?;
    let receipt = editorial::canonical_id(&receipt)?;
    response(load_job(&pool, token, &evidence, &receipt).await?)
}

pub(super) async fn load_job(
    pool: &PgPool,
    token: &str,
    evidence: &str,
    receipt: &str,
) -> Result<Outcome> {
    let raw: String =
        sqlx::query_scalar("SELECT retrieval.read_generation($1,$2::uuid,$3::uuid)::text")
            .bind(token)
            .bind(evidence)
            .bind(receipt)
            .fetch_one(pool)
            .await
            .map_err(catalog_admin::database_error)?;
    serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)
}
