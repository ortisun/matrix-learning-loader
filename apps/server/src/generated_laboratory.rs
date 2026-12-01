use super::{
    authoring, catalog_admin, editorial, locale, notebook, render, scenario_studio, session_token,
};
use axum::{
    Extension, Form, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use learning_web::{
    Locale, Page,
    catalog_admin::ProgramRow,
    generated_laboratory::{Notice, Proposal, Save, Screen, Source},
};
use serde::Deserialize;
use serde_json::Value;
use sqlx::{PgPool, Row};

type Result<T> = std::result::Result<T, StatusCode>;

/// Registry ID of the approved laboratory drafting model.
#[derive(Clone)]
pub(super) struct LaboratoryGenerationModel(String);

impl LaboratoryGenerationModel {
    pub(super) fn from_environment() -> std::result::Result<Option<Self>, &'static str> {
        match std::env::var("LABORATORY_GENERATION_MODEL") {
            Err(std::env::VarError::NotPresent) => Ok(None),
            Ok(id)
                if (1..=128).contains(&id.len())
                    && id.bytes().all(|byte| {
                        byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-_.".contains(&byte)
                    }) =>
            {
                Ok(Some(Self(id)))
            }
            _ => Err("invalid LABORATORY_GENERATION_MODEL"),
        }
    }
}

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route(
            "/{locale}/admin/programs/{program}/scenarios/generate",
            get(open_request).post(request),
        )
        .route(
            "/{locale}/admin/programs/{program}/scenarios/generate/{request}",
            get(receipt),
        )
        .layer(DefaultBodyLimit::max(4096))
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

fn request_key(token: &str, program: &str, request: &str) -> String {
    authoring::form_key(token, "scenario-generation", program, request)
}

fn base(lang: Locale, program: &ProgramRow) -> String {
    format!("{}/scenarios", authoring::studio_path(lang, program))
}

#[derive(Deserialize)]
struct Curriculum {
    curriculum: String,
}

async fn sources(
    pool: &PgPool,
    token: &str,
    program: &str,
    curriculum: &str,
) -> Result<Vec<Source>> {
    let rows = sqlx::query(
        "SELECT edition_id::text,title,revision,objective_id,locale
         FROM simulation.author_scenario_generation_sources($1,$2::uuid,$3)",
    )
    .bind(token)
    .bind(program)
    .bind(curriculum)
    .fetch_all(pool)
    .await
    .map_err(catalog_admin::database_error)?;
    Ok(rows
        .into_iter()
        .map(|row| Source {
            edition_id: row.get("edition_id"),
            title: row.get("title"),
            revision: row.get("revision"),
            objective_id: row.get("objective_id"),
            language: row.get("locale"),
        })
        .collect())
}

/// Name the provider and pinned model that will receive the lesson (ADR 0012).
async fn provider_label(pool: &PgPool, model: &LaboratoryGenerationModel) -> Result<String> {
    let row: Option<(String, String)> = sqlx::query_as(
        "SELECT provider,provider_model FROM simulation.scenario_generation_model_label($1)",
    )
    .bind(&model.0)
    .fetch_optional(pool)
    .await
    .map_err(catalog_admin::database_error)?;
    match row {
        Some((provider, snapshot)) if provider == "openai" => Ok(format!("OpenAI · {snapshot}")),
        Some((_, tag)) => Ok(format!("Ollama · {tag}")),
        None => Err(StatusCode::SERVICE_UNAVAILABLE),
    }
}

async fn request_screen(
    pool: &PgPool,
    token: &str,
    program: ProgramRow,
    curriculum: String,
    model: &LaboratoryGenerationModel,
    notice: Option<Notice>,
) -> Result<Screen> {
    if !learning_lab::authoring::valid_scope(&curriculum) {
        return Err(StatusCode::NOT_FOUND);
    }
    let sources = sources(pool, token, &program.public_id, &curriculum).await?;
    let provider_label = provider_label(pool, model).await?;
    let request = scenario_studio::new_request()?;
    Ok(Screen::Request {
        provider_label,
        csrf: request_key(token, &program.public_id, &request),
        program,
        curriculum,
        sources,
        request,
        notice,
    })
}

