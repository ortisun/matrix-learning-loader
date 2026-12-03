use super::{locale, notebook, render, session_token, visual_cards};
use axum::{
    Form,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
};
use fsrs::{FSRS, MemoryState};
use learning_web::{Page, Recall};
use serde::Deserialize;
use sqlx::{PgPool, Postgres, Row, Transaction};
use subtle::ConstantTimeEq;
use uuid::Uuid;

type Result<T> = std::result::Result<T, StatusCode>;
fn db(_: sqlx::Error) -> StatusCode {
    StatusCode::SERVICE_UNAVAILABLE
}
pub(super) fn token(headers: &HeaderMap) -> Result<&str> {
    session_token(headers).ok_or(StatusCode::UNAUTHORIZED)
}
pub(super) fn check(token: &str, scope: &str, csrf: &str) -> Result<()> {
    if notebook::form_key(token, scope)
        .as_bytes()
        .ct_eq(csrf.as_bytes())
        .into()
    {
        Ok(())
    } else {
        Err(StatusCode::FORBIDDEN)
    }
}
pub(super) fn queue_redirect(code: &str) -> Response {
    notebook::private(Redirect::to(&format!("/{code}/reviews")).into_response())
}

#[derive(Deserialize)]
pub struct CardSource {
    highlight: Option<String>,
}

pub async fn new_card(
    State(pool): State<PgPool>,
    Path((code, edition)): Path<(String, String)>,
    Query(source): Query<CardSource>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = token(&headers)?;
    let prefill = match &source.highlight {
        Some(id) => super::highlights::card_prefill(&pool, token, id).await,
        None => None,
    };
    // Link only a highlight the learner could read.
    let highlight = prefill
        .is_some()
        .then(|| {
            source
                .highlight
                .as_deref()
                .and_then(|id| super::editorial::canonical_id(id).ok())
        })
        .flatten();
    let (question, answer) = prefill.unwrap_or_default();
    let mut tx = notebook::scoped(&pool, token).await?;
    let title = notebook::context(&mut tx, &edition, lang).await?;
    let id: String = sqlx::query_scalar("SELECT gen_random_uuid()::text")
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
    tx.commit().await.map_err(db)?;
    let csrf = notebook::form_key(token, &format!("card/{edition}/{id}"));
    Ok(notebook::private(render(
        lang,
        Page::CreateCard {
            edition,
            title,
            id,
            csrf,
            question,
            answer,
            highlight,
        },
    )))
}

#[derive(Deserialize)]
pub struct CardForm {
    id: String,
    question: String,
    answer: String,
    target: u8,
    csrf: String,
    #[serde(default)]
    highlight: Option<String>,
}

pub(super) fn valid_card(question: &str, answer: &str, target: i16) -> bool {
    (70..=99).contains(&target)
        && !question.trim().is_empty()
        && !answer.trim().is_empty()
        && !question.contains('\0')
        && !answer.contains('\0')
        && question.chars().count() <= 8000
        && answer.chars().count() <= 32000
}

