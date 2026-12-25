use super::{
    authoring, catalog_admin, editorial, locale, memory, notebook, render, session_token,
    visual_cards,
};
use axum::{
    Form, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use learning_domain::planner::{UpcomingDayInput, daily_allocation, upcoming_allocation};
use learning_web::{
    Locale, Page, Recall,
    study_plan::{
        Activity, CalendarDraft, CalendarNotice, PlanData, PlanDraft, PlanNotice, PlannedReviews,
        StudyCalendar, StudyPlan, UpcomingDay, UpcomingPlan,
    },
};
use serde::Deserialize;
use sqlx::{PgPool, Postgres, Transaction};

type Result<T> = std::result::Result<T, StatusCode>;

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/study-plan", get(open).post(save))
        .route(
            "/{locale}/study-plan/calendar",
            get(open_calendar).post(save_calendar),
        )
        .route(
            "/{locale}/study-plan/{plan}/activity",
            post(complete_activity),
        )
        .route("/{locale}/study-plan/{plan}/reviews", get(reviews))
        .route("/{locale}/study-plan/{plan}/reviews/{card}", post(grade))
        .layer(DefaultBodyLimit::max(16 * 1024))
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

fn token(headers: &HeaderMap) -> Result<&str> {
    session_token(headers).ok_or(StatusCode::UNAUTHORIZED)
}

fn plan_csrf(token: &str, revision: i32, request_id: &str, calendar_revision: i32) -> String {
    let scope = format!("study-plan/{revision}/{request_id}");
    if calendar_revision == 0 {
        notebook::form_key(token, &scope)
    } else {
        notebook::form_key(token, &format!("{scope}/calendar/{calendar_revision}"))
    }
}

fn calendar_csrf(token: &str, revision: i32) -> String {
    notebook::form_key(token, &format!("study-calendar/{revision}"))
}

fn activity_csrf(token: &str, plan: &str, edition: &str) -> String {
    notebook::form_key(token, &format!("plan-activity/{plan}/{edition}"))
}

fn review_csrf(token: &str, plan: &str, card: &str, sequence: i32) -> String {
    notebook::form_key(token, &format!("plan-review/{plan}/{card}/{sequence}"))
}

#[derive(Deserialize)]
struct PlanPayload {
    #[serde(flatten)]
    data: PlanData,
    upcoming_inputs: Option<UpcomingInputs>,
}

#[derive(Deserialize)]
struct UpcomingInputs {
    days: Vec<ForecastDay>,
    activities: Vec<ForecastActivity>,
}

#[derive(Deserialize)]
struct ForecastDay {
    date: String,
    weekday: i32,
    minutes: i32,
    due_reviews: u64,
}

#[derive(Deserialize)]
struct ForecastActivity {
    edition_id: String,
    locale: String,
    title: String,
    reason: String,
    objective_id: String,
    source_id: Option<String>,
    source_locale: Option<String>,
}

impl UpcomingInputs {
    fn allocate(self) -> UpcomingPlan {
        let day_budgets: Vec<_> = self
            .days
            .iter()
            .map(|day| UpcomingDayInput {
                minutes: day.minutes,
                due_reviews: day.due_reviews,
            })
            .collect();
        let allocation = upcoming_allocation(&day_budgets, self.activities.len());
        let mut activities = self.activities.into_iter();
        let days = self
            .days
            .into_iter()
            .zip(allocation.days)
            .map(|(day, assigned)| UpcomingDay {
                date: day.date,
                weekday: day.weekday,
                minutes: day.minutes,
                reviews: assigned.reviews,
                activity: assigned
                    .activity_minutes
                    .and_then(|minutes| activities.next().map(|lesson| (minutes, lesson)))
                    .map(|(minutes, lesson)| Activity {
                        edition: lesson.edition_id,
                        locale: lesson.locale,
                        title: lesson.title,
                        minutes,
                        reason: lesson.reason,
                        objective: lesson.objective_id,
                        source_id: lesson.source_id,
                        source_locale: lesson.source_locale,
                        available: true,
                    }),
            })
            .collect();
        UpcomingPlan {
            days,
            review_backlog: allocation.review_backlog,
        }
    }
}

async fn screen(
    pool: &PgPool,
    token: &str,
    lang: Locale,
    notice: Option<PlanNotice>,
    draft: Option<PlanDraft>,
) -> Result<Response> {
    let (payload, request_id): (String, String) =
        sqlx::query_as("SELECT study_planner.read_daily_plan($1,$2)::text,gen_random_uuid()::text")
            .bind(token)
            .bind(lang.code())
            .fetch_one(pool)
            .await
            .map_err(catalog_admin::database_error)?;
    let PlanPayload {
        mut data,
        upcoming_inputs,
    } = serde_json::from_str(&payload).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    data.upcoming = upcoming_inputs.map(UpcomingInputs::allocate);
    let revision = data.preferences.as_ref().map_or(0, |pref| pref.revision);
    let notice = notice.filter(|notice| {
        !matches!(notice, PlanNotice::Saved | PlanNotice::ActivityCompleted) || data.plan.is_some()
    });
    let activity_csrf = data
        .plan
        .as_ref()
        .filter(|plan| plan.activity_completed_at.is_none() && plan.activity.available)
        .and_then(|plan| {
            let plan_id = editorial::canonical_id(&plan.id).ok()?;
            let edition = editorial::canonical_id(&plan.activity.edition).ok()?;
            Some(activity_csrf(token, &plan_id, &edition))
        });
    Ok(render(
        lang,
        Page::StudyPlan(Box::new(StudyPlan {
            csrf: plan_csrf(token, revision, &request_id, data.calendar.revision),
            activity_csrf,
            request_id,
            data,
            notice,
            draft,
        })),
    ))
}

#[derive(Deserialize)]
struct Navigation {
    #[serde(default)]
    saved: bool,
    #[serde(default)]
    completed: bool,
}

async fn open(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    Query(navigation): Query<Navigation>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = token(&headers)?;
    let notice = if navigation.completed {
        Some(PlanNotice::ActivityCompleted)
    } else {
        navigation.saved.then_some(PlanNotice::Saved)
    };
    screen(&pool, token, lang, notice, None).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScheduleForm {
    scope: String,
    minutes: i32,
    #[serde(default)]
    target_date: String,
    revision: i32,
    #[serde(default)]
    calendar_revision: i32,
    request_id: String,
    csrf: String,
}

async fn save(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
    Form(form): Form<ScheduleForm>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = token(&headers)?;
    let request_id = editorial::canonical_id(&form.request_id)?;
    authoring::validate_form_key(
        &form.csrf,
        &plan_csrf(token, form.revision, &request_id, form.calendar_revision),
    )?;
    let status = match (
        catalog_admin::curriculum_scope(Some(&form.scope)),
        daily_allocation(form.minutes),
    ) {
        (Ok(Some((program, version))), Some(allocation))
            if form.target_date.len() <= 10 && !form.target_date.contains('\0') =>
        {
            sqlx::query_scalar::<_, String>(
                "SELECT study_planner.save_calendar_plan($1,$2::uuid,$3,$4,$5,$6,$7::uuid,$8,$9,$10,$11)",
            )
            .bind(token)
            .bind(program.to_string())
            .bind(version)
            .bind(form.minutes)
            .bind(&form.target_date)
            .bind(form.revision)
            .bind(request_id)
            .bind(allocation.review_limit)
            .bind(allocation.activity_minutes)
            .bind(lang.code())
            .bind(form.calendar_revision)
            .fetch_one(&pool)
            .await
            .map_err(catalog_admin::database_error)?
        }
        _ => "invalid".into(),
    };
    let (status, notice) = match status.as_str() {
        "saved" | "replayed" => {
            return Ok(Redirect::to(&format!("/{code}/study-plan?saved=true")).into_response());
        }
        "conflict" => (StatusCode::CONFLICT, PlanNotice::Conflict),
        "invalid" => (StatusCode::UNPROCESSABLE_ENTITY, PlanNotice::Invalid),
        "budget_spent" => (StatusCode::UNPROCESSABLE_ENTITY, PlanNotice::BudgetSpent),
        "unavailable_day" => (StatusCode::UNPROCESSABLE_ENTITY, PlanNotice::UnavailableDay),
        "not_found" => return Err(StatusCode::NOT_FOUND),
        "unauthenticated" => return Err(StatusCode::UNAUTHORIZED),
        "restricted" => return Err(StatusCode::LOCKED),
        _ => return Err(StatusCode::SERVICE_UNAVAILABLE),
    };
    let draft = PlanDraft {
        scope: form.scope,
        minutes: form.minutes,
        target_date: form.target_date,
    };
    let response = screen(&pool, token, lang, Some(notice), Some(draft)).await?;
    Ok((status, response).into_response())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ActivityForm {
    edition: String,
    csrf: String,
}

async fn complete_activity(
    State(pool): State<PgPool>,
    Path((code, plan)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<ActivityForm>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = token(&headers)?;
    let plan = editorial::canonical_id(&plan)?;
    let edition = editorial::canonical_id(&form.edition)?;
    authoring::validate_form_key(&form.csrf, &activity_csrf(token, &plan, &edition))?;
    let status: String =
        sqlx::query_scalar("SELECT study_planner.complete_activity($1,$2::uuid,$3::uuid)")
            .bind(token)
            .bind(&plan)
            .bind(&edition)
            .fetch_one(&pool)
            .await
            .map_err(catalog_admin::database_error)?;
    match status.as_str() {
        "completed" | "replayed" => {
            Ok(Redirect::to(&format!("/{code}/study-plan?completed=true")).into_response())
        }
        "conflict" => {
            let response =
                screen(&pool, token, lang, Some(PlanNotice::ActivityConflict), None).await?;
            Ok((StatusCode::CONFLICT, response).into_response())
        }
        "invalid" => Err(StatusCode::UNPROCESSABLE_ENTITY),
        "not_found" => Err(StatusCode::NOT_FOUND),
        "unauthenticated" => Err(StatusCode::UNAUTHORIZED),
        "restricted" => Err(StatusCode::LOCKED),
        _ => Err(StatusCode::SERVICE_UNAVAILABLE),
    }
}

async fn calendar_screen(
    pool: &PgPool,
    token: &str,
    lang: Locale,
    notice: Option<CalendarNotice>,
    draft: Option<CalendarDraft>,
) -> Result<Response> {
    let payload: String = sqlx::query_scalar("SELECT study_planner.read_calendar($1)::text")
        .bind(token)
        .fetch_one(pool)
        .await
        .map_err(catalog_admin::database_error)?;
    let data: learning_web::study_plan::CalendarSettings =
        serde_json::from_str(&payload).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let notice =
        notice.filter(|notice| !matches!(notice, CalendarNotice::Saved) || data.revision > 0);
    Ok(render(
        lang,
        Page::StudyCalendar(Box::new(StudyCalendar {
            csrf: calendar_csrf(token, data.revision),
            data,
            notice,
            draft,
        })),
    ))
}

async fn open_calendar(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    Query(navigation): Query<Navigation>,
    headers: HeaderMap,
) -> Result<Response> {
    calendar_screen(
        &pool,
        token(&headers)?,
        locale(&code)?,
        navigation.saved.then_some(CalendarNotice::Saved),
        None,
    )
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CalendarForm {
    revision: i32,
    csrf: String,
    time_zone: String,
    mon: i32,
    tue: i32,
    wed: i32,
    thu: i32,
    fri: i32,
    sat: i32,
    sun: i32,
}

async fn save_calendar(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
    Form(form): Form<CalendarForm>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = token(&headers)?;
    authoring::validate_form_key(&form.csrf, &calendar_csrf(token, form.revision))?;
    let draft = CalendarDraft {
        time_zone: form.time_zone,
        availability: [
            form.mon, form.tue, form.wed, form.thu, form.fri, form.sat, form.sun,
        ],
    };
    let status = if draft.time_zone.contains('\0') {
        "invalid".to_owned()
    } else {
        sqlx::query_scalar::<_, String>("SELECT study_planner.save_calendar($1,$2,$3,$4)")
            .bind(token)
            .bind(&draft.time_zone)
            .bind(draft.availability.as_slice())
            .bind(form.revision)
            .fetch_one(&pool)
            .await
            .map_err(catalog_admin::database_error)?
    };
    let (status, notice) = match status.as_str() {
        "saved" | "replayed" => {
            return Ok(
                Redirect::to(&format!("/{code}/study-plan/calendar?saved=true")).into_response(),
            );
        }
        "conflict" => (StatusCode::CONFLICT, CalendarNotice::Conflict),
        "invalid" => (StatusCode::UNPROCESSABLE_ENTITY, CalendarNotice::Invalid),
        "unauthenticated" => return Err(StatusCode::UNAUTHORIZED),
        "restricted" => return Err(StatusCode::LOCKED),
        _ => return Err(StatusCode::SERVICE_UNAVAILABLE),
    };
    let response = calendar_screen(&pool, token, lang, Some(notice), Some(draft)).await?;
    Ok((status, response).into_response())
}

#[derive(Deserialize)]
struct BatchCard {
    id: String,
    question: String,
    answer: String,
    sequence: i32,
    mistake_entry: Option<String>,
}

#[derive(Deserialize)]
struct Batch {
    remaining: i64,
    completed: i64,
    card: Option<BatchCard>,
}

async fn reviews(
    State(pool): State<PgPool>,
    Path((code, plan)): Path<(String, String)>,
    Query(query): Query<memory::RecallQuery>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = token(&headers)?;
    let plan_id = editorial::canonical_id(&plan)?;
    let mut tx = notebook::scoped(&pool, token).await?;
    let payload: Option<String> =
        sqlx::query_scalar("SELECT study_planner.read_daily_batch($1,$2::uuid)::text")
            .bind(token)
            .bind(&plan_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(catalog_admin::database_error)?;
    let batch: Batch = serde_json::from_str(&payload.ok_or(StatusCode::NOT_FOUND)?)
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let (card, reveal) = if let Some(card) = batch.card {
        let visual = visual_cards::metadata(&mut tx, &card.id).await?;
        let mut card = Recall {
            csrf: review_csrf(token, &plan_id, &card.id, card.sequence),
            id: card.id,
            question: card.question,
            answer: card.answer,
            sequence: card.sequence,
            mistake_entry: card.mistake_entry,
            visual,
            kind: String::new(),
            intervals: Vec::new(),
            source: None,
            typed: None,
            typed_matches: None,
        };
        let reveal = query.expose_answer(&mut card);
        (Some(card), reveal)
    } else {
        (None, false)
    };
    tx.commit().await.map_err(catalog_admin::database_error)?;
    Ok(render(
        lang,
        Page::PlannedReviews(Box::new(PlannedReviews {
            plan_id,
            remaining: batch.remaining,
            completed: batch.completed,
            card,
            reveal,
        })),
    ))
}

async fn authorize_review(
    tx: &mut Transaction<'_, Postgres>,
    token: &str,
    plan: &str,
    card: &str,
    sequence: i32,
) -> Result<()> {
    let status: String =
        sqlx::query_scalar("SELECT study_planner.authorize_daily_review($1,$2::uuid,$3::uuid,$4)")
            .bind(token)
            .bind(plan)
            .bind(card)
            .bind(sequence)
            .fetch_one(&mut **tx)
            .await
            .map_err(catalog_admin::database_error)?;
    match status.as_str() {
        "authorized" => Ok(()),
        "not_found" => Err(StatusCode::NOT_FOUND),
        "unauthenticated" => Err(StatusCode::UNAUTHORIZED),
        "restricted" => Err(StatusCode::LOCKED),
        _ => Err(StatusCode::SERVICE_UNAVAILABLE),
    }
}

async fn grade(
    State(pool): State<PgPool>,
    Path((code, plan, card)): Path<(String, String, String)>,
    headers: HeaderMap,
    Form(form): Form<memory::Grade>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = token(&headers)?;
    let plan = editorial::canonical_id(&plan)?;
    let card = editorial::canonical_id(&card)?;
    authoring::validate_form_key(&form.csrf, &review_csrf(token, &plan, &card, form.sequence))?;
    let mut tx = pool.begin().await.map_err(catalog_admin::database_error)?;
    authorize_review(&mut tx, token, &plan, &card, form.sequence).await?;
    memory::grade_card(&mut tx, &card, form.sequence, form.rating, None).await?;
    authorize_review(&mut tx, token, &plan, &card, form.sequence).await?;
    tx.commit().await.map_err(catalog_admin::database_error)?;
    Ok(Redirect::to(&format!("/{}/study-plan/{plan}/reviews", lang.code())).into_response())
}
