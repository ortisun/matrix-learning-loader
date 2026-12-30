//! The speaking coach (ADR 0026): upload a recording with consent, list
//! recordings, and analyse a transcription with `learning_domain::speech`.
//! The speech-transcription worker sends the audio to the model.

use super::{authoring, catalog_admin, editorial, locale, notebook, render, session_token};
use axum::{
    Extension, Form, Router,
    extract::{DefaultBodyLimit, Multipart, Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use learning_domain::{
    course::LivePractice,
    speech::{Word, analyze, transcript},
};
use learning_web::{
    Page,
    speaking_page::{RecordingPage, RecordingSummary, SpeakingPage},
};
use serde::Deserialize;
use sqlx::PgPool;
use uuid::Uuid;

type Result<T> = std::result::Result<T, StatusCode>;

const AUDIO_LIMIT: usize = 10 * 1024 * 1024;

/// Whether the speech-transcription worker runs for this deployment.
#[derive(Clone, Copy)]
pub(super) struct SpeechTranscription(bool);

impl SpeechTranscription {
    pub(super) fn from_environment() -> std::result::Result<Self, &'static str> {
        match std::env::var("SPEECH_TRANSCRIPTION_ENABLED").as_deref() {
            Err(_) | Ok("false") => Ok(Self(false)),
            Ok("true") => Ok(Self(true)),
            Ok(_) => Err("SPEECH_TRANSCRIPTION_ENABLED must be true or false"),
        }
    }

    pub(super) fn enabled(&self) -> bool {
        self.0
    }
}

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/speaking", get(list).post(upload))
        .route("/{locale}/speaking/{recording}", get(open))
        .route("/{locale}/speaking/{recording}/delete", post(delete))
        .layer(DefaultBodyLimit::max(AUDIO_LIMIT + 64 * 1024))
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

fn upload_csrf(token: &str) -> String {
    notebook::form_key(token, "speaking")
}

fn delete_csrf(token: &str, recording: &str) -> String {
    notebook::form_key(token, &format!("speaking/{recording}/delete"))
}

fn status_error(status: &str) -> StatusCode {
    match status {
        "restricted" => StatusCode::FORBIDDEN,
        "not_found" => StatusCode::NOT_FOUND,
        "conflict" => StatusCode::CONFLICT,
        "invalid" => StatusCode::UNPROCESSABLE_ENTITY,
        "busy" => StatusCode::TOO_MANY_REQUESTS,
        _ => StatusCode::UNAUTHORIZED,
    }
}

/// The audio type the transcription model accepts, from the part's declared
/// type or, failing that, its file extension.
pub(super) fn audio_type(declared: Option<&str>, file_name: Option<&str>) -> Option<&'static str> {
    let essence = declared
        .map(|value| {
            value
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase()
        })
        .unwrap_or_default();
    let by_type = match essence.as_str() {
        "audio/webm" | "video/webm" => Some("audio/webm"),
        "audio/ogg" | "application/ogg" => Some("audio/ogg"),
        "audio/mp4" | "video/mp4" => Some("audio/mp4"),
        "audio/mpeg" | "audio/mp3" => Some("audio/mpeg"),
        "audio/wav" | "audio/wave" | "audio/vnd.wave" => Some("audio/wav"),
        "audio/x-wav" => Some("audio/x-wav"),
        "audio/x-m4a" | "audio/m4a" => Some("audio/x-m4a"),
        _ => None,
    };
    by_type.or_else(|| {
        let extension = file_name?.rsplit_once('.')?.1.to_ascii_lowercase();
        match extension.as_str() {
            "webm" => Some("audio/webm"),
            "ogg" | "oga" => Some("audio/ogg"),
            "mp4" => Some("audio/mp4"),
            "mp3" | "mpga" | "mpeg" => Some("audio/mpeg"),
            "wav" => Some("audio/wav"),
            "m4a" => Some("audio/x-m4a"),
            _ => None,
        }
    })
}

#[derive(Deserialize)]
struct Listing {
    status: String,
    #[serde(default)]
    recordings: Vec<RecordingSummary>,
}

async fn list(
    State(pool): State<PgPool>,
    Extension(transcription): Extension<SpeechTranscription>,
    Path(code): Path<String>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let raw: String = sqlx::query_scalar("SELECT workspace.speech_recordings($1)::text")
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
        Page::Speaking(Box::new(SpeakingPage {
            enabled: transcription.0,
            course: super::courses::practice_course(&pool, LivePractice::Speaking).await,
            recordings: listing.recordings,
            request: Uuid::new_v4().to_string(),
            csrf: upload_csrf(token),
        })),
    ))
}

#[derive(Default)]
struct Upload {
    csrf: String,
    request: String,
    title: String,
    language: String,
    consent: bool,
    audio: Vec<u8>,
    content_type: Option<&'static str>,
}