async fn open_request(
    State(pool): State<PgPool>,
    model: Option<Extension<LaboratoryGenerationModel>>,
    Path((code, id)): Path<(String, String)>,
    Query(query): Query<Curriculum>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = authoring::program(&pool, token, &id).await?;
    let Some(Extension(model)) = model else {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    };
    let screen = request_screen(&pool, token, program, query.curriculum, &model, None).await?;
    Ok(render(lang, Page::GeneratedLaboratory(Box::new(screen))))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RequestForm {
    curriculum: String,
    edition: Option<String>,
    consent: Option<String>,
    request: String,
    csrf: String,
}

async fn request(
    State(pool): State<PgPool>,
    model: Option<Extension<LaboratoryGenerationModel>>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<RequestForm>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = authoring::program(&pool, token, &id).await?;
    let Some(Extension(model)) = model else {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    };
    let request = editorial::canonical_id(&form.request)?;
    authoring::validate_form_key(
        &form.csrf,
        &request_key(token, &program.public_id, &request),
    )?;
    let edition = form
        .edition
        .as_deref()
        .map(editorial::canonical_id)
        .transpose()
        .ok()
        .flatten();
    let consent = form.consent.as_deref() == Some("true");
    let status = match &edition {
        Some(edition) => sqlx::query_scalar::<_, String>(
            "SELECT simulation.author_request_scenario_generation($1,$2::uuid,$3::uuid,$4::uuid,$5,$6)",
        )
        .bind(token)
        .bind(&program.public_id)
        .bind(&request)
        .bind(edition)
        .bind(&model.0)
        .bind(consent)
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?,
        None => "invalid".to_owned(),
    };
    let (http, notice) = match status.as_str() {
        "created" | "replayed" => {
            return Ok(Redirect::to(&format!(
                "{}/generate/{request}?curriculum={}",
                base(lang, &program),
                authoring::encode_query(&form.curriculum)
            ))
            .into_response());
        }
        "invalid" | "not_found" => (StatusCode::UNPROCESSABLE_ENTITY, Notice::Invalid),
        "consent_required" => (StatusCode::UNPROCESSABLE_ENTITY, Notice::ConsentRequired),
        "busy" => (StatusCode::CONFLICT, Notice::Busy),
        "conflict" => (StatusCode::CONFLICT, Notice::Conflict),
        "unavailable" => (StatusCode::SERVICE_UNAVAILABLE, Notice::Unavailable),
        "forbidden" => return Err(StatusCode::FORBIDDEN),
        "unauthenticated" => return Err(StatusCode::UNAUTHORIZED),
        _ => return Err(StatusCode::INTERNAL_SERVER_ERROR),
    };
    let screen =
        request_screen(&pool, token, program, form.curriculum, &model, Some(notice)).await?;
    Ok((
        http,
        render(lang, Page::GeneratedLaboratory(Box::new(screen))),
    )
        .into_response())
}

fn proposal(document: &Value) -> Option<Proposal> {
    Some(Proposal {
        title: document.get("title")?.as_str()?.to_owned(),
        instructions: document.get("instructions")?.as_str()?.to_owned(),
        candidates: document
            .get("files")?
            .as_array()?
            .iter()
            .map(|file| file.get("name").and_then(Value::as_str).map(str::to_owned))
            .collect::<Option<Vec<_>>>()?,
        reference: document.get("reference_from")?.as_str()?.to_owned(),
    })
}

async fn receipt(
    State(pool): State<PgPool>,
    Path((code, id, request)): Path<(String, String, String)>,
    Query(query): Query<Curriculum>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = authoring::program(&pool, token, &id).await?;
    let request = editorial::canonical_id(&request)?;
    let row = sqlx::query(
        "SELECT state,failure,document,edition_title,objective_id
         FROM simulation.author_scenario_generation($1,$2::uuid,$3::uuid)",
    )
    .bind(token)
    .bind(&program.public_id)
    .bind(&request)
    .fetch_optional(&pool)
    .await
    .map_err(catalog_admin::database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    let state: String = row.get("state");
    let document: Option<String> = row.get("document");
    // The stored JSONB is canonical; reserialize it compactly for the editor.
    let parsed = document
        .as_deref()
        .map(serde_json::from_str::<Value>)
        .transpose()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let proposal = parsed.as_ref().and_then(proposal);
    let save = match (&parsed, state.as_str()) {
        (Some(document), "completed") => Some(Save {
            curriculum: query.curriculum.clone(),
            objective: row.get("objective_id"),
            document: document.to_string(),
            csrf: scenario_studio::create_key(token, &program.public_id, &request),
            request: request.clone(),
        }),
        _ => None,
    };
    let screen = Screen::Receipt {
        program,
        curriculum: query.curriculum,
        request,
        state,
        failure: row.get("failure"),
        edition_title: row.get("edition_title"),
        proposal,
        save,
    };
    Ok(render(lang, Page::GeneratedLaboratory(Box::new(screen))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proposal_reads_only_learner_facing_fields() {
        let document = serde_json::json!({
            "title": "Pick", "instructions": "Context", "reference_from": "b",
            "files": [{"name": "a", "text": "secret-a"}, {"name": "b", "text": "secret-b"}]
        });
        let read = proposal(&document).unwrap();
        assert_eq!(read.candidates, ["a", "b"]);
        assert_eq!(read.reference, "b");
        assert!(proposal(&serde_json::json!({"title": "x"})).is_none());
    }
}
