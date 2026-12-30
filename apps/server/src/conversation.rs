//! The conversation partner (ADR 0027): start a role-play, send typed or
//! recorded turns, end a session with its summary and turn a correction into
//! a flashcard. The conversation-partner worker transcribes and answers.

use super::{
    authoring, catalog_admin, courses, editorial, locale, notebook, render, session_token,
    speaking::{SpeechTranscription, audio_type},
};
use axum::{
    Extension, Form, Router,
    extract::{DefaultBodyLimit, Multipart, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use learning_domain::{
    conversation::{PartnerReply, TurnRecord, correction_card, scenario, summarize},
    course::LivePractice,
};
use learning_web::{
    Locale, Page,
    conversation_page::{ConversationPage, ConversationsPage, SessionSummary, TurnView},
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

type Result<T> = std::result::Result<T, StatusCode>;

const AUDIO_LIMIT: usize = 10 * 1024 * 1024;
/// Desired retention of flashcards made from corrections.
const CARD_RETENTION: i16 = 90;

/// The conversation model this deployment pins new sessions to.
#[derive(Clone)]
pub(super) struct ConversationModel(String);

impl ConversationModel {
    pub(super) fn from_environment() -> std::result::Result<Option<Self>, &'static str> {
        match std::env::var("CONVERSATION_MODEL") {
            Err(std::env::VarError::NotPresent) => Ok(None),
            Ok(id)
                if (1..=128).contains(&id.len())
                    && id.bytes().all(|byte| {
                        byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-_.".contains(&byte)
                    }) =>
            {
                Ok(Some(Self(id)))
            }
            _ => Err("invalid CONVERSATION_MODEL"),
        }
    }
}

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/conversation", get(list).post(start))
        .route("/{locale}/conversation/{session}", get(open))
        .route("/{locale}/conversation/{session}/turns", post(turn))
        .route("/{locale}/conversation/{session}/end", post(end))
        .route("/{locale}/conversation/{session}/delete", post(delete))
        .route(
            "/{locale}/conversation/{session}/turns/{turn}/card",
            post(card),
        )
        .layer(DefaultBodyLimit::max(AUDIO_LIMIT + 64 * 1024))
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

fn start_csrf(token: &str) -> String {
    notebook::form_key(token, "conversation")
}

fn session_csrf(token: &str, session: &str, action: &str) -> String {
    notebook::form_key(token, &format!("conversation/{session}/{action}"))
}

fn status_error(status: &str) -> StatusCode {
    match status {
        "restricted" => StatusCode::FORBIDDEN,
        "not_found" => StatusCode::NOT_FOUND,
        "conflict" | "ended" | "limit" => StatusCode::CONFLICT,
        "invalid" => StatusCode::UNPROCESSABLE_ENTITY,
        "busy" => StatusCode::TOO_MANY_REQUESTS,
        "unavailable" => StatusCode::SERVICE_UNAVAILABLE,
        _ => StatusCode::UNAUTHORIZED,
    }
}

/// A stable flashcard id per turn, so a repeated submission is replayed.
fn card_request(turn: &str) -> String {
    let digest = Sha256::digest(format!("conversation-card:{turn}").as_bytes());
    let mut bytes = [0_u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x50;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes).to_string()
}

#[derive(Deserialize)]
struct Listing {
    status: String,
    #[serde(default)]
    sessions: Vec<SessionSummary>,
}

#[derive(Deserialize)]
struct ListQuery {
    language: Option<String>,
}

async fn list(
    State(pool): State<PgPool>,
    model: Option<Extension<ConversationModel>>,
    Path(code): Path<String>,
    Query(query): Query<ListQuery>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    // Each language is its own course; without one in the address, the
    // language that is not the learner's own.
    let target = match query.language.as_deref() {
        Some("en-US") => "en-US",
        Some("pt-BR") => "pt-BR",
        _ if lang == Locale::English => "pt-BR",
        _ => "en-US",
    };
    let raw: String = sqlx::query_scalar("SELECT workspace.conversations($1)::text")
        .bind(token)
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?;
    let listing: Listing =
        serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if listing.status != "ok" {
        return Err(status_error(&listing.status));
    }
    Ok(render(
        lang,
        Page::Conversations(Box::new(ConversationsPage {
            enabled: model.is_some(),
            language: target.to_owned(),
            course: courses::practice_course(&pool, LivePractice::Conversation { target }).await,
            sessions: listing
                .sessions
                .into_iter()
                .filter(|session| session.target_locale == target)
                .collect(),
            request: Uuid::new_v4().to_string(),
            csrf: start_csrf(token),
        })),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StartForm {
    csrf: String,
    request: String,
    scenario: String,
}

async fn start(
    State(pool): State<PgPool>,
    model: Option<Extension<ConversationModel>>,
    Path(code): Path<String>,
    headers: HeaderMap,
    Form(form): Form<StartForm>,
) -> Result<Response> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    authoring::validate_form_key(&form.csrf, &start_csrf(token))?;
    let Some(Extension(model)) = model else {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    };
    let request = editorial::canonical_id(&form.request)?;
    let chosen = scenario(&form.scenario).ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    let status: String =
        sqlx::query_scalar("SELECT workspace.start_conversation($1,$2::uuid,$3,$4,$5,$6,$7,$8)")
            .bind(token)
            .bind(&request)
            .bind(chosen.id)
            .bind(chosen.target)
            .bind(chosen.native())
            .bind(chosen.opening)
            .bind(chosen.opening_translation)
            .bind(&model.0)
            .fetch_one(&pool)
            .await
            .map_err(catalog_admin::database_error)?;
    match status.as_str() {
        "created" | "replayed" => {
            Ok(Redirect::to(&format!("/{code}/conversation/{request}")).into_response())
        }
        status => Err(status_error(status)),
    }
}

#[derive(Deserialize)]
struct StoredTurn {
    turn: String,
    ordinal: i16,
    input_kind: String,
    state: String,
    learner_text: Option<String>,
    speech_seconds: Option<f32>,
    reply: Option<PartnerReply>,
    failure: Option<String>,
    card: Option<String>,
}

#[derive(Deserialize)]
struct Stored {
    status: String,
    session: Option<String>,
    scenario: Option<String>,
    target_locale: Option<String>,
    opening: Option<String>,
    opening_translation: Option<String>,
    ended_at: Option<String>,
    #[serde(default)]
    turns: Vec<StoredTurn>,
}

async fn read(pool: &PgPool, token: &str, session: &str) -> Result<Stored> {
    let raw: String = sqlx::query_scalar("SELECT workspace.read_conversation($1,$2::uuid)::text")
        .bind(token)
        .bind(session)
        .fetch_one(pool)
        .await
        .map_err(catalog_admin::database_error)?;
    let stored: Stored = serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if stored.status != "ok" {
        return Err(status_error(&stored.status));
    }
    Ok(stored)
}

async fn open(
    State(pool): State<PgPool>,
    Extension(transcription): Extension<SpeechTranscription>,
    Path((code, session)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let session = editorial::canonical_id(&session)?;
    let stored = read(&pool, token, &session).await?;
    let ended = stored.ended_at.is_some();
    // The running summary sits beside the thread; it is final once ended.
    let records: Vec<TurnRecord> = stored
        .turns
        .iter()
        .filter_map(|turn| {
            Some(TurnRecord {
                learner_text: turn.learner_text.clone()?,
                speech_seconds: turn.speech_seconds,
                reply: turn.reply.clone()?,
            })
        })
        .collect();
    let summary = (!records.is_empty()).then(|| summarize(&records));
    let turns = stored
        .turns
        .into_iter()
        .map(|turn| TurnView {
            card_request: card_request(&turn.turn),
            turn: turn.turn,
            ordinal: turn.ordinal,
            input_kind: turn.input_kind,
            state: turn.state,
            learner_text: turn.learner_text,
            reply: turn.reply,
            failure: turn.failure,
            speech_seconds: turn.speech_seconds,
            card: turn.card,
        })
        .collect();
    Ok(render(
        lang,
        Page::Conversation(Box::new(ConversationPage {
            turn_csrf: session_csrf(token, &session, "turns"),
            end_csrf: session_csrf(token, &session, "end"),
            delete_csrf: session_csrf(token, &session, "delete"),
            card_csrf: session_csrf(token, &session, "card"),
            session: stored.session.unwrap_or(session),
            scenario: stored.scenario.unwrap_or_default(),
            target_locale: stored.target_locale.unwrap_or_default(),
            opening: stored.opening.unwrap_or_default(),
            opening_translation: stored.opening_translation.unwrap_or_default(),
            ended,
            turns,
            summary,
            voice: transcription.enabled(),
            request: Uuid::new_v4().to_string(),
        })),
    ))
}

#[derive(Default)]
struct TurnUpload {
    csrf: String,
    request: String,
    text: Option<String>,
    consent: bool,
    audio: Option<Vec<u8>>,
    content_type: Option<&'static str>,
}

async fn read_turn(mut form: Multipart) -> Result<TurnUpload> {
    let mut upload = TurnUpload::default();
    while let Some(field) = form
        .next_field()
        .await
        .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?
    {
        let name = field.name().unwrap_or_default().to_owned();
        if name == "audio" {
            upload.content_type = audio_type(field.content_type(), field.file_name());
            let bytes = field
                .bytes()
                .await
                .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
            if bytes.len() > AUDIO_LIMIT {
                return Err(StatusCode::PAYLOAD_TOO_LARGE);
            }
            upload.audio = Some(bytes.to_vec());
            continue;
        }
        let text = field
            .text()
            .await
            .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
        match name.as_str() {
            "csrf" => upload.csrf = text,
            "request" => upload.request = text,
            "text" => upload.text = Some(text),
            "consent" => upload.consent = text == "1",
            _ => return Err(StatusCode::UNPROCESSABLE_ENTITY),
        }
    }
    Ok(upload)
}

async fn turn(
    State(pool): State<PgPool>,
    Extension(transcription): Extension<SpeechTranscription>,
    Path((code, session)): Path<(String, String)>,
    headers: HeaderMap,
    form: Multipart,
) -> Result<Response> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let session = editorial::canonical_id(&session)?;
    let upload = read_turn(form).await?;
    authoring::validate_form_key(&upload.csrf, &session_csrf(token, &session, "turns"))?;
    let request = editorial::canonical_id(&upload.request)?;
    let (text, audio, content_type) = match (upload.text, upload.audio) {
        (Some(text), None) => (Some(text.trim().to_owned()), None, None),
        (None, Some(audio)) if !audio.is_empty() => {
            if !transcription.enabled() {
                return Err(StatusCode::SERVICE_UNAVAILABLE);
            }
            if !upload.consent {
                return Err(StatusCode::UNPROCESSABLE_ENTITY);
            }
            let content_type = upload
                .content_type
                .ok_or(StatusCode::UNSUPPORTED_MEDIA_TYPE)?;
            (None, Some(audio), Some(content_type))
        }
        _ => return Err(StatusCode::UNPROCESSABLE_ENTITY),
    };
    let status: String = sqlx::query_scalar(
        "SELECT workspace.submit_conversation_turn($1,$2::uuid,$3::uuid,$4,$5,$6,$7)",
    )
    .bind(token)
    .bind(&session)
    .bind(&request)
    .bind(text)
    .bind(content_type)
    .bind(audio)
    .bind(upload.consent)
    .fetch_one(&pool)
    .await
    .map_err(catalog_admin::database_error)?;
    match status.as_str() {
        "created" | "replayed" => {
            Ok(Redirect::to(&format!("/{code}/conversation/{session}")).into_response())
        }
        status => Err(status_error(status)),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CsrfForm {
    csrf: String,
}

async fn end(
    State(pool): State<PgPool>,
    Path((code, session)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<CsrfForm>,
) -> Result<Response> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let session = editorial::canonical_id(&session)?;
    authoring::validate_form_key(&form.csrf, &session_csrf(token, &session, "end"))?;
    let status: String = sqlx::query_scalar("SELECT workspace.end_conversation($1,$2::uuid)")
        .bind(token)
        .bind(&session)
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?;
    match status.as_str() {
        "ended" | "replayed" => {
            Ok(Redirect::to(&format!("/{code}/conversation/{session}")).into_response())
        }
        status => Err(status_error(status)),
    }
}

async fn delete(
    State(pool): State<PgPool>,
    Path((code, session)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<CsrfForm>,
) -> Result<Response> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let session = editorial::canonical_id(&session)?;
    authoring::validate_form_key(&form.csrf, &session_csrf(token, &session, "delete"))?;
    let status: String = sqlx::query_scalar("SELECT workspace.delete_conversation($1,$2::uuid)")
        .bind(token)
        .bind(&session)
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?;
    match status.as_str() {
        "deleted" => Ok(Redirect::to(&format!("/{code}/conversation")).into_response()),
        status => Err(status_error(status)),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CardForm {
    csrf: String,
    card: String,
}

async fn card(
    State(pool): State<PgPool>,
    Path((code, session, turn)): Path<(String, String, String)>,
    headers: HeaderMap,
    Form(form): Form<CardForm>,
) -> Result<Response> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let session = editorial::canonical_id(&session)?;
    let turn = editorial::canonical_id(&turn)?;
    authoring::validate_form_key(&form.csrf, &session_csrf(token, &session, "card"))?;
    let card = editorial::canonical_id(&form.card)?;
    let stored = read(&pool, token, &session).await?;
    let target = stored.target_locale.unwrap_or_default();
    let correction = stored
        .turns
        .into_iter()
        .find(|stored| stored.turn == turn)
        .and_then(|stored| stored.reply)
        .and_then(|reply| reply.correction)
        .ok_or(StatusCode::NOT_FOUND)?;
    let (question, answer) = correction_card(&target, &correction);
    let status: String =
        sqlx::query_scalar("SELECT memory.create_conversation_card($1,$2::uuid,$3::uuid,$4,$5,$6)")
            .bind(token)
            .bind(&turn)
            .bind(&card)
            .bind(question)
            .bind(answer)
            .bind(CARD_RETENTION)
            .fetch_one(&pool)
            .await
            .map_err(catalog_admin::database_error)?;
    match status.as_str() {
        "created" | "replayed" => {
            Ok(Redirect::to(&format!("/{code}/conversation/{session}")).into_response())
        }
        status => Err(status_error(status)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_requests_are_stable_version_5_style_uuids() {
        let first = card_request("2a6f0a1e-0000-4000-8000-000000000001");
        assert_eq!(first, card_request("2a6f0a1e-0000-4000-8000-000000000001"));
        assert_ne!(first, card_request("2a6f0a1e-0000-4000-8000-000000000002"));
        assert!(editorial::canonical_id(&first).is_ok());
    }

    #[test]
    fn errors_map_to_statuses() {
        assert_eq!(status_error("busy"), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(status_error("ended"), StatusCode::CONFLICT);
        assert_eq!(status_error("unavailable"), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(status_error("unauthenticated"), StatusCode::UNAUTHORIZED);
    }
}