async fn read_upload(mut form: Multipart) -> Result<Upload> {
    let mut upload = Upload::default();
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
            upload.audio = bytes.to_vec();
            continue;
        }
        let text = field
            .text()
            .await
            .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
        match name.as_str() {
            "csrf" => upload.csrf = text,
            "request" => upload.request = text,
            "title" => upload.title = text,
            "language" => upload.language = text,
            "consent" => upload.consent = text == "1",
            _ => return Err(StatusCode::UNPROCESSABLE_ENTITY),
        }
    }
    Ok(upload)
}

async fn upload(
    State(pool): State<PgPool>,
    Extension(transcription): Extension<SpeechTranscription>,
    Path(code): Path<String>,
    headers: HeaderMap,
    form: Multipart,
) -> Result<Response> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    if !transcription.0 {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    let upload = read_upload(form).await?;
    authoring::validate_form_key(&upload.csrf, &upload_csrf(token))?;
    let request = editorial::canonical_id(&upload.request)?;
    let content_type = upload
        .content_type
        .ok_or(StatusCode::UNSUPPORTED_MEDIA_TYPE)?;
    if !upload.consent || upload.audio.is_empty() {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let status: String =
        sqlx::query_scalar("SELECT workspace.submit_speech_recording($1,$2::uuid,$3,$4,$5,$6)")
            .bind(token)
            .bind(&request)
            .bind(upload.title.trim())
            .bind(&upload.language)
            .bind(content_type)
            .bind(&upload.audio)
            .fetch_one(&pool)
            .await
            .map_err(catalog_admin::database_error)?;
    match status.as_str() {
        "created" | "replayed" => {
            Ok(Redirect::to(&format!("/{code}/speaking/{request}")).into_response())
        }
        status => Err(status_error(status)),
    }
}

#[derive(Deserialize)]
struct Stored {
    status: String,
    recording: Option<String>,
    title: Option<String>,
    locale: Option<String>,
    state: Option<String>,
    words: Option<Vec<Word>>,
    transcript: Option<String>,
    duration_seconds: Option<f32>,
    failure: Option<String>,
}

async fn open(
    State(pool): State<PgPool>,
    Path((code, recording)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let recording = editorial::canonical_id(&recording)?;
    let raw: String =
        sqlx::query_scalar("SELECT workspace.read_speech_recording($1,$2::uuid)::text")
            .bind(token)
            .bind(&recording)
            .fetch_one(&pool)
            .await
            .map_err(catalog_admin::database_error)?;
    let stored: Stored = serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if stored.status != "ok" {
        return Err(status_error(&stored.status));
    }
    let speech_locale = stored.locale.unwrap_or_default();
    let pieces = stored
        .words
        .as_ref()
        .map(|words| transcript(&speech_locale, words))
        .unwrap_or_default();
    let analysis = stored.words.as_ref().map(|words| {
        analyze(
            &speech_locale,
            words,
            stored.duration_seconds.unwrap_or(0.0),
        )
    });
    Ok(render(
        lang,
        Page::SpeakingRecording(Box::new(RecordingPage {
            delete_csrf: delete_csrf(token, &recording),
            recording: stored.recording.unwrap_or(recording),
            title: stored.title.unwrap_or_default(),
            locale: speech_locale,
            state: stored.state.unwrap_or_default(),
            transcript: stored.transcript,
            failure: stored.failure,
            analysis,
            pieces,
        })),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeleteForm {
    csrf: String,
}

async fn delete(
    State(pool): State<PgPool>,
    Path((code, recording)): Path<(String, String)>,
    headers: HeaderMap,
    Form(form): Form<DeleteForm>,
) -> Result<Response> {
    locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let recording = editorial::canonical_id(&recording)?;
    authoring::validate_form_key(&form.csrf, &delete_csrf(token, &recording))?;
    let status: String =
        sqlx::query_scalar("SELECT workspace.delete_speech_recording($1,$2::uuid)")
            .bind(token)
            .bind(&recording)
            .fetch_one(&pool)
            .await
            .map_err(catalog_admin::database_error)?;
    match status.as_str() {
        "deleted" => Ok(Redirect::to(&format!("/{code}/speaking")).into_response()),
        status => Err(status_error(status)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_types_come_from_the_part_or_the_file_name() {
        assert_eq!(
            audio_type(Some("audio/webm;codecs=opus"), None),
            Some("audio/webm")
        );
        assert_eq!(
            audio_type(Some("video/webm"), Some("a.webm")),
            Some("audio/webm")
        );
        assert_eq!(
            audio_type(Some("application/octet-stream"), Some("talk.M4A")),
            Some("audio/x-m4a")
        );
        assert_eq!(audio_type(None, Some("talk.mp3")), Some("audio/mpeg"));
        assert_eq!(audio_type(Some("text/plain"), Some("notes.txt")), None);
    }
}
