use super::{authoring, catalog_admin, editorial, locale, render, session_token};
use axum::{
    Form, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use learning_domain::{
    assessment::{
        SingleChoiceEvaluator, SingleChoiceGrading, SingleChoiceOption, SingleChoicePrompt,
    },
    authoring::is_https_reference,
};
use learning_web::{
    Locale, Page,
    question_studio::{
        Bank, QuestionDetail, QuestionError, QuestionForm, QuestionInput, QuestionMaterial,
        QuestionRow, ReviewDecision, ReviewEntry, ReviewProgram, ReviewQueue,
    },
};
use serde::Deserialize;
use sqlx::{PgPool, Row, postgres::PgRow};
use std::collections::HashMap;

type Result<T> = std::result::Result<T, StatusCode>;
const CHOICES: usize = 6;

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/admin/programs/{program}/questions", get(bank))
        .route(
            "/{locale}/admin/programs/{program}/questions/new",
            get(open_form).post(save_draft),
        )
        .route(
            "/{locale}/admin/programs/{program}/questions/{item}",
            get(author_detail),
        )
        .route("/{locale}/review/questions", get(review_queue))
        .route(
            "/{locale}/review/programs/{program}/questions/{item}",
            get(review_detail).post(approve),
        )
        .layer(DefaultBodyLimit::max(512 * 1024))
        .layer(axum::middleware::map_response(|response: Response| async {
            super::notebook::private(response)
        }))
}

fn author_path(lang: Locale, program: &str) -> String {
    format!("/{}/admin/programs/{program}/questions", lang.code())
}

fn review_path(lang: Locale, program: &str, item: &str) -> String {
    format!(
        "/{}/review/programs/{program}/questions/{item}",
        lang.code()
    )
}

fn summary(row: &PgRow, approved: bool) -> QuestionRow {
    QuestionRow {
        item_uuid: row.get("item_uuid"),
        curriculum: row.get("curriculum_version"),
        objective: row.get("objective_id"),
        item_id: row.get("item_id"),
        revision: row.get("revision"),
        language: row.get("locale"),
        stem: row.get("stem"),
        approved,
    }
}

fn private_material(row: &PgRow) -> Result<QuestionMaterial> {
    serde_json::from_str(row.get("material")).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)
}

