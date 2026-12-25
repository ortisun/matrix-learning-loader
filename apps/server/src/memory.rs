use super::{locale, notebook, render, review_techniques, session_token, visual_cards};
use axum::{
    Form,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
};
use fsrs::{FSRS, MemoryState, NextStates};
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
    /// `command` for a card whose answer is typed during review.
    #[serde(default)]
    kind: Option<String>,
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
    let kind = match form.kind.as_deref() {
        None | Some("basic") => "basic",
        Some("command") => "command",
        Some(_) => return Err(StatusCode::UNPROCESSABLE_ENTITY),
    };
    let change=sqlx::query("INSERT INTO memory.card(id,edition_id,question,answer,target,kind) VALUES($1::uuid,$2::uuid,$3,$4,$5,$6) ON CONFLICT DO NOTHING")
        .bind(&form.id).bind(&edition).bind(&form.question).bind(&form.answer).bind(target).bind(kind).execute(&mut *tx).await.map_err(db)?;
    if change.rows_affected() == 0 {
        let same: Option<bool> = sqlx::query_scalar(
            "SELECT question=$3 AND answer=$4 AND target=$5 AND kind=$6
            AND NOT EXISTS(SELECT 1 FROM memory.visual_card WHERE card_id=card.id)
            FROM memory.card WHERE id=$1::uuid AND edition_id=$2::uuid",
        )
        .bind(&form.id)
        .bind(&edition)
        .bind(&form.question)
        .bind(&form.answer)
        .bind(target)
        .bind(kind)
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
    /// A deck key from `memory.card_decks`.
    #[serde(default)]
    deck: Option<String>,
    /// The command typed for a command card.
    #[serde(default)]
    typed: Option<String>,
}

#[derive(Deserialize)]
struct DeckList {
    status: String,
    #[serde(default)]
    decks: Vec<learning_web::review_page::Deck>,
    #[serde(default)]
    cards: std::collections::HashMap<String, String>,
}

/// The learner's decks and the card ids of the selected one.
async fn decks(
    pool: &PgPool,
    token: &str,
    lang: learning_web::Locale,
    selected: Option<&str>,
) -> Result<(
    Vec<learning_web::review_page::Deck>,
    Option<String>,
    Option<Vec<String>>,
)> {
    let raw: String = sqlx::query_scalar("SELECT memory.card_decks($1,$2)::text")
        .bind(token)
        .bind(lang.code())
        .fetch_one(pool)
        .await
        .map_err(db)?;
    let list: DeckList =
        serde_json::from_str(&raw).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if list.status != "ok" {
        return Ok((Vec::new(), None, None));
    }
    let selected = selected.filter(|key| list.decks.iter().any(|deck| deck.key == *key));
    let ids = selected.map(|key| {
        list.cards
            .iter()
            .filter(|(_, deck)| deck.as_str() == key)
            .map(|(id, _)| id.clone())
            .collect()
    });
    Ok((list.decks, selected.map(str::to_owned), ids))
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

/// Due totals of the queue and its next card: the one the review page shows
/// and the guided session reviews. `cards` limits the queue to a deck.
pub(super) struct NextCard {
    pub(super) due_count: i64,
    pub(super) new_count: i64,
    pub(super) review_count: i64,
    pub(super) next_due: Option<String>,
    pub(super) card: Option<Recall>,
    /// A command card, checked against what the learner types.
    pub(super) command: bool,
}

/// Freeze the due queue for Today's session. Keep the expected sequence with
/// each card so a review in another tab never advances this session's queue.
pub(super) async fn due_assignments(
    tx: &mut Transaction<'_, Postgres>,
    focus: Option<&str>,
    interleave: bool,
    limit: i64,
) -> Result<Vec<String>> {
    sqlx::query_scalar(
        "WITH due AS (
            SELECT s.id, s.reviews, s.due_at, s.edition_id,
                   min(s.due_at) OVER (PARTITION BY s.edition_id) AS block_due
            FROM memory.schedule s
            JOIN memory.card c ON c.id=s.id
            LEFT JOIN content.approved_edition e ON e.edition_id=s.edition_id
            LEFT JOIN workspace.mistake_entry m ON m.entry_id=c.mistake_entry_id
            LEFT JOIN catalog.public_program p ON p.program_id=coalesce(e.program_id,m.program_id)
            WHERE s.due_at<=now() AND ($1::text IS NULL OR p.public_id::text=$1)
        )
        SELECT replace(id::text,'-','')||':'||(reviews+1)::text FROM due
        ORDER BY CASE WHEN $2 THEN due_at ELSE block_due END,
                 CASE WHEN $2 THEN NULL ELSE edition_id END,due_at,id LIMIT $3",
    )
    .bind(focus)
    .bind(interleave)
    .bind(limit)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)
}

