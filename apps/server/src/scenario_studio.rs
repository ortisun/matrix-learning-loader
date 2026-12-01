use super::{authoring, catalog_admin, editorial, locale, notebook, render, session_token};
use axum::{
    Form, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use learning_lab::authoring::{Document, MAX_DRAFT_BYTES, valid_scope};
use learning_web::{
    Locale, Page,
    catalog_admin::ProgramRow,
    scenario_studio::{Draft, Material, Notice, QualificationState, Row as StudioRow, Screen},
};
use serde::Deserialize;
use serde_json::Value;
use sqlx::{PgPool, Row, postgres::PgRow};
use uuid::Builder;

const MAX_FORM_BYTES: usize = 256 * 1024;

type Result<T> = std::result::Result<T, StatusCode>;

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/admin/programs/{program}/scenarios", get(index))
        .route(
            "/{locale}/admin/programs/{program}/scenarios/new",
            get(open_create).post(create),
        )
        .route(
            "/{locale}/admin/programs/{program}/scenarios/{scenario}",
            get(author_detail),
        )
        .route("/{locale}/review/scenarios", get(review_queue))
        .route(
            "/{locale}/review/scenarios/{scenario}",
            get(review_detail).post(approve),
        )
        .layer(DefaultBodyLimit::max(MAX_FORM_BYTES))
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

fn author_path(lang: Locale, program: &ProgramRow) -> String {
    format!("{}/scenarios", authoring::studio_path(lang, program))
}

fn review_path(lang: Locale, scenario: &str) -> String {
    format!("/{}/review/scenarios/{scenario}", lang.code())
}

pub(super) fn new_request() -> Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    Ok(Builder::from_random_bytes(bytes).into_uuid().to_string())
}

pub(super) fn create_key(token: &str, program: &str, request: &str) -> String {
    authoring::form_key(token, "scenario-create", program, request)
}

fn review_key(token: &str, scenario: &str, digest: &str) -> String {
    authoring::form_key(token, "scenario-review", scenario, digest)
}

fn response(lang: Locale, screen: Screen) -> Response {
    render(lang, Page::ScenarioStudio(Box::new(screen)))
}

fn row(record: &PgRow) -> StudioRow {
    StudioRow {
        id: record.get("scenario_id"),
        program: record.get("program_uuid"),
        program_name: record.get("program_name"),
        curriculum: record.get("curriculum_version"),
        objective: record.get("objective_id"),
        code: record.get("scenario_code"),
        revision: record.get("revision"),
        title: record.get("title"),
        ttl_seconds: record.get("ttl_seconds"),
        approved: record.get("approved"),
        terminal_enabled: record.get("terminal_enabled"),
    }
}

fn material(record: PgRow) -> Result<Material> {
    let status: Option<String> = record.get("qualification_status");
    let qualification = match status.as_deref() {
        Some("pending") => QualificationState::Pending,
        Some("running") => QualificationState::Running,
        Some("retrying") => QualificationState::Retrying,
        Some("failed") => QualificationState::Failed,
        Some("cancelled") => QualificationState::Cancelled,
        Some("passed") => QualificationState::Passed,
        Some("legacy_hold") => QualificationState::LegacyHold,
        Some("withdrawn") => QualificationState::Withdrawn,
        None => return Err(StatusCode::FORBIDDEN),
        _ => return Err(StatusCode::INTERNAL_SERVER_ERROR),
    };
    Ok(Material {
        row: row(&record),
        document: record.get("document"),
        digest: record.get("digest"),
        rationale: record.get("rationale"),
        qualification,
    })
}

async fn curricula(pool: &PgPool, token: &str, program: &ProgramRow) -> Result<Vec<String>> {
    sqlx::query_scalar("SELECT version FROM curriculum.author_curricula($1,$2::uuid) ORDER BY version COLLATE \"C\"")
        .bind(token).bind(&program.public_id).fetch_all(pool).await.map_err(catalog_admin::database_error)
}

