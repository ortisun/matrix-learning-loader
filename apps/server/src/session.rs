//! The guided study session (`/{locale}/session`): Today's plan, frozen in
//! the address by `learning_domain::session_plan::encode`, run one step at a
//! time. Each step reads what it shows (the next card due, a question of the
//! lesson's objective, the lesson's lead and objectives, the topic's
//! laboratory) and its forms post to the review queue and the lesson, which
//! return here through [`return_to`].

use super::{
    assessment, editorial, locale, memory, notebook, render, review_techniques, session_token,
};
use axum::{
    Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use learning_domain::session_plan::{self, Block, Step};
use learning_web::{
    Locale, Page,
    session_page::{SessionPage, Step as View},
    today_page,
};
use serde::Deserialize;
use sqlx::PgPool;

type Result<T> = std::result::Result<T, StatusCode>;
/// A laboratory: title, nodes, time to live, format.
type LabRow = (String, Option<i32>, Option<i32>, Option<String>);

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/session", get(open))
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

/// A session address to return to after rating a card or answering a
/// question, accepted only when it is this locale's session page.
pub(super) fn return_to<'a>(code: &str, target: Option<&'a str>) -> Option<&'a str> {
    let target = target?;
    (target.starts_with(&format!("/{code}/session?"))
        && target.len() <= 5500
        && !target.contains("//")
        && !target.contains('\\')
        && !target.chars().any(char::is_control))
    .then_some(target)
}

/// Only an actual INSERT in memory.review gives this session credit.
pub(super) fn review_session(back: &str) -> Option<String> {
    let (_, query) = back.split_once('?')?;
    let (_, value) = url::form_urlencoded::parse(query.as_bytes()).find(|(key, _)| key == "run")?;
    uuid::Uuid::parse_str(&value).ok().map(|id| id.to_string())
}

#[derive(Deserialize)]
pub(super) struct SessionQuery {
    run: Option<String>,
    cards: Option<String>,
    plan: Option<String>,
    #[serde(default)]
    step: usize,
    /// Unix seconds when the session started, for the time left.
    started: Option<i64>,
    /// The question of this step was just answered: show its feedback.
    #[serde(default)]
    answered: Option<String>,
    minutes: Option<u16>,
    energy: Option<String>,
    focus: Option<String>,
}

/// The session's address at `step`, keeping the plan and the start.
fn address(code: &str, query: &SessionQuery, plan: &str, step: usize, answered: bool) -> String {
    let mut url = url::form_urlencoded::Serializer::new(String::new());
    url.append_pair("plan", plan);
    if let Some(run) = &query.run {
        url.append_pair("run", run);
    }
    if let Some(cards) = &query.cards {
        url.append_pair("cards", cards);
    }
    url.append_pair("step", &step.to_string());
    if let Some(started) = query.started {
        url.append_pair("started", &started.to_string());
    }
    if let Some(minutes) = query.minutes {
        url.append_pair("minutes", &minutes.to_string());
    }
    if let Some(energy) = &query.energy {
        url.append_pair("energy", energy);
    }
    if let Some(focus) = &query.focus {
        url.append_pair("focus", focus);
    }
    if answered {
        url.append_pair("answered", "1");
    }
    format!("/{code}/session?{}", url.finish())
}

fn kind_key(step: &Step) -> &'static str {
    match step {
        Step::Review { .. } => "review",
        Step::Lesson { .. } => "lesson",
        Step::Practice { .. } => "practice",
        Step::Lab { .. } => "lab",
        Step::Mistakes => "mistakes",
    }
}

fn text(locale: Locale, english: &str, portuguese: &str) -> String {
    match locale {
        Locale::English => english.to_owned(),
        Locale::Portuguese => portuguese.to_owned(),
    }
}

