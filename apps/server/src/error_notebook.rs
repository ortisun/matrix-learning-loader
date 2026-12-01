use super::{authoring, catalog_admin, editorial, locale, memory, notebook, render, session_token};
use axum::{
    Form, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use learning_domain::practical::practical_assessment;
use learning_web::{
    Locale, Page,
    error_notebook::{
        MistakeCardDraft, MistakeDetail, MistakeDraft, MistakeIndex, MistakeNotice, MistakeSummary,
    },
};
use serde::Deserialize;
use sqlx::{PgPool, Row};

type Result<T> = std::result::Result<T, StatusCode>;
const PAGE_SIZE: usize = 30;

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/mistakes", get(index))
        .route("/{locale}/mistakes/{id}", get(open).post(save))
        .route(
            "/{locale}/mistakes/{id}/cards/new",
            get(draft_card)
                .post(create_card)
                .layer(DefaultBodyLimit::max(512 * 1024)),
        )
        .route(
            "/{locale}/mistakes/{kind}/{attempt}/{ordinal}",
            post(capture),
        )
        .layer(DefaultBodyLimit::max(64 * 1024))
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

pub(super) fn capture_csrf(token: &str, kind: &str, attempt: &str, ordinal: i32) -> String {
    notebook::form_key(
        token,
        &format!("mistake-capture/{kind}/{attempt}/{ordinal}"),
    )
}

fn update_csrf(token: &str, id: &str) -> String {
    notebook::form_key(token, &format!("mistake-update/{id}"))
}

fn entry_path(lang: Locale, id: &str) -> String {
    format!("/{}/mistakes/{id}", lang.code())
}

fn card_csrf(token: &str, entry_id: &str, card_id: &str) -> String {
    notebook::form_key(token, &format!("mistake-card/{entry_id}/{card_id}"))
}

#[derive(Deserialize)]
struct Filters {
    before: Option<String>,
}

async fn index(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    Query(filters): Query<Filters>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let before = filters
        .before
        .as_deref()
        .map(editorial::canonical_id)
        .transpose()?;
    let rows = sqlx::query(
        "SELECT entry_id::text,source_kind,question,category,
                to_char(saved_at AT TIME ZONE 'UTC','YYYY-MM-DD') AS saved_date
           FROM workspace.list_mistakes($1,$2::uuid)",
    )
    .bind(token)
    .bind(before)
    .fetch_all(&pool)
    .await
    .map_err(catalog_admin::database_error)?;
    let has_more = rows.len() > PAGE_SIZE;
    let entries: Vec<_> = rows
        .into_iter()
        .take(PAGE_SIZE)
        .map(|row| MistakeSummary {
            id: row.get("entry_id"),
            source_kind: row.get("source_kind"),
            question: row.get("question"),
            category: row.get("category"),
            saved_at: row.get("saved_date"),
        })
        .collect();
    let next = entries
        .last()
        .filter(|_| has_more)
        .map(|entry| entry.id.clone());
    Ok(render(
        lang,
        Page::MistakeIndex(MistakeIndex { entries, next }),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CaptureForm {
    csrf: String,
}

async fn capture(
    State(pool): State<PgPool>,
    Path((code, kind, attempt, ordinal)): Path<(String, String, String, i32)>,
    headers: HeaderMap,
    Form(form): Form<CaptureForm>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let attempt = editorial::canonical_id(&attempt)?;
    if !matches!(kind.as_str(), "practice" | "exam" | "lab")
        || !(1..=50).contains(&ordinal)
        || (kind == "lab" && ordinal != 1)
    {
        return Err(StatusCode::NOT_FOUND);
    }
    authoring::validate_form_key(&form.csrf, &capture_csrf(token, &kind, &attempt, ordinal))?;
    let capture = if kind == "lab" {
        sqlx::query_as(
            "SELECT status,entry_id::text FROM workspace.capture_lab_mistake($1,$2::uuid)",
        )
        .bind(token)
        .bind(attempt)
    } else {
        sqlx::query_as(
            "SELECT status,entry_id::text FROM workspace.capture_mistake($1,$2,$3::uuid,$4)",
        )
        .bind(token)
        .bind(kind)
        .bind(attempt)
        .bind(ordinal)
    };
    let (status, entry): (String, Option<String>) = capture
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?;
    match status.as_str() {
        "created" | "replayed" => {
            let entry = entry.ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
            Ok(Redirect::to(&entry_path(lang, &entry)).into_response())
        }
        "not_found" => Err(StatusCode::NOT_FOUND),
        "invalid" => Err(StatusCode::UNPROCESSABLE_ENTITY),
        "unauthenticated" => Err(StatusCode::UNAUTHORIZED),
        "restricted" => Err(StatusCode::LOCKED),
        _ => Err(StatusCode::SERVICE_UNAVAILABLE),
    }
}

async fn detail(pool: &PgPool, token: &str, id: &str) -> Result<MistakeDetail> {
    let row = sqlx::query(
        "SELECT entry_id::text,source_kind,source_attempt::text,source_ordinal,source_locale,question,
                selected_answer,correct_answer,coalesce(feedback,'') AS feedback,source_urls,
                program_id,curriculum_version,coalesce(objective_id,'') AS objective_id,item_id,item_revision,
                category,note,revision,practical_result::text,
                to_char(saved_at AT TIME ZONE 'UTC','YYYY-MM-DD') AS saved_date,
                to_char(evidence_at AT TIME ZONE 'UTC','YYYY-MM-DD') AS evidence_date
           FROM workspace.read_mistake_with_practical($1,$2::uuid)",
    )
    .bind(token)
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(catalog_admin::database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    let practical = row
        .get::<Option<&str>, _>("practical_result")
        .map(practical_assessment)
        .transpose()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    Ok(MistakeDetail {
        id: row.get("entry_id"),
        source_kind: row.get("source_kind"),
        source_attempt: row.get("source_attempt"),
        source_ordinal: row.get("source_ordinal"),
        source_locale: row.get("source_locale"),
        question: row.get("question"),
        selected_answer: row.get("selected_answer"),
        correct_answer: row.get("correct_answer"),
        feedback: row.get("feedback"),
        source_urls: row.get("source_urls"),
        program_id: row.get("program_id"),
        curriculum_version: row.get("curriculum_version"),
        objective_id: row.get("objective_id"),
        item_id: row.get("item_id"),
        item_revision: row.get("item_revision"),
        category: row.get("category"),
        note: row.get("note"),
        revision: row.get("revision"),
        saved_at: row.get("saved_date"),
        evidence_at: row.get("evidence_date"),
        csrf: update_csrf(token, id),
        notice: None,
        draft: None,
        practical,
    })
}

#[derive(Deserialize)]
struct EntryNavigation {
    #[serde(default)]
    saved: bool,
}

async fn open(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    Query(navigation): Query<EntryNavigation>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let id = editorial::canonical_id(&id)?;
    let mut detail = detail(&pool, token, &id).await?;
    detail.notice = navigation.saved.then_some(MistakeNotice::Saved);
    Ok(render(lang, Page::MistakeDetail(Box::new(detail))))
}

async fn draft_card(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let id = editorial::canonical_id(&id)?;
    let source = detail(&pool, token, &id).await?;
    let card_id: String = sqlx::query_scalar("SELECT gen_random_uuid()::text")
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?;
    let practical = source.practical.is_some();
    let (question, answer) = if practical {
        (String::new(), String::new())
    } else {
        let answer = if source.feedback.is_empty() {
            source.correct_answer
        } else {
            format!("{}\n\n{}", source.correct_answer, source.feedback)
        };
        (source.question.clone(), answer)
    };
    Ok(render(
        lang,
        Page::MistakeCard(MistakeCardDraft {
            csrf: card_csrf(token, &id, &card_id),
            entry_id: id,
            card_id,
            title: source.question,
            question,
            answer,
            target: 90,
            practical,
            invalid: false,
        }),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MistakeCardForm {
    id: String,
    question: String,
    answer: String,
    target: i16,
    csrf: String,
}

async fn create_card(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<MistakeCardForm>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let id = editorial::canonical_id(&id)?;
    let card_id = editorial::canonical_id(&form.id)?;
    authoring::validate_form_key(&form.csrf, &card_csrf(token, &id, &card_id))?;
    let status = if memory::valid_card(&form.question, &form.answer, form.target) {
        sqlx::query_scalar::<_, String>(
            "SELECT memory.create_mistake_card($1,$2::uuid,$3::uuid,$4,$5,$6)",
        )
        .bind(token)
        .bind(&id)
        .bind(&card_id)
        .bind(&form.question)
        .bind(&form.answer)
        .bind(form.target)
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?
    } else {
        "invalid".to_owned()
    };
    match status.as_str() {
        "created" | "replayed" => {
            Ok(Redirect::to(&format!("/{}/reviews", lang.code())).into_response())
        }
        "invalid" => {
            let source = detail(&pool, token, &id).await?;
            Ok((
                StatusCode::UNPROCESSABLE_ENTITY,
                render(
                    lang,
                    Page::MistakeCard(MistakeCardDraft {
                        entry_id: id,
                        card_id,
                        title: source.question,
                        question: form.question,
                        answer: form.answer,
                        csrf: form.csrf,
                        target: form.target,
                        practical: source.practical.is_some(),
                        invalid: true,
                    }),
                ),
            )
                .into_response())
        }
        "conflict" => Err(StatusCode::CONFLICT),
        "not_found" => Err(StatusCode::NOT_FOUND),
        "unauthenticated" => Err(StatusCode::UNAUTHORIZED),
        "restricted" => Err(StatusCode::LOCKED),
        _ => Err(StatusCode::SERVICE_UNAVAILABLE),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateForm {
    revision: i32,
    category: String,
    note: String,
    csrf: String,
}

async fn save(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<UpdateForm>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let id = editorial::canonical_id(&id)?;
    authoring::validate_form_key(&form.csrf, &update_csrf(token, &id))?;
    let status = if form.note.contains('\0') || form.category.contains('\0') {
        "invalid".to_owned()
    } else {
        sqlx::query_scalar::<_, String>("SELECT workspace.save_mistake($1,$2::uuid,$3,$4,$5)")
            .bind(token)
            .bind(&id)
            .bind(form.revision)
            .bind(&form.category)
            .bind(&form.note)
            .fetch_one(&pool)
            .await
            .map_err(catalog_admin::database_error)?
    };
    let (code, notice) = match status.as_str() {
        "saved" | "replayed" => {
            return Ok(
                Redirect::to(&format!("{}?saved=true", entry_path(lang, &id))).into_response(),
            );
        }
        "stale" => (StatusCode::CONFLICT, MistakeNotice::Stale),
        "invalid" => (StatusCode::UNPROCESSABLE_ENTITY, MistakeNotice::Invalid),
        "not_found" => return Err(StatusCode::NOT_FOUND),
        "unauthenticated" => return Err(StatusCode::UNAUTHORIZED),
        "restricted" => return Err(StatusCode::LOCKED),
        _ => return Err(StatusCode::SERVICE_UNAVAILABLE),
    };
    let mut detail = detail(&pool, token, &id).await?;
    detail.notice = Some(notice);
    detail.draft = Some(MistakeDraft {
        category: form.category,
        note: form.note,
    });
    Ok((code, render(lang, Page::MistakeDetail(Box::new(detail)))).into_response())
}