async fn objectives(
    pool: &PgPool,
    token: &str,
    program: &ProgramRow,
    curriculum: &str,
) -> Result<Vec<(String, String)>> {
    sqlx::query_as("SELECT objective_id,competency FROM curriculum.author_objectives($1,$2::uuid,$3) ORDER BY objective_id COLLATE \"C\"")
        .bind(token).bind(&program.public_id).bind(curriculum).fetch_all(pool).await.map_err(catalog_admin::database_error)
}

async fn index(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = authoring::program(&pool, token, &id).await?;
    let rows = sqlx::query("SELECT scenario_id::text,program_uuid::text,program_name,curriculum_version,objective_id,scenario_code,revision,title,ttl_seconds,approved,terminal_enabled FROM simulation.author_scenarios($1,$2::uuid)")
        .bind(token).bind(&program.public_id).fetch_all(&pool).await.map_err(catalog_admin::database_error)?;
    let curricula = curricula(&pool, token, &program).await?;
    Ok(response(
        lang,
        Screen::AuthorIndex {
            program,
            curricula,
            rows: rows.iter().map(row).collect(),
        },
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CurriculumQuery {
    curriculum: String,
}

fn draft(token: &str, program: &ProgramRow, input: CreateForm) -> Draft {
    let CreateForm {
        curriculum,
        objective,
        ttl_seconds,
        document,
        request,
        ..
    } = input;
    Draft {
        query: format!("?curriculum={}", authoring::encode_query(&curriculum)),
        csrf: create_key(token, &program.public_id, &request),
        curriculum,
        objective,
        ttl_seconds,
        document,
        request,
    }
}

async fn open_create(
    State(pool): State<PgPool>,
    model: Option<axum::Extension<super::generated_laboratory::LaboratoryGenerationModel>>,
    Path((code, id)): Path<(String, String)>,
    Query(query): Query<CurriculumQuery>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = authoring::program(&pool, token, &id).await?;
    let generation = model.is_some();
    if !valid_scope(&query.curriculum)
        || !curricula(&pool, token, &program)
            .await?
            .contains(&query.curriculum)
    {
        return Err(StatusCode::NOT_FOUND);
    }
    let objectives = objectives(&pool, token, &program, &query.curriculum).await?;
    let draft = draft(
        token,
        &program,
        CreateForm {
            curriculum: query.curriculum,
            objective: String::new(),
            ttl_seconds: "120".into(),
            document: String::new(),
            request: new_request()?,
            csrf: String::new(),
        },
    );
    Ok(response(
        lang,
        Screen::Create {
            program,
            draft,
            objectives,
            notice: None,
            generation,
        },
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateForm {
    curriculum: String,
    objective: String,
    ttl_seconds: String,
    document: String,
    request: String,
    csrf: String,
}

fn validated_document(text: &str, objective: &str) -> Option<Value> {
    let document = Document::load(text).ok()?;
    (document.objective == objective).then_some(document.value)
}

fn error_outcome(status: &str) -> Result<(StatusCode, Notice)> {
    match status {
        "invalid" => Ok((StatusCode::UNPROCESSABLE_ENTITY, Notice::Invalid)),
        "conflict" => Ok((StatusCode::CONFLICT, Notice::Conflict)),
        "qualification_required" => Ok((StatusCode::CONFLICT, Notice::QualificationRequired)),
        "self_review" => Ok((StatusCode::FORBIDDEN, Notice::IndependentReview)),
        "not_found" => Err(StatusCode::NOT_FOUND),
        "forbidden" => Err(StatusCode::FORBIDDEN),
        "unauthenticated" => Err(StatusCode::UNAUTHORIZED),
        _ => Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
}

async fn create(
    State(pool): State<PgPool>,
    model: Option<axum::Extension<super::generated_laboratory::LaboratoryGenerationModel>>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
    Form(mut input): Form<CreateForm>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = authoring::program(&pool, token, &id).await?;
    let generation = model.is_some();
    input.request =
        editorial::canonical_id(&input.request).map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
    authoring::validate_form_key(
        &input.csrf,
        &create_key(token, &program.public_id, &input.request),
    )?;
    let ttl = input
        .ttl_seconds
        .trim()
        .parse::<i32>()
        .ok()
        .filter(|ttl| (5..=7200).contains(ttl));
    let document = (input.document.len() <= MAX_DRAFT_BYTES)
        .then(|| validated_document(&input.document, &input.objective))
        .flatten();
    let status = match (ttl, document) {
        (Some(ttl), Some(document)) if valid_scope(&input.curriculum) => {
            sqlx::query_scalar::<_, String>(
                "SELECT simulation.author_store_scenario($1,$2::uuid,$3::uuid,$4,$5,$6,$7::text::jsonb)",
            )
            .bind(token)
            .bind(&program.public_id)
            .bind(&input.request)
            .bind(&input.curriculum)
            .bind(&input.objective)
            .bind(ttl)
            .bind(document.to_string())
            .fetch_one(&pool)
            .await
            .map_err(catalog_admin::database_error)?
        }
        _ => "invalid".to_owned(),
    };
    if matches!(status.as_str(), "created" | "replayed") {
        return Ok(Redirect::to(&format!(
            "{}/{}?saved=created",
            author_path(lang, &program),
            input.request
        ))
        .into_response());
    }
    let (http_status, notice) = error_outcome(&status)?;
    if status == "conflict" {
        input.request = new_request()?;
    }
    let objectives = if valid_scope(&input.curriculum) {
        objectives(&pool, token, &program, &input.curriculum).await?
    } else {
        Vec::new()
    };
    let draft = draft(token, &program, input);
    Ok((
        http_status,
        response(
            lang,
            Screen::Create {
                program,
                draft,
                objectives,
                notice: Some(notice),
                generation,
            },
        ),
    )
        .into_response())
}

#[derive(Deserialize)]
struct Saved {
    saved: Option<String>,
}

async fn author_detail(
    State(pool): State<PgPool>,
    Path((code, id, scenario)): Path<(String, String, String)>,
    Query(query): Query<Saved>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = authoring::program(&pool, token, &id).await?;
    let scenario = editorial::canonical_id(&scenario)?;
    let record = sqlx::query("SELECT scenario_id::text,program_uuid::text,program_name,curriculum_version,objective_id,scenario_code,revision,title,ttl_seconds,approved,terminal_enabled,document,digest,rationale,simulation.visible_scenario_qualification_status($1,scenario_id) AS qualification_status FROM simulation.author_scenario($1,$2::uuid,$3::uuid)")
        .bind(token).bind(&program.public_id).bind(scenario).fetch_optional(&pool).await.map_err(catalog_admin::database_error)?
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok(response(
        lang,
        Screen::AuthorDetail {
            program,
            material: material(record)?,
            notice: (query.saved.as_deref() == Some("created")).then_some(Notice::Created),
        },
    ))
}

async fn review_queue(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    catalog_admin::require_session(&pool, token).await?;
    let rows = sqlx::query("SELECT scenario_id::text,program_uuid::text,program_name,curriculum_version,objective_id,scenario_code,revision,title,ttl_seconds,approved,terminal_enabled FROM simulation.reviewer_scenarios($1)")
        .bind(token).fetch_all(&pool).await.map_err(catalog_admin::database_error)?;
    Ok(response(
        lang,
        Screen::ReviewQueue {
            rows: rows.iter().map(row).collect(),
        },
    ))
}

async fn review_material(pool: &PgPool, token: &str, id: &str) -> Result<Material> {
    let record = sqlx::query("SELECT scenario_id::text,program_uuid::text,program_name,curriculum_version,objective_id,scenario_code,revision,title,ttl_seconds,approved,terminal_enabled,document,digest,rationale,simulation.visible_scenario_qualification_status($1,scenario_id) AS qualification_status FROM simulation.reviewer_scenario($1,$2::uuid)")
        .bind(token).bind(id).fetch_optional(pool).await.map_err(catalog_admin::database_error)?
        .ok_or(StatusCode::NOT_FOUND)?;
    material(record)
}

fn review_screen(token: &str, material: Material, notice: Option<Notice>) -> Screen {
    let csrf = review_key(token, &material.row.id, &material.digest);
    Screen::ReviewDetail {
        material,
        csrf,
        notice,
    }
}

async fn review_detail(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    Query(query): Query<Saved>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    catalog_admin::require_session(&pool, token).await?;
    let id = editorial::canonical_id(&id)?;
    let material = review_material(&pool, token, &id).await?;
    let notice = (material.row.approved && query.saved.as_deref() == Some("approved"))
        .then_some(Notice::Approved);
    Ok(response(lang, review_screen(token, material, notice)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ApprovalForm {
    digest: String,
    csrf: String,
    rationale: String,
}

async fn approve(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
    Form(input): Form<ApprovalForm>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    catalog_admin::require_session(&pool, token).await?;
    let id = editorial::canonical_id(&id)?;
    authoring::validate_form_key(&input.csrf, &review_key(token, &id, &input.digest))?;
    let material = review_material(&pool, token, &id).await?;
    let status = if material.digest != input.digest {
        "conflict".to_owned()
    } else if !editorial::valid_rationale(&input.rationale)
        || validated_document(&material.document, &material.row.objective).is_none()
    {
        "invalid".to_owned()
    } else {
        sqlx::query_scalar::<_, String>(
            "SELECT simulation.approve_browser_scenario($1,$2::uuid,$3,$4)",
        )
        .bind(token)
        .bind(&id)
        .bind(&input.digest)
        .bind(input.rationale.trim())
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?
    };
    if matches!(status.as_str(), "created" | "replayed") {
        return Ok(
            Redirect::to(&format!("{}?saved=approved", review_path(lang, &id))).into_response(),
        );
    }
    let (http_status, notice) = error_outcome(&status)?;
    Ok((
        http_status,
        response(lang, review_screen(token, material, Some(notice))),
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use learning_lab::authoring::MAX_STORED_DOCUMENT_BYTES;

    fn document() -> Value {
        serde_json::json!({
            "id":"artifact-check", "version":1, "objective":"integrity", "title":"Compare release notes",
            "instructions":"Verify the published checksum.", "source":"https://example.invalid/integrity",
            "files":[{"name":"candidate","text":"Release notes"}], "reference_from":"candidate",
            "reference_file":"reference.sha256", "criteria":[{"path":"release","kind":"matching_bytes","points":100}]
        })
    }

    #[test]
    fn validates_provider_material_and_exact_objective() {
        let mut material = document();
        assert!(validated_document(&material.to_string(), "integrity").is_some());
        assert!(validated_document(&material.to_string(), "other").is_none());
        material["criteria"][0]["kind"] = "unrecognized".into();
        assert!(validated_document(&material.to_string(), "integrity").is_none());
    }

    #[test]
    fn rejects_unusable_sources_and_oversized_material() {
        let mut material = document();
        material["source"] = "https://name:password@example.invalid/content".into();
        assert!(validated_document(&material.to_string(), "integrity").is_none());
        assert!(
            validated_document(&" ".repeat(MAX_STORED_DOCUMENT_BYTES + 1), "integrity").is_none()
        );
    }

    #[test]
    fn rejects_null_bytes_that_cannot_be_persisted_in_postgres_jsonb() {
        let mut material = document();
        material["files"][0]["text"] = "release\0file".into();
        assert!(validated_document(&material.to_string(), "integrity").is_none());
    }

    #[test]
    fn review_key_is_tied_to_identity_and_document() {
        let key = review_key("owner", "scenario", "digest");
        assert_ne!(key, review_key("owner", "scenario", "changed"));
        assert_ne!(key, review_key("other", "scenario", "digest"));
        assert_ne!(key, create_key("owner", "scenario", "digest"));
    }
}
