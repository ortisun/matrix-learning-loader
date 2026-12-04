use super::{catalog_admin, locale, render, session_token};
use axum::{
    Form, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use learning_domain::authoring::{Domain, Inventory, LessonDraft, Objective};
use learning_web::{
    Locale, Page,
    authoring::{
        AuthoringError, CurriculumForm, CurriculumRow, LessonForm, LessonInput, LessonPreview,
        LessonRow, ObjectiveChoice, ObjectiveInput, Studio,
    },
    catalog_admin::ProgramRow,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Row, postgres::PgRow};
use std::collections::HashMap;
use subtle::ConstantTimeEq;
use uuid::Uuid;

const MAX_OBJECTIVES: usize = 32;
const MAX_LESSON_BODY_BYTES: usize = 60 * 1024;

type Result<T> = std::result::Result<T, StatusCode>;

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/admin/programs/{program}", get(studio))
        .route(
            "/{locale}/admin/programs/{program}/curricula/new",
            get(open_curriculum).post(save_curriculum),
        )
        .route(
            "/{locale}/admin/programs/{program}/lessons/new",
            get(open_lesson).post(save_lesson),
        )
        .route(
            "/{locale}/admin/programs/{program}/lessons/{edition}",
            get(preview),
        )
        .layer(DefaultBodyLimit::max(512 * 1024))
        .layer(axum::middleware::map_response(|response: Response| async {
            super::notebook::private(response)
        }))
}

pub(super) fn form_key(token: &str, action: &str, program: &str, target: &str) -> String {
    let mut hash = Sha256::new();
    for part in ["matrix.authoring.v1", action, program, target, token] {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part.as_bytes());
    }
    format!("{:x}", hash.finalize())
}