async fn bank(
    State(pool): State<PgPool>,
    Path((lang, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&lang)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = authoring::program(&pool, token, &id).await?;
    let (curricula, rows) = tokio::try_join!(
        sqlx::query_scalar::<_,String>("SELECT version FROM curriculum.author_curricula($1,$2::uuid)")
            .bind(token).bind(&program.public_id).fetch_all(&pool),
        sqlx::query("SELECT item_uuid::text,curriculum_version,objective_id,item_id,revision,locale,left(stem,240) AS stem,approved FROM assessment.author_questions($1,$2::uuid)")
            .bind(token).bind(&program.public_id).fetch_all(&pool),
    ).map_err(catalog_admin::database_error)?;
    let base = author_path(lang, &program.public_id);
    let curricula = curricula
        .into_iter()
        .map(|version| {
            let url = format!(
                "{base}/new?curriculum={}",
                authoring::encode_query(&version)
            );
            (version, url)
        })
        .collect();
    let questions = rows
        .iter()
        .map(|row| summary(row, row.get("approved")))
        .collect();
    Ok(render(
        lang,
        Page::QuestionBank(Bank {
            program,
            curricula,
            questions,
        }),
    ))
}

async fn authored(
    pool: &PgPool,
    token: &str,
    program: &str,
    item: &str,
) -> Result<(QuestionRow, QuestionMaterial)> {
    let row = sqlx::query("SELECT item_uuid::text,curriculum_version,objective_id,item_id,revision,locale,stem,approved,material::text FROM assessment.author_question($1,$2::uuid,$3::uuid)")
        .bind(token).bind(program).bind(item).fetch_optional(pool).await
        .map_err(catalog_admin::database_error)?.ok_or(StatusCode::NOT_FOUND)?;
    Ok((summary(&row, row.get("approved")), private_material(&row)?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FormTarget {
    curriculum: Option<String>,
    from: Option<String>,
}

fn fill_option_slots(options: &mut Vec<SingleChoiceOption>) {
    let mut suffix = 1;
    while options.len() < CHOICES {
        let id = format!("choice-{suffix}");
        suffix += 1;
        if options.iter().all(|option| option.id != id) {
            options.push(SingleChoiceOption {
                id,
                text: String::new(),
            });
        }
    }
}

async fn open_form(
    State(pool): State<PgPool>,
    Path((lang, id)): Path<(String, String)>,
    Query(target): Query<FormTarget>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&lang)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = authoring::program(&pool, token, &id).await?;
    let (curriculum, language_query, mut draft) = match (target.curriculum, target.from) {
        (Some(curriculum), None) => {
            let query = format!("?curriculum={}", authoring::encode_query(&curriculum));
            (
                curriculum,
                query,
                QuestionInput {
                    objective: String::new(),
                    item_id: String::new(),
                    revision: 1,
                    language: lang.code().to_owned(),
                    stem: String::new(),
                    options: vec![],
                    correct_index: String::new(),
                    correct_feedback: String::new(),
                    incorrect_feedback: String::new(),
                    references: String::new(),
                },
            )
        }
        (None, Some(item)) => {
            let item = editorial::canonical_id(&item)?;
            let (question, material) = authored(&pool, token, &program.public_id, &item).await?;
            let correct_index = material
                .options
                .iter()
                .position(|option| option.id == material.correct_option_id)
                .ok_or(StatusCode::SERVICE_UNAVAILABLE)?
                .to_string();
            (
                question.curriculum,
                format!("?from={item}"),
                QuestionInput {
                    objective: question.objective,
                    item_id: question.item_id,
                    revision: question
                        .revision
                        .checked_add(1)
                        .ok_or(StatusCode::CONFLICT)?,
                    language: question.language,
                    stem: material.stem,
                    options: material.options,
                    correct_index,
                    correct_feedback: material.correct_feedback,
                    incorrect_feedback: material.incorrect_feedback,
                    references: material.references.join("\n"),
                },
            )
        }
        _ => return Err(StatusCode::BAD_REQUEST),
    };
    fill_option_slots(&mut draft.options);
    let objectives = authoring::objectives(&pool, token, &program, &curriculum).await?;
    let csrf = authoring::form_key(token, "question-draft", &program.public_id, &curriculum);
    Ok(render(
        lang,
        Page::QuestionForm(Box::new(QuestionForm {
            program,
            curriculum,
            language_query,
            objectives,
            draft,
            csrf,
            error: None,
        })),
    ))
}

fn field(fields: &mut HashMap<String, String>, name: &str) -> String {
    fields.remove(name).unwrap_or_default().replace('\0', "")
}

fn draft_payload(draft: &QuestionInput) -> Option<serde_json::Value> {
    let selected = draft.correct_index.parse::<usize>().ok()?;
    let correct_id = &draft.options.get(selected)?.id;
    let options = draft
        .options
        .iter()
        .filter(|option| !option.text.trim().is_empty())
        .map(|option| SingleChoiceOption {
            id: option.id.clone(),
            text: option.text.trim().to_owned(),
        })
        .collect();
    let prompt = SingleChoicePrompt {
        id: draft.item_id.trim().to_owned(),
        stem: draft.stem.trim().to_owned(),
        options,
    };
    let grading = SingleChoiceGrading::new(
        correct_id,
        draft.correct_feedback.trim(),
        draft.incorrect_feedback.trim(),
    )
    .ok()?;
    let references: Vec<&str> = draft
        .references
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if draft.revision < 1
        || Locale::parse(&draft.language).is_none()
        || references.is_empty()
        || references.len() > 32
        || references
            .iter()
            .any(|reference| reference.len() > 2048 || !is_https_reference(reference))
    {
        return None;
    }
    let evaluator = SingleChoiceEvaluator::new(prompt, grading.clone()).ok()?;
    let key = grading.import_material();
    Some(
        serde_json::json!({ "stem": evaluator.prompt().stem, "options": evaluator.prompt().options,
        "references":references, "correct_option_id":key.correct_option_id,
        "correct_feedback":key.correct_feedback, "incorrect_feedback":key.incorrect_feedback }),
    )
}

async fn save_draft(
    State(pool): State<PgPool>,
    Path((lang, id)): Path<(String, String)>,
    headers: HeaderMap,
    Form(mut fields): Form<HashMap<String, String>>,
) -> Result<Response> {
    let lang = locale(&lang)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = authoring::program(&pool, token, &id).await?;
    let contains_nul = fields.values().any(|value| value.contains('\0'));
    let curriculum = field(&mut fields, "curriculum");
    let csrf = authoring::form_key(token, "question-draft", &program.public_id, &curriculum);
    authoring::validate_form_key(&field(&mut fields, "csrf"), &csrf)?;
    let objectives = authoring::objectives(&pool, token, &program, &curriculum).await?;
    let options = (0..CHOICES)
        .map(|index| SingleChoiceOption {
            id: field(&mut fields, &format!("option_id_{index}")),
            text: field(&mut fields, &format!("option_{index}")),
        })
        .collect();
    let draft = QuestionInput {
        objective: field(&mut fields, "objective"),
        item_id: field(&mut fields, "item_id"),
        revision: field(&mut fields, "revision").parse().unwrap_or(0),
        language: field(&mut fields, "language"),
        stem: field(&mut fields, "stem"),
        options,
        correct_index: field(&mut fields, "correct_index"),
        correct_feedback: field(&mut fields, "correct_feedback"),
        incorrect_feedback: field(&mut fields, "incorrect_feedback"),
        references: field(&mut fields, "references"),
    };
    let (status, item): (String, Option<String>) = if !contains_nul
        && fields.is_empty()
        && objectives
            .iter()
            .any(|objective| objective.objective == draft.objective)
        && let Some(material) = draft_payload(&draft)
    {
        sqlx::query_as("SELECT status,item_uuid::text FROM assessment.author_store_question($1,$2::uuid,$3,$4,$5,$6,$7,$8::jsonb)")
            .bind(token).bind(&program.public_id).bind(&curriculum).bind(&draft.objective).bind(draft.item_id.trim())
            .bind(draft.revision).bind(&draft.language).bind(material.to_string()).fetch_one(&pool).await
            .map_err(catalog_admin::database_error)?
    } else {
        ("invalid".to_owned(), None)
    };
    let (status, error) = match status.as_str() {
        "created" | "replayed" => {
            let item = item.ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
            return Ok(Redirect::to(&format!(
                "{}/{item}?saved=true",
                author_path(lang, &program.public_id)
            ))
            .into_response());
        }
        "invalid" => (StatusCode::UNPROCESSABLE_ENTITY, QuestionError::Invalid),
        "conflict" => (StatusCode::CONFLICT, QuestionError::Conflict),
        "unauthenticated" => return Err(StatusCode::UNAUTHORIZED),
        "forbidden" => return Err(StatusCode::FORBIDDEN),
        "not_found" => return Err(StatusCode::NOT_FOUND),
        _ => return Err(StatusCode::INTERNAL_SERVER_ERROR),
    };
    let language_query = format!("?curriculum={}", authoring::encode_query(&curriculum));
    let form = QuestionForm {
        program,
        curriculum,
        language_query,
        objectives,
        draft,
        csrf,
        error: Some(error),
    };
    Ok((status, render(lang, Page::QuestionForm(Box::new(form)))).into_response())
}

async fn author_detail(
    State(pool): State<PgPool>,
    Path((lang, id, item)): Path<(String, String, String)>,
    Query(notice): Query<editorial::Notice>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&lang)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = authoring::program(&pool, token, &id).await?;
    let item = editorial::canonical_id(&item)?;
    let (question, material) = authored(&pool, token, &program.public_id, &item).await?;
    let new_revision_href = question
        .revision
        .checked_add(1)
        .map(|_| format!("{}/new?from={item}", author_path(lang, &program.public_id)));
    Ok(render(
        lang,
        Page::QuestionDetail(Box::new(QuestionDetail {
            program_uuid: program.public_id,
            program_name: program.name,
            question,
            material,
            new_revision_href,
            review: None,
            saved: notice.saved,
        })),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QueueQuery {
    program: Option<String>,
    page: Option<u32>,
}

async fn review_queue(
    State(pool): State<PgPool>,
    Path(lang): Path<String>,
    Query(query): Query<QueueQuery>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&lang)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    catalog_admin::require_session(&pool, token).await?;
    let program = query
        .program
        .filter(|value| !value.is_empty())
        .map(|value| editorial::canonical_id(&value))
        .transpose()?;
    let page = query.page.unwrap_or(1);
    if !(1..=10_000).contains(&page) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let programs = sqlx::query(
        "SELECT program_uuid::text,program_name,waiting FROM assessment.reviewer_question_programs($1)",
    )
    .bind(token)
    .fetch_all(&pool)
    .await
    .map_err(catalog_admin::database_error)?
    .iter()
    .map(|row| ReviewProgram {
        uuid: row.get("program_uuid"),
        name: row.get("program_name"),
        waiting: row.get("waiting"),
    })
    .collect();
    let rows=sqlx::query("SELECT program_uuid::text,program_name,item_uuid::text,curriculum_version,objective_id,item_id,revision,locale,left(stem,240) AS stem,matching FROM assessment.reviewer_question_page($1,$2::uuid,$3)")
        .bind(token).bind(&program).bind(page as i32).fetch_all(&pool).await.map_err(catalog_admin::database_error)?;
    let matching = rows.first().map_or(0, |row| row.get::<i64, _>("matching"));
    let entries = rows
        .iter()
        .map(|row| ReviewEntry {
            program_uuid: row.get("program_uuid"),
            program_name: row.get("program_name"),
            question: summary(row, false),
        })
        .collect();
    Ok(render(
        lang,
        Page::QuestionReviewQueue(ReviewQueue {
            entries,
            programs,
            program,
            page,
            matching,
        }),
    ))
}

async fn reviewed(pool: &PgPool, token: &str, program: &str, item: &str) -> Result<QuestionDetail> {
    let row=sqlx::query("SELECT program_name,item_uuid::text,curriculum_version,objective_id,item_id,revision,locale,stem,material::text,digest,approval_rationale,own_draft FROM assessment.reviewer_question($1,$2::uuid,$3::uuid)")
        .bind(token).bind(program).bind(item).fetch_optional(pool).await.map_err(catalog_admin::database_error)?.ok_or(StatusCode::NOT_FOUND)?;
    let approval: Option<String> = row.get("approval_rationale");
    let csrf = authoring::form_key(token, "question-review", program, item);
    let question = summary(&row, approval.is_some());
    Ok(QuestionDetail {
        program_uuid: program.to_owned(),
        program_name: row.get("program_name"),
        question,
        material: private_material(&row)?,
        new_revision_href: None,
        saved: false,
        review: Some(ReviewDecision {
            digest: row.get("digest"),
            csrf,
            rationale: String::new(),
            approval,
            own_draft: row.get("own_draft"),
            error: None,
        }),
    })
}

async fn review_detail(
    State(pool): State<PgPool>,
    Path((lang, program, item)): Path<(String, String, String)>,
    Query(notice): Query<editorial::Notice>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&lang)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    catalog_admin::require_session(&pool, token).await?;
    let mut detail = reviewed(
        &pool,
        token,
        &editorial::canonical_id(&program)?,
        &editorial::canonical_id(&item)?,
    )
    .await?;
    detail.saved = notice.saved && detail.question.approved;
    Ok(render(lang, Page::QuestionDetail(Box::new(detail))))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Approval {
    csrf: String,
    digest: String,
    rationale: String,
}

async fn approve(
    State(pool): State<PgPool>,
    Path((lang, program, item)): Path<(String, String, String)>,
    headers: HeaderMap,
    Form(approval): Form<Approval>,
) -> Result<Response> {
    let lang = locale(&lang)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let program = editorial::canonical_id(&program)?;
    let item = editorial::canonical_id(&item)?;
    authoring::validate_form_key(
        &approval.csrf,
        &authoring::form_key(token, "question-review", &program, &item),
    )?;
    let status: String = if editorial::valid_rationale(&approval.rationale)
        && approval.digest.len() == 64
        && approval.digest.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        sqlx::query_scalar("SELECT assessment.approve_browser_question($1,$2::uuid,$3::uuid,$4,$5)")
            .bind(token)
            .bind(&program)
            .bind(&item)
            .bind(&approval.digest)
            .bind(approval.rationale.trim())
            .fetch_one(&pool)
            .await
            .map_err(catalog_admin::database_error)?
    } else {
        "invalid".to_owned()
    };
    if matches!(status.as_str(), "created" | "replayed") {
        return Ok(Redirect::to(&format!(
            "{}?saved=true",
            review_path(lang, &program, &item)
        ))
        .into_response());
    }
    let (status, error) = editorial::error_status(&status)?;
    let mut detail = reviewed(&pool, token, &program, &item).await?;
    let decision = detail
        .review
        .as_mut()
        .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
    decision.rationale = approval.rationale.replace('\0', "");
    decision.error = Some(error);
    Ok((status, render(lang, Page::QuestionDetail(Box::new(detail)))).into_response())
}
