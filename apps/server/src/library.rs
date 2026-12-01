use super::{
    authoring, editorial,
    generation::{self, GenerationModel},
    notebook, render, retrieval_evidence, search, session_token,
};
use axum::{
    Extension, Form, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use learning_domain::retrieval::validate_question;
use learning_web::{
    Locale, Page,
    library::{LibraryPassage, LibraryResult, LibraryView},
};
use serde::Deserialize;
use sqlx::PgPool;
use uuid::Builder;

type Result<T> = std::result::Result<T, StatusCode>;

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route(
            "/{locale}/library",
            get(open).post(find).layer(DefaultBodyLimit::max(8192)),
        )
        .route("/{locale}/library/evidence/{id}", get(saved_sources))
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LibrarySearch {
    csrf: String,
    request_id: String,
    question: String,
}

fn search_key(token: &str, locale: Locale, request_id: &str) -> String {
    authoring::form_key(token, "library-search", locale.code(), request_id)
}

fn saved_path(locale: Locale, id: &str) -> String {
    format!("/{}/library/evidence/{id}", locale.code())
}

pub(super) fn new_request_id() -> Result<String> {
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    Ok(Builder::from_random_bytes(random).into_uuid().to_string())
}

fn library_page(
    locale: Locale,
    token: &str,
    question: String,
    result: Option<LibraryResult>,
    invalid_question: bool,
) -> Result<Response> {
    let request_id = new_request_id()?;
    let view = LibraryView {
        csrf: search_key(token, locale, &request_id),
        request_id,
        question,
        result,
        invalid_question,
    };
    let response = render(locale, Page::Library(Box::new(view)));
    if invalid_question {
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, response).into_response());
    }
    Ok(response)
}

async fn open(Path(code): Path<String>, headers: HeaderMap) -> Result<Response> {
    let locale = super::locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    library_page(locale, token, String::new(), None, false)
}

async fn find(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    graph: Option<Extension<search::GraphSearch>>,
    semantic: Option<Extension<search::SemanticSearch>>,
    generation: Option<Extension<GenerationModel>>,
    headers: HeaderMap,
    Form(form): Form<LibrarySearch>,
) -> Result<Response> {
    let locale = super::locale(&code)?;
    let token = retrieval_evidence::same_origin_token(&headers)?;
    let id = editorial::canonical_id(&form.request_id).map_err(|_| StatusCode::FORBIDDEN)?;
    authoring::validate_form_key(&form.csrf, &search_key(token, locale, &id))?;
    let question = form.question.trim();
    if validate_question(question).is_err() {
        return library_page(
            locale,
            token,
            form.question
                .chars()
                .filter(|character| *character != '\0')
                .take(512)
                .collect(),
            None,
            true,
        );
    }

    let stored = retrieval_evidence::capture_or_replay(
        &pool,
        token,
        &id,
        graph.as_ref().map(|extension| &extension.0),
        semantic.as_ref().map(|extension| &extension.0),
        search::SearchQuery::in_language(question.to_owned(), locale),
    )
    .await?;
    match stored.status.as_str() {
        "found" | "replayed" => return Ok(Redirect::to(&saved_path(locale, &id)).into_response()),
        "created" => (),
        status => return Err(retrieval_evidence::evidence_error(status)),
    }

    let context = retrieval_evidence::load_context(&pool, token, &id).await?;
    let passages = context
        .answer(question)?
        .passages
        .into_iter()
        .map(|passage| {
            source_view(
                locale,
                passage.kind,
                passage.source_id,
                passage.citation,
                passage.title,
                passage.text,
            )
        })
        .collect();
    let result = LibraryResult {
        can_generate: context.has_public_lessons()
            && generation::model_available(
                &pool,
                generation.as_ref().map(|Extension(model)| model),
            )
            .await,
        evidence_id: context.evidence_id,
        passages,
        source_preview: false,
    };
    library_page(locale, token, question.to_owned(), Some(result), false)
}

async fn saved_sources(
    State(pool): State<PgPool>,
    Path((code, id)): Path<(String, String)>,
    generation: Option<Extension<GenerationModel>>,
    headers: HeaderMap,
) -> Result<Response> {
    let locale = super::locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let id = editorial::canonical_id(&id)?;
    let context = retrieval_evidence::load_context(&pool, token, &id).await?;
    if context.locale != locale.code() {
        return Ok(
            Redirect::to(&format!("/{}/library/evidence/{id}", context.locale)).into_response(),
        );
    }
    let passages = context
        .sources
        .iter()
        .map(|entry| {
            source_view(
                locale,
                entry.source.kind,
                &entry.source.source_id,
                &entry.citation,
                &entry.source.title,
                &entry.source.excerpt,
            )
        })
        .collect();
    let result = LibraryResult {
        can_generate: context.has_public_lessons()
            && generation::model_available(
                &pool,
                generation.as_ref().map(|Extension(model)| model),
            )
            .await,
        evidence_id: context.evidence_id,
        passages,
        source_preview: true,
    };
    library_page(locale, token, String::new(), Some(result), false)
}

fn source_view(
    locale: Locale,
    kind: search::SourceKind,
    id: &str,
    citation: &str,
    title: &str,
    text: &str,
) -> LibraryPassage {
    let is_note = kind == search::SourceKind::Note;
    LibraryPassage {
        citation: citation.to_owned(),
        title: title.to_owned(),
        text: text.to_owned(),
        is_note,
        href: (!is_note).then(|| format!("/{}/lessons/{id}", locale.code())),
    }
}