pub(super) async fn next_card(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    token: &str,
    cards: Option<Vec<String>>,
    interleave: bool,
) -> Result<NextCard> {
    let row=sqlx::query("WITH cards AS MATERIALIZED (SELECT * FROM memory.schedule WHERE $1::text[] IS NULL OR id::text=ANY($1))
        SELECT totals.*,first_card.id::text,first_card.question,first_card.answer,first_card.reviews,
            coalesce((SELECT desired_retention::real/100 FROM memory.review_preference),first_card.target)::real AS target,
            first_card.difficulty,first_card.stability,first_card.stability_fast,
            coalesce(memory.elapsed_days(first_card.reviewed_at,now()),0) AS elapsed,
            (SELECT mistake_entry_id::text FROM memory.card WHERE id=first_card.id) AS mistake_entry,first_card.edition_id::text AS edition,
            (SELECT e.title FROM content.approved_edition e WHERE e.edition_id=first_card.edition_id) AS lesson_title,
            (SELECT kind FROM memory.card WHERE id=first_card.id) AS card_kind
        FROM (SELECT count(*) FILTER(WHERE due_at<=now()) AS due_count,
            count(*) FILTER(WHERE due_at<=now() AND reviews=0) AS new_count,
            count(*) FILTER(WHERE due_at<=now() AND reviews>0) AS review_count,
            to_char(min(due_at) FILTER(WHERE due_at>now()) AT TIME ZONE 'UTC','YYYY-MM-DD HH24:MI') AS next_due FROM cards) totals
        LEFT JOIN (SELECT * FROM (SELECT *,min(due_at) OVER (PARTITION BY edition_id) AS block_due
                FROM cards WHERE due_at<=now()) due
            ORDER BY CASE WHEN $2 THEN due_at ELSE block_due END,
                CASE WHEN $2 THEN NULL ELSE edition_id END,due_at,id LIMIT 1) first_card ON true")
        .bind(cards)
        .bind(interleave)
        .fetch_one(&mut **tx).await.map_err(db)?;
    let mut command = false;
    let card = if let Some(id) = row.get::<Option<String>, _>("id") {
        let visual = visual_cards::metadata(tx, &id).await?;
        let sequence = row.get::<i32, _>("reviews") + 1;
        let csrf = notebook::form_key(token, &format!("review/{id}/{sequence}"));
        let question: String = row.get("question");
        command = row.get::<Option<String>, _>("card_kind").as_deref() == Some("command");
        let kind = if visual.is_some() {
            "visual"
        } else if command {
            "command"
        } else if question.contains(learning_domain::highlight_cards::BLANK) {
            "cloze"
        } else {
            "basic"
        };
        let source = row
            .get::<Option<String>, _>("edition")
            .zip(row.get::<Option<String>, _>("lesson_title"))
            .map(|(id, title)| learning_web::Link { id, title });
        Some(Recall {
            id,
            question,
            answer: row.get("answer"),
            sequence,
            csrf,
            mistake_entry: row.get("mistake_entry"),
            visual,
            kind: kind.to_owned(),
            intervals: preview(&row)?,
            source,
            typed: None,
            typed_matches: None,
        })
    } else {
        None
    };
    Ok(NextCard {
        due_count: row.get("due_count"),
        new_count: row.get("new_count"),
        review_count: row.get("review_count"),
        next_due: row.get("next_due"),
        card,
        command,
    })
}

pub async fn queue(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    Query(query): Query<RecallQuery>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = token(&headers)?;
    let (deck_list, deck, deck_cards) = decks(&pool, token, lang, query.deck.as_deref()).await?;
    let mut tx = notebook::scoped(&pool, token).await?;
    let mut techniques = review_techniques::load(&mut tx, token).await?;
    let next = next_card(&mut tx, token, deck_cards, techniques.interleave).await?;
    let command = next.command;
    let (card, reveal) = if let Some(mut card) = next.card {
        if command && let Some(typed) = query.typed.as_deref() {
            let typed: String = typed.chars().take(2000).collect();
            card.typed_matches = Some(learning_domain::recall::same_command(&typed, &card.answer));
            card.typed = Some(typed);
        }
        if let Some(source) = &card.source {
            techniques.feynman = Some(review_techniques::feynman(token, source));
        }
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
            due_count: next.due_count,
            new_count: next.new_count,
            review_count: next.review_count,
            next_due: next.next_due,
            reveal,
            decks: deck_list,
            deck,
            techniques,
        },
    )))
}