pub(super) fn validate_form_key(received: &str, expected: &str) -> Result<()> {
    if !bool::from(received.as_bytes().ct_eq(expected.as_bytes())) {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(())
}

fn identifier(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.chars().count() <= max && !value.chars().any(char::is_control)
}

pub(super) fn valid_lesson(draft: &LessonDraft) -> bool {
    draft.validate().is_ok()
        && identifier(&draft.lesson, 96)
        && identifier(&draft.title, 200)
        && draft.body.len() <= MAX_LESSON_BODY_BYTES
        && draft.sources.len() <= 20
        && draft.sources.iter().all(|url| url.len() <= 2048)
}

pub(super) fn encode_query(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

pub(super) fn studio_path(lang: Locale, program: &ProgramRow) -> String {
    format!("/{}/admin/programs/{}", lang.code(), program.public_id)
}

pub(super) async fn program(pool: &PgPool, token: &str, id: &str) -> Result<ProgramRow> {
    let public_id = Uuid::parse_str(id)
        .map_err(|_| StatusCode::NOT_FOUND)?
        .to_string();
    catalog_admin::require_session(pool, token).await?;
    let (program_id, name, listed) =
        sqlx::query_as("SELECT * FROM catalog.author_program($1,$2::uuid)")
            .bind(token)
            .bind(&public_id)
            .fetch_optional(pool)
            .await
            .map_err(catalog_admin::database_error)?
            .ok_or(StatusCode::NOT_FOUND)?;
    Ok(ProgramRow {
        public_id,
        program_id,
        name,
        listed,
    })
}

fn lesson_row(row: &PgRow) -> LessonRow {
    LessonRow {
        edition_id: row.get("edition_id"),
        curriculum_version: row.get("curriculum_version"),
        objective_id: row.get("objective_id"),
        lesson_id: row.get("lesson_id"),
        revision: row.get("revision"),
        language: row.get("locale"),
        title: row.get("title"),
        approved: row.get("approved"),
    }
}

async fn exact_lesson(
    pool: &PgPool,
    token: &str,
    program: &ProgramRow,
    edition: &str,
) -> Result<(LessonRow, String, Vec<String>)> {
    let edition = Uuid::parse_str(edition)
        .map_err(|_| StatusCode::NOT_FOUND)?
        .to_string();
    let row = sqlx::query("SELECT edition_id::text, curriculum_version, objective_id, lesson_id, revision, locale, title, approved, body, source_urls
                           FROM content.author_lesson($1,$2::uuid,$3::uuid)")
        .bind(token).bind(&program.public_id).bind(edition)
        .fetch_optional(pool).await.map_err(catalog_admin::database_error)?
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok((lesson_row(&row), row.get("body"), row.get("source_urls")))
}

pub(super) async fn studio(
    State(pool): State<PgPool>,
    Path((lang, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&lang)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = program(&pool, token, &id).await?;
    let (curricula, lessons) = tokio::try_join!(
        sqlx::query_as::<_, (String, i64)>("SELECT * FROM curriculum.author_curricula($1,$2::uuid)")
            .bind(token).bind(&program.public_id).fetch_all(&pool),
        sqlx::query("SELECT edition_id::text, curriculum_version, objective_id, lesson_id, revision, locale, title, approved
                     FROM content.author_lessons($1,$2::uuid)")
            .bind(token).bind(&program.public_id).fetch_all(&pool),
    ).map_err(catalog_admin::database_error)?;
    let base = studio_path(lang, &program);
    let curricula = curricula
        .into_iter()
        .map(|(version, objective_count)| {
            let new_lesson_href =
                format!("{base}/lessons/new?curriculum={}", encode_query(&version));
            CurriculumRow {
                version,
                objective_count,
                new_lesson_href,
            }
        })
        .collect();
    let lessons = lessons.iter().map(lesson_row).collect();
    Ok(render(
        lang,
        Page::ContentStudio(Studio {
            program,
            curricula,
            lessons,
        }),
    ))
}

pub(super) async fn open_curriculum(
    State(pool): State<PgPool>,
    Path((lang, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&lang)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = program(&pool, token, &id).await?;
    let csrf = form_key(token, "curriculum", &program.public_id, "");
    Ok(render(
        lang,
        Page::AuthorCurriculum(CurriculumForm {
            program,
            version: String::new(),
            rows: vec![ObjectiveInput::default()],
            csrf,
            error: None,
        }),
    ))
}

fn inventory(program: &ProgramRow, version: &str, rows: &[ObjectiveInput]) -> Option<Inventory> {
    let version = version.trim();
    if !identifier(version, 64) {
        return None;
    }
    let mut domains: Vec<Domain> = Vec::new();
    for row in rows {
        let (domain, objective, competency) = (
            row.domain.trim(),
            row.objective.trim(),
            row.competency.trim(),
        );
        if domain.is_empty() && objective.is_empty() && competency.is_empty() {
            continue;
        }
        if !identifier(domain, 96) || !identifier(objective, 96) || !identifier(competency, 240) {
            return None;
        }
        let objective = Objective {
            id: objective.to_owned(),
            competency: competency.to_owned(),
        };
        if let Some(group) = domains.iter_mut().find(|group| group.id == domain) {
            group.objectives.push(objective);
        } else {
            domains.push(Domain {
                id: domain.to_owned(),
                title: Default::default(),
                objectives: vec![objective],
            });
        }
    }
    let inventory = Inventory {
        program: program.program_id.clone(),
        version: version.to_owned(),
        domains,
        exam: None,
    };
    inventory.inventory().ok()?;
    Some(inventory)
}

fn take_field(fields: &mut HashMap<String, String>, key: &str) -> String {
    let mut value = fields.remove(key).unwrap_or_default();
    // Exclude NUL from reflected HTML and SQL text. Mark the input invalid at the handler.
    value.retain(|character| character != '\0');
    value
}

pub(super) async fn save_curriculum(
    State(pool): State<PgPool>,
    Path((lang, id)): Path<(String, String)>,
    headers: HeaderMap,
    Form(mut fields): Form<HashMap<String, String>>,
) -> Result<Response> {
    let lang = locale(&lang)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = program(&pool, token, &id).await?;
    let csrf = form_key(token, "curriculum", &program.public_id, "");
    validate_form_key(fields.get("csrf").map_or("", String::as_str), &csrf)?;
    let has_nul = fields.values().any(|value| value.contains('\0'));
    let count = fields
        .get("rows")
        .and_then(|rows| rows.parse::<usize>().ok())
        .filter(|count| (1..=MAX_OBJECTIVES).contains(count))
        .ok_or(StatusCode::BAD_REQUEST)?;
    let mut rows: Vec<_> = (0..count)
        .map(|index| ObjectiveInput {
            domain: take_field(&mut fields, &format!("domain_{index}")),
            objective: take_field(&mut fields, &format!("objective_{index}")),
            competency: take_field(&mut fields, &format!("competency_{index}")),
        })
        .collect();
    let version = take_field(&mut fields, "version");
    let action = fields.get("action").map_or("save", String::as_str);
    if action == "add" && rows.len() < MAX_OBJECTIVES && !has_nul {
        rows.push(ObjectiveInput::default());
        return Ok(render(
            lang,
            Page::AuthorCurriculum(CurriculumForm {
                program,
                version,
                rows,
                csrf,
                error: None,
            }),
        ));
    }
    let status = if action == "save"
        && !has_nul
        && let Some(document) = inventory(&program, &version, &rows)
    {
        let json =
            serde_json::to_string(&document).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        sqlx::query_scalar("SELECT curriculum.author_store_inventory($1,$2::uuid,$3,$4::jsonb)")
            .bind(token)
            .bind(&program.public_id)
            .bind(&document.version)
            .bind(json)
            .fetch_one(&pool)
            .await
            .map_err(catalog_admin::database_error)?
    } else {
        "invalid".to_owned()
    };
    let (status, error) = match status.as_str() {
        "created" | "replayed" => {
            return Ok(
                Redirect::to(&format!("{}#curricula", studio_path(lang, &program))).into_response(),
            );
        }
        "conflict" => (StatusCode::CONFLICT, AuthoringError::CurriculumConflict),
        "invalid" => (
            StatusCode::UNPROCESSABLE_ENTITY,
            AuthoringError::InvalidCurriculum,
        ),
        "unauthenticated" => return Err(StatusCode::UNAUTHORIZED),
        "forbidden" => return Err(StatusCode::FORBIDDEN),
        "not_found" => return Err(StatusCode::NOT_FOUND),
        _ => return Err(StatusCode::INTERNAL_SERVER_ERROR),
    };
    let page = Page::AuthorCurriculum(CurriculumForm {
        program,
        version,
        rows,
        csrf,
        error: Some(error),
    });
    Ok((status, render(lang, page)).into_response())
}

pub(super) async fn objectives(
    pool: &PgPool,
    token: &str,
    program: &ProgramRow,
    curriculum: &str,
) -> Result<Vec<ObjectiveChoice>> {
    if !identifier(curriculum, 512) {
        return Err(StatusCode::NOT_FOUND);
    }
    let rows: Vec<(String, String, String)> =
        sqlx::query_as("SELECT * FROM curriculum.author_objectives($1,$2::uuid,$3)")
            .bind(token)
            .bind(&program.public_id)
            .bind(curriculum)
            .fetch_all(pool)
            .await
            .map_err(catalog_admin::database_error)?;
    if rows.is_empty() {
        return Err(StatusCode::NOT_FOUND);
    }
    Ok(rows
        .into_iter()
        .map(|(domain, objective, competency)| ObjectiveChoice {
            domain,
            objective,
            competency,
        })
        .collect())
}

#[derive(Deserialize)]
pub(super) struct LessonSelection {
    curriculum: Option<String>,
    from: Option<String>,
}

fn lesson_form_key(token: &str, program: &str, curriculum: &str, origin: Option<&str>) -> String {
    match origin {
        Some(origin) => form_key(
            token,
            "lesson-generated-revision",
            program,
            &format!("{curriculum}/{origin}"),
        ),
        None => form_key(token, "lesson", program, curriculum),
    }
}

pub(super) async fn open_lesson(
    State(pool): State<PgPool>,
    Path((lang, id)): Path<(String, String)>,
    Query(selection): Query<LessonSelection>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&lang)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = program(&pool, token, &id).await?;
    let (curriculum, draft, language_query, origin) = match (selection.curriculum, selection.from) {
        (Some(curriculum), None) => {
            let language_query = format!("?curriculum={}", encode_query(&curriculum));
            (
                curriculum,
                LessonInput {
                    objective: String::new(),
                    lesson_id: String::new(),
                    revision: 1,
                    language: lang.code().to_owned(),
                    title: String::new(),
                    body: String::new(),
                    sources: String::new(),
                },
                language_query,
                None,
            )
        }
        (None, Some(edition)) => {
            let (previous, body, sources) = exact_lesson(&pool, token, &program, &edition).await?;
            let origin = super::generated_lessons::load_provenance(
                &pool,
                token,
                &program.public_id,
                &previous.edition_id,
            )
            .await?
            .map(|_| previous.edition_id.clone());
            let revision = previous
                .revision
                .checked_add(1)
                .ok_or(StatusCode::CONFLICT)?;
            (
                previous.curriculum_version,
                LessonInput {
                    objective: previous.objective_id,
                    lesson_id: previous.lesson_id,
                    revision,
                    language: previous.language,
                    title: previous.title,
                    body,
                    sources: sources.join("\n"),
                },
                format!("?from={}", previous.edition_id),
                origin,
            )
        }
        _ => return Err(StatusCode::BAD_REQUEST),
    };
    let options = objectives(&pool, token, &program, &curriculum).await?;
    let csrf = lesson_form_key(token, &program.public_id, &curriculum, origin.as_deref());
    Ok(render(
        lang,
        Page::AuthorLesson(LessonForm {
            program,
            curriculum,
            options,
            draft,
            csrf,
            error: None,
            language_query,
            origin,
        }),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LessonFields {
    curriculum: String,
    objective: String,
    lesson_id: String,
    revision: i32,
    language: String,
    title: String,
    body: String,
    sources: String,
    csrf: String,
    origin: Option<String>,
}

pub(super) async fn save_lesson(
    State(pool): State<PgPool>,
    Path((lang, id)): Path<(String, String)>,
    headers: HeaderMap,
    Form(fields): Form<LessonFields>,
) -> Result<Response> {
    let lang = locale(&lang)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = program(&pool, token, &id).await?;
    let curriculum = fields.curriculum;
    let origin = fields
        .origin
        .as_deref()
        .map(super::editorial::canonical_id)
        .transpose()?;
    let csrf = lesson_form_key(token, &program.public_id, &curriculum, origin.as_deref());
    validate_form_key(&fields.csrf, &csrf)?;
    if let Some(edition) = &origin {
        let (previous, _, _) = exact_lesson(&pool, token, &program, edition).await?;
        if previous.curriculum_version != curriculum
            || previous.lesson_id != fields.lesson_id
            || previous.language != fields.language
            || previous.revision.checked_add(1) != Some(fields.revision)
        {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
    }
    let options = objectives(&pool, token, &program, &curriculum).await?;
    let mut input = LessonInput {
        objective: fields.objective,
        lesson_id: fields.lesson_id,
        revision: fields.revision,
        language: fields.language,
        title: fields.title,
        body: fields.body,
        sources: fields.sources,
    };
    let mut has_nul = false;
    for value in [
        &mut input.objective,
        &mut input.lesson_id,
        &mut input.language,
        &mut input.title,
        &mut input.body,
        &mut input.sources,
    ] {
        has_nul |= value.contains('\0');
        value.retain(|character| character != '\0');
    }
    let draft = LessonDraft {
        program: program.program_id.clone(),
        curriculum_version: curriculum.clone(),
        objective: input.objective.clone(),
        lesson: input.lesson_id.trim().to_owned(),
        revision: input.revision,
        locale: input.language.clone(),
        title: input.title.trim().to_owned(),
        body: input.body.replace("\r\n", "\n"),
        sources: input
            .sources
            .lines()
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .map(str::to_owned)
            .collect(),
    };
    let valid_objective = options
        .iter()
        .any(|option| option.objective == draft.objective);
    let (status, edition): (String, Option<String>) = if !valid_objective {
        ("unknown_objective".to_owned(), None)
    } else if has_nul || !valid_lesson(&draft) {
        ("invalid".to_owned(), None)
    } else {
        sqlx::query_as("SELECT status, edition_id::text FROM content.author_store_lesson($1,$2::uuid,$3,$4,$5,$6,$7,$8,$9,$10)")
            .bind(token).bind(&program.public_id).bind(&draft.curriculum_version).bind(&draft.objective)
            .bind(&draft.lesson).bind(draft.revision).bind(&draft.locale).bind(&draft.title).bind(&draft.body).bind(&draft.sources)
            .fetch_one(&pool).await.map_err(catalog_admin::database_error)?
    };
    let (status, error) = match status.as_str() {
        "created" | "replayed" => {
            let edition = edition.ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
            return Ok(Redirect::to(&format!(
                "{}/lessons/{edition}?saved=true",
                studio_path(lang, &program)
            ))
            .into_response());
        }
        "conflict" => (StatusCode::CONFLICT, AuthoringError::LessonConflict),
        "invalid" => (
            StatusCode::UNPROCESSABLE_ENTITY,
            AuthoringError::InvalidLesson,
        ),
        "unknown_objective" => (
            StatusCode::UNPROCESSABLE_ENTITY,
            AuthoringError::UnknownObjective,
        ),
        "unauthenticated" => return Err(StatusCode::UNAUTHORIZED),
        "forbidden" => return Err(StatusCode::FORBIDDEN),
        "not_found" => return Err(StatusCode::NOT_FOUND),
        _ => return Err(StatusCode::INTERNAL_SERVER_ERROR),
    };
    let language_query = match &origin {
        Some(edition) => format!("?from={edition}"),
        None => format!("?curriculum={}", encode_query(&curriculum)),
    };
    let page = Page::AuthorLesson(LessonForm {
        program,
        curriculum,
        options,
        draft: input,
        csrf,
        error: Some(error),
        language_query,
        origin,
    });
    Ok((status, render(lang, page)).into_response())
}

#[derive(Deserialize)]
pub(super) struct PreviewQuery {
    #[serde(default)]
    saved: bool,
}

pub(super) async fn preview(
    State(pool): State<PgPool>,
    Path((lang, id, edition)): Path<(String, String, String)>,
    Query(query): Query<PreviewQuery>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&lang)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = program(&pool, token, &id).await?;
    let (lesson, body, sources) = exact_lesson(&pool, token, &program, &edition).await?;
    let provenance = super::generated_lessons::load_provenance(
        &pool,
        token,
        &program.public_id,
        &lesson.edition_id,
    )
    .await?;
    let new_revision_href = lesson.revision.checked_add(1).map(|_| {
        format!(
            "{}/lessons/new?from={}",
            studio_path(lang, &program),
            lesson.edition_id
        )
    });
    Ok(render(
        lang,
        Page::PreviewLesson(LessonPreview {
            program,
            lesson,
            body,
            sources,
            provenance,
            new_revision_href,
            saved: query.saved,
        }),
    ))
}