pub async fn create(
    State(pool): State<PgPool>,
    Path((code, edition)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<CardForm>,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = token(&headers)?;
    check(token, &format!("card/{edition}/{}", form.id), &form.csrf)?;
    if Uuid::parse_str(&form.id).is_err()
        || !valid_card(&form.question, &form.answer, i16::from(form.target))
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let mut tx = notebook::scoped(&pool, token).await?;
    notebook::context(&mut tx, &edition, lang).await?;
    let target = f32::from(form.target) / 100.;
    let change=sqlx::query("INSERT INTO memory.card(id,edition_id,question,answer,target) VALUES($1::uuid,$2::uuid,$3,$4,$5) ON CONFLICT DO NOTHING")
        .bind(&form.id).bind(&edition).bind(&form.question).bind(&form.answer).bind(target).execute(&mut *tx).await.map_err(db)?;
    if change.rows_affected() == 0 {
        let same: Option<bool> = sqlx::query_scalar(
            "SELECT question=$3 AND answer=$4 AND target=$5
            AND NOT EXISTS(SELECT 1 FROM memory.visual_card WHERE card_id=card.id)
            FROM memory.card WHERE id=$1::uuid AND edition_id=$2::uuid",
        )
        .bind(&form.id)
        .bind(&edition)
        .bind(&form.question)
        .bind(&form.answer)
        .bind(target)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if same != Some(true) {
            return Err(StatusCode::CONFLICT);
        }
    }
    if let Some(highlight) = form.highlight.as_deref().filter(|id| !id.is_empty()) {
        let highlight = super::editorial::canonical_id(highlight)?;
        let linked: String =
            sqlx::query_scalar("SELECT workspace.link_highlight_card($1,$2::uuid,$3::uuid)")
                .bind(token)
                .bind(highlight)
                .bind(&form.id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        if linked != "ok" {
            return Err(StatusCode::NOT_FOUND);
        }
    }
    tx.commit().await.map_err(db)?;
    Ok(queue_redirect(&code))
}

#[derive(Deserialize)]
pub(super) struct RecallQuery {
    reveal: Option<String>,
}

impl RecallQuery {
    pub(super) fn expose_answer(&self, card: &mut Recall) -> bool {
        if card.visual.is_none() {
            return false;
        }
        if self.reveal.as_deref() == Some(card.id.as_str()) {
            return true;
        }
        card.answer.clear();
        card.csrf.clear();
        false
    }
}

pub async fn queue(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    Query(query): Query<RecallQuery>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = token(&headers)?;
    let mut tx = notebook::scoped(&pool, token).await?;
    let row=sqlx::query("WITH cards AS MATERIALIZED (SELECT * FROM memory.schedule)
        SELECT totals.*,first_card.id::text,first_card.question,first_card.answer,first_card.reviews,
            (SELECT mistake_entry_id::text FROM memory.card WHERE id=first_card.id) AS mistake_entry
        FROM (SELECT count(*) FILTER(WHERE due_at<=now()) AS due_count,
            to_char(min(due_at) FILTER(WHERE due_at>now()) AT TIME ZONE 'UTC','YYYY-MM-DD HH24:MI') AS next_due FROM cards) totals
        LEFT JOIN (SELECT id,question,answer,reviews FROM cards WHERE due_at<=now() ORDER BY due_at,id LIMIT 1) first_card ON true")
        .fetch_one(&mut *tx).await.map_err(db)?;
    let (card, reveal) = if let Some(id) = row.get::<Option<String>, _>("id") {
        let visual = visual_cards::metadata(&mut tx, &id).await?;
        let sequence = row.get::<i32, _>("reviews") + 1;
        let csrf = notebook::form_key(token, &format!("review/{id}/{sequence}"));
        let mut card = Recall {
            id,
            question: row.get("question"),
            answer: row.get("answer"),
            sequence,
            csrf,
            mistake_entry: row.get("mistake_entry"),
            visual,
        };
        let reveal = query.expose_answer(&mut card);
        (Some(card), reveal)
    } else {
        (None, false)
    };
    tx.commit().await.map_err(db)?;
    Ok(notebook::private(render(
        lang,
        Page::ReviewQueue {
            card,
            due_count: row.get("due_count"),
            next_due: row.get("next_due"),
            reveal,
        },
    )))
}

#[derive(Deserialize)]
pub struct Grade {
    pub(super) sequence: i32,
    pub(super) rating: i16,
    pub(super) csrf: String,
}

pub async fn grade(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<Grade>,
) -> Result<Response> {
    locale(&code)?;
    let token = token(&headers)?;
    check(token, &format!("review/{id}/{}", form.sequence), &form.csrf)?;
    let mut tx = notebook::scoped(&pool, token).await?;
    grade_card(&mut tx, &id, form.sequence, form.rating).await?;
    tx.commit().await.map_err(db)?;
    Ok(queue_redirect(&code))
}

pub(super) async fn grade_card(
    tx: &mut Transaction<'_, Postgres>,
    id: &str,
    sequence: i32,
    rating: i16,
) -> Result<()> {
    if !(1..=4).contains(&rating) || sequence < 1 {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let row = sqlx::query(
        "SELECT reviews,target,difficulty,stability,stability_fast,due_at<=now() AS due,
        memory.elapsed_days(reviewed_at,now()) AS elapsed
        FROM memory.schedule WHERE id::text=$1",
    )
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?
    .ok_or(StatusCode::NOT_FOUND)?;
    let head: i32 = row.get("reviews");
    if head.checked_add(1) == Some(sequence) && row.get::<bool, _>("due") {
        let prior = (head > 0).then(|| MemoryState {
            difficulty: row.get("difficulty"),
            stability: row.get("stability"),
            stability_fast: row.get("stability_fast"),
        });
        let elapsed: i32 = row.get("elapsed");
        let target = row.get("target");
        let model = FSRS::default();
        let states = model
            .next_states(prior, target, elapsed as u32)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let next = match rating {
            1 => states.again,
            2 => states.hard,
            3 => states.good,
            _ => states.easy,
        };
        let interval = next.interval.round().max(1.) as i32;
        sqlx::query("INSERT INTO memory.review(card_id,sequence,rating,elapsed_days,target,predicted_recall,stability,stability_fast,difficulty,interval_days,due_at,scheduler,parameters)
            VALUES($1::uuid,$2,$3,$4,$5,$6,$7,$8,$9,$10,now()+interval '24 hours'*$10,'fsrs-rs/7.0.0', $11) ON CONFLICT DO NOTHING")
            .bind(id).bind(sequence).bind(rating).bind(elapsed).bind(target)
            .bind(prior.map(|s|model.current_retrievability(s,elapsed as f32)))
            .bind(next.memory.stability).bind(next.memory.stability_fast).bind(next.memory.difficulty)
            .bind(interval).bind(fsrs::DEFAULT_PARAMETERS.as_slice()).execute(&mut **tx).await.map_err(db)?;
    }
    let recorded: Option<i16> = sqlx::query_scalar(
        "SELECT rating FROM memory.review WHERE card_id::text=$1 AND sequence=$2",
    )
    .bind(id)
    .bind(sequence)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?;
    if recorded != Some(rating) {
        return Err(StatusCode::CONFLICT);
    }
    Ok(())
}

pub async fn history(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let mut tx = notebook::scoped(&pool, token(&headers)?).await?;
    let rows = sqlx::query(
        "SELECT c.question,c.mistake_entry_id::text AS mistake_entry,r.rating,r.predicted_recall,r.interval_days,
        to_char(r.reviewed_at AT TIME ZONE 'UTC','YYYY-MM-DD HH24:MI') AS reviewed,
        to_char(r.due_at AT TIME ZONE 'UTC','YYYY-MM-DD HH24:MI') AS due
        FROM memory.review r JOIN memory.card c ON c.id=r.card_id
        ORDER BY r.reviewed_at DESC,r.card_id,r.sequence DESC LIMIT 50",
    )
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    let reviews = rows
        .into_iter()
        .map(|row| learning_web::ReviewRecord {
            question: row.get("question"),
            rating: row.get("rating"),
            predicted: row.get("predicted_recall"),
            reviewed: row.get("reviewed"),
            due: row.get("due"),
            interval: row.get("interval_days"),
            mistake_entry: row.get("mistake_entry"),
        })
        .collect();
    tx.commit().await.map_err(db)?;
    Ok(notebook::private(render(
        lang,
        Page::ReviewHistory(reviews),
    )))
}