#[derive(Deserialize)]
pub struct Grade {
    pub(super) sequence: i32,
    pub(super) rating: i16,
    pub(super) csrf: String,
    /// The deck to return to after rating.
    #[serde(default)]
    pub(super) deck: Option<String>,
    /// The guided session step to return to instead of the queue.
    #[serde(default)]
    pub(super) session: Option<String>,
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
    let back = super::session::return_to(&code, form.session.as_deref());
    let guided = back.and_then(super::session::review_session);
    grade_card(&mut tx, &id, form.sequence, form.rating, guided.as_deref()).await?;
    tx.commit().await.map_err(db)?;
    if let Some(back) = back {
        return Ok(notebook::private(Redirect::to(back).into_response()));
    }
    Ok(deck_redirect(&code, form.deck.as_deref()))
}

/// Back to the queue, on the deck the learner was reviewing.
pub(super) fn deck_redirect(code: &str, deck: Option<&str>) -> Response {
    match deck.filter(|deck| !deck.is_empty()) {
        Some(deck) => {
            let mut query = url::form_urlencoded::Serializer::new(String::new());
            query.append_pair("deck", deck);
            notebook::private(
                Redirect::to(&format!("/{code}/reviews?{}", query.finish())).into_response(),
            )
        }
        None => queue_redirect(code),
    }
}

/// FSRS states for the four ratings of a card. Grading and the interval
/// preview on the review page both use this, so the preview is what grading
/// will schedule.
fn next_states(
    model: &FSRS,
    prior: Option<MemoryState>,
    target: f32,
    elapsed: i32,
) -> Result<NextStates> {
    model
        .next_states(prior, target, elapsed.max(0) as u32)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

/// Whole days until the next review, at least one.
fn interval_days(interval: f32) -> i32 {
    interval.round().max(1.) as i32
}

/// Days until the next review for Again, Hard, Good and Easy.
fn preview(row: &sqlx::postgres::PgRow) -> Result<Vec<i32>> {
    let reviews: i32 = row.get("reviews");
    let prior = (reviews > 0).then(|| MemoryState {
        difficulty: row.get("difficulty"),
        stability: row.get("stability"),
        stability_fast: row.get("stability_fast"),
    });
    intervals(prior, row.get("target"), row.get("elapsed"))
}

fn intervals(prior: Option<MemoryState>, target: f32, elapsed: i32) -> Result<Vec<i32>> {
    let states = next_states(&FSRS::default(), prior, target, elapsed)?;
    Ok([states.again, states.hard, states.good, states.easy]
        .into_iter()
        .map(|state| interval_days(state.interval))
        .collect())
}

pub(super) async fn grade_card(
    tx: &mut Transaction<'_, Postgres>,
    id: &str,
    sequence: i32,
    rating: i16,
    guided: Option<&str>,
) -> Result<()> {
    if !(1..=4).contains(&rating) || sequence < 1 {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let row = sqlx::query(
        "SELECT reviews,coalesce((SELECT desired_retention::real/100 FROM memory.review_preference),target)::real AS target,
        difficulty,stability,stability_fast,due_at<=now() AS due,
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
        let states = next_states(&model, prior, target, elapsed)?;
        let next = match rating {
            1 => states.again,
            2 => states.hard,
            3 => states.good,
            _ => states.easy,
        };
        let interval = interval_days(next.interval);
        sqlx::query("INSERT INTO memory.review(card_id,sequence,rating,elapsed_days,target,predicted_recall,stability,stability_fast,difficulty,interval_days,due_at,scheduler,parameters,guided_session)
            VALUES($1::uuid,$2,$3,$4,$5,$6,$7,$8,$9,$10,now()+interval '24 hours'*$10,'fsrs-rs/7.0.0', $11,$12::uuid) ON CONFLICT DO NOTHING")
            .bind(id).bind(sequence).bind(rating).bind(elapsed).bind(target)
            .bind(prior.map(|s|model.current_retrievability(s,elapsed as f32)))
            .bind(next.memory.stability).bind(next.memory.stability_fast).bind(next.memory.difficulty)
            .bind(interval).bind(fsrs::DEFAULT_PARAMETERS.as_slice()).bind(guided).execute(&mut **tx).await.map_err(db)?;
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

#[cfg(test)]
mod preview_tests {
    use super::*;

    #[test]
    fn interval_preview_orders_ratings_for_new_and_reviewed_cards() {
        let new = intervals(None, 0.9, 0).unwrap();
        assert_eq!(new.len(), 4);
        assert!(new.windows(2).all(|pair| pair[0] <= pair[1]), "{new:?}");
        assert!(new.iter().all(|days| *days >= 1));
        let reviewed = MemoryState {
            difficulty: 5.0,
            stability: 10.0,
            stability_fast: 10.0,
        };
        let later = intervals(Some(reviewed), 0.9, 10).unwrap();
        assert!(
            later[2] > new[2],
            "a stable card waits longer: {later:?} vs {new:?}"
        );
    }
}