async fn open(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    Query(mut query): Query<SessionQuery>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let minutes = query.minutes.unwrap_or(25);
    let energy = query.energy.clone().unwrap_or_else(|| "normal".into());
    let today = today_page::address(lang, minutes, &energy, query.focus.as_deref(), &[]);
    let Some(plan) = query.plan.clone() else {
        return Ok(Redirect::to(&today).into_response());
    };
    let Some(blocks) = session_plan::decode(&plan) else {
        return Ok(Redirect::to(&today).into_response());
    };
    let steps = session_plan::steps(&blocks);
    let position = query.step.min(steps.len());
    let mut counts: Vec<(&'static str, usize)> = Vec::new();
    for step in &steps {
        let key = kind_key(step);
        match counts.iter_mut().find(|(kind, _)| *kind == key) {
            Some((_, count)) => *count += 1,
            None => counts.push((key, 1)),
        }
    }
    // The clock starts when the session opens; later steps keep that start.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or(0);
    let started = *query.started.get_or_insert(now);
    let remaining = Some(i64::from(minutes) * 60 - (now - started).max(0));
    let mut tx = notebook::scoped(&pool, token).await?;
    let reviews = steps
        .iter()
        .filter(|s| matches!(s, Step::Review { .. }))
        .count();
    if reviews > 60 {
        return Err(StatusCode::BAD_REQUEST);
    }
    if reviews > 0 && query.run.is_none() {
        query.run = Some(uuid::Uuid::new_v4().to_string());
        let interleave = review_techniques::load(&mut tx, token).await?.interleave;
        query.cards = Some(
            memory::due_assignments(&mut tx, query.focus.as_deref(), interleave, reviews as i64)
                .await?
                .join(","),
        );
        let start = address(&code, &query, &plan, position, false);
        tx.commit()
            .await
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        return Ok(Redirect::to(&start).into_response());
    }
    if query
        .run
        .as_deref()
        .is_some_and(|run| uuid::Uuid::parse_str(run).is_err())
        || query.cards.as_ref().is_some_and(|cards| cards.len() > 2700)
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let answered = query.answered.is_some();
    let lesson_href = |edition: &str| format!("/{code}/lessons/{edition}");
    let (view, explain) = match steps.get(position) {
        Some(Step::Review { ordinal }) => {
            let assigned = query
                .cards
                .as_deref()
                .and_then(|cards| cards.split(',').nth(*ordinal as usize))
                .and_then(|entry| entry.split_once(':'));
            let card = if let Some((id, sequence)) = assigned {
                let id = uuid::Uuid::parse_str(id).map_err(|_| StatusCode::BAD_REQUEST)?;
                let sequence = sequence
                    .parse::<i32>()
                    .map_err(|_| StatusCode::BAD_REQUEST)?;
                memory::next_card(&mut tx, token, Some(vec![id.to_string()]), false)
                    .await?
                    .card
                    .filter(|card| card.sequence == sequence)
            } else {
                None
            };
            match card {
                Some(card) => {
                    let explain = card.source.as_ref().map(|source| lesson_href(&source.id));
                    let back = address(&code, &query, &plan, position + 1, false);
                    (View::Card { card, back }, explain)
                }
                None => (View::NoCard, None),
            }
        }
        Some(Step::Lesson { edition }) => {
            let row: Option<(String, String)> = sqlx::query_as(
                "SELECT title,body FROM content.approved_edition WHERE edition_id::text=$1",
            )
            .bind(edition)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
            let (title, body) = row.ok_or(StatusCode::NOT_FOUND)?;
            let (lead, objectives, minutes) = learning_web::lesson_digest(&body);
            (
                View::Concept {
                    title,
                    lead,
                    objectives,
                    minutes,
                    href: lesson_href(edition),
                },
                Some(lesson_href(edition)),
            )
        }
        Some(Step::Practice { edition, ordinal }) => {
            let questions = assessment::lesson_questions(&mut tx, token, edition).await?;
            match questions.into_iter().nth(*ordinal as usize) {
                Some(question) => (
                    View::Question {
                        question: Box::new(question),
                        action: format!("/{code}/lessons/{edition}/questions"),
                        back: address(&code, &query, &plan, position, true),
                        answered,
                        lesson: lesson_href(edition),
                    },
                    Some(format!("{}#lesson-questions", lesson_href(edition))),
                ),
                None => (View::NoQuestion, Some(lesson_href(edition))),
            }
        }
        Some(Step::Lab { scenario, edition }) => {
            let lab: Option<LabRow> = sqlx::query_as(
                "SELECT title,nodes,ttl_seconds,format FROM simulation.lesson_lab
                  WHERE edition_id::text=$1 AND id::text=$2",
            )
            .bind(edition)
            .bind(scenario)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
            let (title, nodes, ttl, format) = lab.ok_or(StatusCode::NOT_FOUND)?;
            let cluster = format.as_deref() == Some("kubernetes-task/v1");
            let mut facts = vec![if cluster {
                "kind".to_owned()
            } else {
                text(lang, "Linux terminal", "Terminal Linux")
            }];
            if let Some(nodes) = nodes.filter(|_| cluster) {
                facts.push(format!(
                    "{nodes} {}",
                    if nodes == 1 {
                        text(lang, "node", "nó")
                    } else {
                        text(lang, "nodes", "nós")
                    }
                ));
            }
            if let Some(seconds) = ttl {
                facts.push(format!(
                    "{} {} min",
                    text(lang, "up to", "até"),
                    seconds / 60
                ));
            }
            let request = uuid::Uuid::new_v4().to_string();
            let canonical = editorial::canonical_id(edition).unwrap_or_else(|_| edition.clone());
            (
                View::Lab {
                    title,
                    facts: facts.join(" · "),
                    action: format!("/{code}/lessons/{edition}/labs"),
                    scenario: scenario.clone(),
                    csrf: notebook::form_key(
                        token,
                        &format!("launch/{canonical}/{scenario}/{request}"),
                    ),
                    request,
                },
                Some(lesson_href(edition)),
            )
        }
        Some(Step::Mistakes) => {
            let count = blocks
                .iter()
                .find(|block| block.id == "mistakes")
                .and_then(|block| block.units)
                .unwrap_or(1);
            (
                View::Mistakes {
                    count,
                    href: format!("/{code}/mistakes"),
                },
                None,
            )
        }
        None => {
            let more = today_page::address(lang, 10, &energy, query.focus.as_deref(), &[]);
            (
                summary(
                    &code,
                    &mut tx,
                    token,
                    &blocks,
                    &today,
                    more,
                    query.run.as_deref(),
                )
                .await?,
                None,
            )
        }
    };
    tx.commit()
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    Ok(render(
        lang,
        Page::Session(Box::new(SessionPage {
            minutes,
            position: position + 1,
            total: steps.len(),
            remaining,
            counts,
            exit: today.clone(),
            previous: (position > 0).then(|| address(&code, &query, &plan, position - 1, false)),
            next: address(&code, &query, &plan, position + 1, false),
            explain,
            step: view,
        })),
    ))
}

/// The end of the session: answers to the plan's questions (their latest
/// results), the cards rated in this session and the lesson studied.
async fn summary(
    code: &str,
    tx: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    token: &str,
    blocks: &[Block],
    today: &str,
    more: String,
    run: Option<&str>,
) -> Result<View> {
    use learning_domain::assessment::SingleChoiceOutcome;
    let (mut right, mut answered) = (0, 0);
    let cards: i64 =
        sqlx::query_scalar("SELECT count(*) FROM memory.review WHERE guided_session=$1::uuid")
            .bind(run)
            .fetch_one(&mut **tx)
            .await
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let mut lesson = None;
    for block in blocks {
        let (kind, key) = block.id.split_once(':').unwrap_or((block.id.as_str(), ""));
        match kind {
            "practice" if !key.is_empty() => {
                let questions = assessment::lesson_questions(tx, token, key).await?;
                for question in questions.iter().take(block.units.unwrap_or(0) as usize) {
                    if let Some(result) = &question.result {
                        answered += 1;
                        if result.feedback.outcome == SingleChoiceOutcome::Correct {
                            right += 1;
                        }
                    }
                }
            }
            "lesson" if lesson.is_none() => {
                let title: Option<String> = sqlx::query_scalar(
                    "SELECT title FROM content.approved_edition WHERE edition_id::text=$1",
                )
                .bind(key)
                .fetch_optional(&mut **tx)
                .await
                .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
                lesson = title.map(|title| (title, format!("/{code}/lessons/{key}")));
            }
            _ => {}
        }
    }
    Ok(View::Summary {
        right,
        answered,
        cards: cards as u32,
        lesson,
        today: today.split('#').next().unwrap_or(today).to_owned(),
        more,
    })
}
