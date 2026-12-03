//! Study techniques beside the review session: desired retention, interleaving,
//! elaboration, the Pomodoro clock and the Feynman prompt. The page stays
//! script-free, so every control is a form and the clock is kept here.

use super::{documents, locale, memory, notebook, session_token};
use axum::{
    Form,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::Response,
};
use learning_domain::pomodoro::{self, Phase};
use learning_web::review_page::{Feynman, Pomodoro, Techniques};
use serde::Deserialize;
use sqlx::{PgPool, Postgres, Row, Transaction};
use uuid::Uuid;

type Result<T> = std::result::Result<T, StatusCode>;

const PREFERENCES: &str = "review-preferences";
const POMODORO: &str = "review-pomodoro";

fn db(_: sqlx::Error) -> StatusCode {
    StatusCode::SERVICE_UNAVAILABLE
}

pub(super) async fn load(tx: &mut Transaction<'_, Postgres>, token: &str) -> Result<Techniques> {
    let row = sqlx::query(
        "SELECT desired_retention,interleave,elaboration,
         pomodoro_started_at IS NOT NULL AS started,pomodoro_paused_at IS NULL AS running,
         greatest(0,floor(extract(epoch FROM coalesce(pomodoro_paused_at,now())-pomodoro_started_at)))::bigint AS elapsed
         FROM memory.review_preference",
    )
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?;
    let mut techniques = Techniques {
        csrf: notebook::form_key(token, PREFERENCES),
        ..Techniques::default()
    };
    techniques.pomodoro.csrf = notebook::form_key(token, POMODORO);
    let Some(row) = row else {
        return Ok(techniques);
    };
    techniques.retention = row
        .get::<Option<i16>, _>("desired_retention")
        .and_then(|value| u8::try_from(value).ok());
    techniques.interleave = row.get("interleave");
    techniques.elaboration = row.get("elaboration");
    if row.get::<bool, _>("started") {
        let elapsed = row.get::<Option<i64>, _>("elapsed").unwrap_or(0).max(0) as u64;
        let clock = pomodoro::clock(elapsed);
        techniques.pomodoro = Pomodoro {
            started: true,
            running: row.get("running"),
            cycle: clock.cycle,
            focus: clock.phase == Phase::Focus,
            spent: clock.spent,
            remaining: clock.remaining,
            csrf: techniques.pomodoro.csrf,
        };
    }
    Ok(techniques)
}

/// A Feynman prompt about the lesson of the current card. The form posts to
/// the notebook, which owns note validation.
pub(super) fn feynman(token: &str, lesson: &learning_web::Link) -> Feynman {
    let note = Uuid::new_v4().to_string();
    Feynman {
        csrf: documents::note_key(token, &note),
        note,
        concept: lesson.title.clone(),
        lesson: lesson.id.clone(),
    }
}

#[derive(Deserialize)]
pub(super) struct PreferenceForm {
    csrf: String,
    #[serde(default)]
    retention: String,
    #[serde(default)]
    interleave: Option<String>,
    #[serde(default)]
    elaboration: Option<String>,
    #[serde(default)]
    deck: Option<String>,
}

/// The stored retention for a form value: empty keeps the card targets.
fn retention(value: &str) -> Option<Option<i16>> {
    match value {
        "" => Some(None),
        "85" => Some(Some(85)),
        "90" => Some(Some(90)),
        "95" => Some(Some(95)),
        _ => None,
    }
}

pub(super) async fn save_preferences(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
    Form(form): Form<PreferenceForm>,
) -> Result<Response> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    memory::check(token, PREFERENCES, &form.csrf)?;
    let retention = retention(&form.retention).ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    let mut tx = notebook::scoped(&pool, token).await?;
    sqlx::query(
        "INSERT INTO memory.review_preference(desired_retention,interleave,elaboration)
         VALUES($1,$2,$3)
         ON CONFLICT(tenant_id,learner_id) DO UPDATE SET desired_retention=EXCLUDED.desired_retention,
          interleave=EXCLUDED.interleave,elaboration=EXCLUDED.elaboration,updated_at=now()",
    )
    .bind(retention)
    .bind(form.interleave.is_some())
    .bind(form.elaboration.is_some())
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(memory::deck_redirect(&code, form.deck.as_deref()))
}

#[derive(Deserialize)]
pub(super) struct PomodoroForm {
    csrf: String,
    action: String,
    #[serde(default)]
    deck: Option<String>,
}

pub(super) async fn pomodoro(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    headers: HeaderMap,
    Form(form): Form<PomodoroForm>,
) -> Result<Response> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    memory::check(token, POMODORO, &form.csrf)?;
    if !matches!(form.action.as_str(), "start" | "pause" | "resume" | "reset") {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    // Resuming shifts the start forward by the paused time, so the elapsed
    // running time is unchanged; repeating an action changes nothing.
    let mut tx = notebook::scoped(&pool, token).await?;
    sqlx::query(
        "INSERT INTO memory.review_preference AS p(pomodoro_started_at)
         VALUES(CASE WHEN $1='start' THEN now() END)
         ON CONFLICT(tenant_id,learner_id) DO UPDATE SET
          pomodoro_started_at=CASE $1
           WHEN 'start' THEN coalesce(p.pomodoro_started_at,now())
           WHEN 'resume' THEN p.pomodoro_started_at+(now()-coalesce(p.pomodoro_paused_at,now()))
           WHEN 'reset' THEN NULL
           ELSE p.pomodoro_started_at END,
          pomodoro_paused_at=CASE $1
           WHEN 'pause' THEN CASE WHEN p.pomodoro_started_at IS NOT NULL
            THEN coalesce(p.pomodoro_paused_at,now()) END
           WHEN 'start' THEN p.pomodoro_paused_at
           ELSE NULL END,
          updated_at=now()",
    )
    .bind(&form.action)
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(memory::deck_redirect(&code, form.deck.as_deref()))
}

#[cfg(test)]
mod tests {
    use super::retention;

    #[test]
    fn retention_accepts_only_the_offered_values() {
        assert_eq!(retention(""), Some(None));
        assert_eq!(retention("90"), Some(Some(90)));
        assert_eq!(retention("80"), None);
        assert_eq!(retention("0.9"), None);
    }
}
