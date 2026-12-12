//! Review after a graded Kubernetes mock exam (ADR 0023): each task's
//! solution and lesson, the learner's attempts at the same exam, and command
//! review cards made from the checks the learner missed.

use super::{authoring, catalog_admin, editorial, locale, notebook, practical_examination};
use axum::{
    Form, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::post,
};
use learning_domain::kubernetes_exam::{Exam, FailedCheck, WeightedCriterion, failed_checks};
use learning_domain::kubernetes_task::solution_script;
use learning_web::{
    Locale,
    practical_exam_tasks::{AttemptScore, ExamReview, LessonLink, review_card_text},
    practical_examination::PracticalExam,
};
use serde::Deserialize;
use sqlx::PgPool;
use std::collections::HashMap;

type Result<T> = std::result::Result<T, StatusCode>;

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route(
            "/{locale}/exams/practical/{attempt}/cards",
            post(create_cards),
        )
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

fn cards_csrf(token: &str, attempt: &str) -> String {
    notebook::form_key(token, &format!("practical-exam-cards/{attempt}"))
}

#[derive(Deserialize)]
struct Grade {
    criteria: Vec<WeightedCriterion>,
}

#[derive(Deserialize)]
struct Lesson {
    objective: String,
    edition: String,
    title: String,
}

#[derive(Deserialize)]
struct Review {
    status: String,
    exam: Option<Exam>,
    result: Option<Grade>,
    #[serde(default)]
    lessons: Vec<Lesson>,
    #[serde(default)]
    attempts: Vec<AttemptScore>,
    #[serde(default)]
    cards: u32,
}

struct Loaded {
    exam: Exam,
    failed: Vec<FailedCheck>,
    lessons: HashMap<String, LessonLink>,
    attempts: Vec<AttemptScore>,
    cards: u32,
}

/// `None` when the attempt is not a graded mock exam the learner can review.
async fn load(pool: &PgPool, token: &str, lang: Locale, attempt: &str) -> Result<Option<Loaded>> {
    let raw: String =
        sqlx::query_scalar("SELECT examination.practical_exam_review($1,$2::uuid,$3)::text")
            .bind(token)
            .bind(attempt)
            .bind(lang.code())
            .fetch_one(pool)
            .await
            .map_err(catalog_admin::database_error)?;
    let review: Review = serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    match review.status.as_str() {
        "ok" => {}
        "closed" | "not_found" => return Ok(None),
        "restricted" => return Err(StatusCode::FORBIDDEN),
        _ => return Err(StatusCode::UNAUTHORIZED),
    }
    let (Some(exam), Some(grade)) = (review.exam, review.result) else {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    };
    let failed = failed_checks(&exam, &grade.criteria);
    let lessons = review
        .lessons
        .into_iter()
        .map(|lesson| {
            (
                lesson.objective,
                LessonLink {
                    edition: lesson.edition,
                    title: lesson.title,
                },
            )
        })
        .collect();
    Ok(Some(Loaded {
        exam,
        failed,
        lessons,
        attempts: review.attempts,
        cards: review.cards,
    }))
}

/// Add solutions, lessons and the review section to a graded mock exam.
pub(super) async fn decorate(
    pool: &PgPool,
    token: &str,
    lang: Locale,
    page: &mut PracticalExam,
) -> Result<()> {
    if page.result.is_none() || page.tasks.is_empty() {
        return Ok(());
    }
    let Some(loaded) = load(pool, token, lang, &page.id).await? else {
        return Ok(());
    };
    for task in &mut page.tasks {
        if let Some(item) = loaded
            .exam
            .tasks
            .iter()
            .find(|item| item.task.id == task.id)
        {
            task.solution = Some(solution_script(&item.task.solution));
            task.lesson = loaded.lessons.get(&item.task.objective).cloned();
        }
    }
    let missed = loaded
        .failed
        .iter()
        .filter(|check| loaded.lessons.contains_key(&check.objective))
        .count();
    // The program's pass mark, through the same overview as the exam list.
    let passing: Option<i32> = sqlx::query_scalar(
        "SELECT passing_percent FROM examination.my_exam_overview($1,$2) WHERE attempt_id::text=$3",
    )
    .bind(token)
    .bind(lang.code())
    .bind(&page.id)
    .fetch_optional(pool)
    .await
    .ok()
    .flatten()
    .flatten();
    page.review = Some(ExamReview {
        attempts: loaded.attempts,
        missed: u32::try_from(missed).unwrap_or(u32::MAX),
        cards: loaded.cards,
        csrf: cards_csrf(token, &page.id),
        passing: passing.and_then(|passing| u8::try_from(passing).ok()),
    });
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CardsForm {
    csrf: String,
}

async fn create_cards(
    State(pool): State<PgPool>,
    Path((code, attempt)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<CardsForm>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = super::session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let attempt = editorial::canonical_id(&attempt)?;
    authoring::validate_form_key(&form.csrf, &cards_csrf(token, &attempt))?;
    let loaded = load(&pool, token, lang, &attempt)
        .await?
        .ok_or(StatusCode::NOT_FOUND)?;
    let cards = loaded
        .failed
        .iter()
        .filter_map(|check| {
            let lesson = loaded.lessons.get(&check.objective)?;
            let (question, answer) = review_card_text(lang, check);
            Some(serde_json::json!({
                "task": check.task, "check": check.check, "edition": lesson.edition,
                "question": question, "answer": answer,
            }))
        })
        .collect::<Vec<_>>();
    if cards.is_empty() {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let raw: String = sqlx::query_scalar(
        "SELECT examination.create_practical_review_cards($1,$2::uuid,$3::jsonb)::text",
    )
    .bind(token)
    .bind(&attempt)
    .bind(serde_json::Value::Array(cards).to_string())
    .fetch_one(&pool)
    .await
    .map_err(catalog_admin::database_error)?;
    let created: serde_json::Value =
        serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    match created["status"].as_str() {
        Some("created") => Ok(Redirect::to(&format!(
            "{}#exam-review-title",
            practical_examination::path(lang, &attempt)
        ))
        .into_response()),
        Some("restricted") => Err(StatusCode::FORBIDDEN),
        Some("not_found" | "closed") => Err(StatusCode::NOT_FOUND),
        Some("invalid") => Err(StatusCode::UNPROCESSABLE_ENTITY),
        _ => Err(StatusCode::UNAUTHORIZED),
    }
}
