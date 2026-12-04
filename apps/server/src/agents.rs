//! The AI agents page (ADR 0022). `workspace.agents_overview` gathers the
//! learner's evidence; `learning_domain::coach` turns it into suggestions
//! and profile facts. Applying a suggestion records the decision and opens
//! its remedy, recomputed from current evidence rather than taken from the
//! form.

use super::{authoring, catalog_admin, locale, notebook, render, session_token};
use axum::{
    Form, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use learning_domain::coach::{
    Band, Fact, Insight, Remedy, TopicMistakes, hours_fact, images_fact, session_fact,
    topic_insights,
};
use learning_web::{
    Locale, Page,
    agents_page::{Activity, AgentsPage, CoachInsight, Drafts, PlanFocus, ProfileFact},
};
use serde::Deserialize;
use sqlx::PgPool;
use uuid::Uuid;

type Result<T> = std::result::Result<T, StatusCode>;

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/agents", get(open))
        .route("/{locale}/agents/coach/insights", post(decide))
        .route("/{locale}/agents/coach/facts", post(hide_fact))
        .route("/{locale}/agents/coach/settings", post(settings))
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

fn csrf(token: &str) -> String {
    notebook::form_key(token, "agents")
}

fn status_error(status: &str) -> StatusCode {
    match status {
        "restricted" => StatusCode::FORBIDDEN,
        "invalid" => StatusCode::UNPROCESSABLE_ENTITY,
        "not_found" => StatusCode::NOT_FOUND,
        _ => StatusCode::UNAUTHORIZED,
    }
}

#[derive(Deserialize, Default)]
struct Hour {
    from: u8,
    reviews: u32,
    recalled: u32,
}

#[derive(Deserialize, Default)]
struct Evidence {
    #[serde(default)]
    mistakes: Vec<TopicMistakes>,
    #[serde(default)]
    early: Band,
    #[serde(default)]
    late: Band,
    #[serde(default)]
    hours: Vec<Hour>,
    #[serde(default)]
    image: Band,
    #[serde(default)]
    text: Band,
}

#[derive(Deserialize)]
struct Decision {
    key: String,
    decision: String,
}

#[derive(Deserialize)]
struct Overview {
    status: String,
    #[serde(default)]
    coach_enabled: bool,
    #[serde(default)]
    time_zone: String,
    #[serde(default)]
    evidence: Evidence,
    #[serde(default)]
    decisions: Vec<Decision>,
    #[serde(default)]
    hidden_facts: Vec<String>,
    #[serde(default)]
    drafts: Drafts,
    plan: Option<PlanFocus>,
    weekly_hours: Option<u32>,
    #[serde(default)]
    activity: Vec<Activity>,
}

async fn overview(pool: &PgPool, token: &str, lang: Locale) -> Result<Overview> {
    let raw: String = sqlx::query_scalar("SELECT workspace.agents_overview($1,$2)::text")
        .bind(token)
        .bind(lang.code())
        .fetch_one(pool)
        .await
        .map_err(catalog_admin::database_error)?;
    let overview: Overview =
        serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if overview.status != "ok" {
        return Err(status_error(&overview.status));
    }
    Ok(overview)
}

/// Current suggestions without the ones the learner dismissed recently.
fn insights(overview: &Overview) -> Vec<CoachInsight> {
    topic_insights(overview.evidence.mistakes.clone())
        .into_iter()
        .filter_map(|insight| {
            let decision = overview
                .decisions
                .iter()
                .find(|decision| decision.key == insight.key)
                .map(|decision| decision.decision.as_str());
            match decision {
                Some("dismissed") => None,
                applied => Some(CoachInsight {
                    applied: applied == Some("applied"),
                    insight,
                }),
            }
        })
        .collect()
}

fn facts(overview: &Overview) -> Vec<ProfileFact> {
    let evidence = &overview.evidence;
    let windows = evidence
        .hours
        .iter()
        .map(|hour| {
            (
                hour.from,
                Band {
                    reviews: hour.reviews,
                    recalled: hour.recalled,
                },
            )
        })
        .collect::<Vec<_>>();
    [
        session_fact(evidence.early, evidence.late),
        hours_fact(&windows),
        images_fact(evidence.image, evidence.text),
    ]
    .into_iter()
    .flatten()
    .map(|fact: Fact| ProfileFact {
        hidden: overview
            .hidden_facts
            .iter()
            .any(|hidden| hidden == fact.key()),
        fact,
    })
    .collect()
}

async fn open(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let overview = overview(&pool, token, lang).await?;
    let page = AgentsPage {
        coach_enabled: overview.coach_enabled,
        insights: insights(&overview),
        facts: facts(&overview),
        time_zone: overview.time_zone,
        drafts: overview.drafts,
        plan: overview.plan,
        weekly_hours: overview.weekly_hours,
        activity: overview.activity,
        csrf: csrf(token),
    };
    Ok(render(lang, Page::Agents(Box::new(page))))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DecisionForm {
    csrf: String,
    key: String,
    decision: String,
}

async fn decide(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
    Form(form): Form<DecisionForm>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    authoring::validate_form_key(&form.csrf, &csrf(token))?;
    let current = overview(&pool, token, lang).await?;
    let insight: Insight = topic_insights(current.evidence.mistakes)
        .into_iter()
        .find(|insight| insight.key == form.key)
        .ok_or(StatusCode::NOT_FOUND)?;
    let status: String = sqlx::query_scalar("SELECT workspace.decide_coach_insight($1,$2,$3)")
        .bind(token)
        .bind(&insight.key)
        .bind(&form.decision)
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?;
    if status != "recorded" {
        return Err(status_error(&status));
    }
    if form.decision == "dismissed" {
        return Ok(Redirect::to(&format!("/{code}/agents#coach")).into_response());
    }
    match insight.remedy {
        Remedy::Lesson { edition } => {
            Ok(Redirect::to(&format!("/{code}/lessons/{edition}")).into_response())
        }
        Remedy::Notebook => {
            let topic = insight.topic;
            let raw: String = sqlx::query_scalar(
                "SELECT assessment.create_question_notebook($1,$2::uuid,$3::uuid,$4,$5,NULL,$6,false,10)::text",
            )
            .bind(token)
            .bind(Uuid::new_v4().to_string())
            .bind(&topic.program)
            .bind(&topic.version)
            .bind(lang.code())
            .bind(&topic.objective)
            .fetch_one(&pool)
            .await
            .map_err(catalog_admin::database_error)?;
            let created: serde_json::Value =
                serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
            match (created["status"].as_str(), created["notebook"].as_str()) {
                (Some("created"), Some(notebook)) => {
                    Ok(Redirect::to(&format!("/{code}/questions/{notebook}")).into_response())
                }
                (Some(status), _) => Err(status_error(status)),
                _ => Err(StatusCode::SERVICE_UNAVAILABLE),
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FactForm {
    csrf: String,
    fact: String,
    hidden: String,
}

async fn hide_fact(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
    Form(form): Form<FactForm>,
) -> Result<Response> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    authoring::validate_form_key(&form.csrf, &csrf(token))?;
    let hidden = match form.hidden.as_str() {
        "1" => true,
        "0" => false,
        _ => return Err(StatusCode::UNPROCESSABLE_ENTITY),
    };
    let status: String = sqlx::query_scalar("SELECT workspace.set_coach_fact_hidden($1,$2,$3)")
        .bind(token)
        .bind(&form.fact)
        .bind(hidden)
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?;
    if status != "recorded" {
        return Err(status_error(&status));
    }
    Ok(Redirect::to(&format!("/{code}/agents")).into_response())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsForm {
    csrf: String,
    enabled: String,
}

async fn settings(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
    Form(form): Form<SettingsForm>,
) -> Result<Response> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    authoring::validate_form_key(&form.csrf, &csrf(token))?;
    let enabled = match form.enabled.as_str() {
        "1" => true,
        "0" => false,
        _ => return Err(StatusCode::UNPROCESSABLE_ENTITY),
    };
    let status: String = sqlx::query_scalar("SELECT workspace.set_coach_enabled($1,$2)")
        .bind(token)
        .bind(enabled)
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?;
    if status != "recorded" {
        return Err(status_error(&status));
    }
    Ok(Redirect::to(&format!("/{code}/agents")).into_response())
}
