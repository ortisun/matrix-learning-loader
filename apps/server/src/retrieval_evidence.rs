use super::{catalog_admin, editorial, notebook, search, session_token};
use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use learning_domain::retrieval;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

type Result<T> = std::result::Result<T, StatusCode>;

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route(
            "/api/retrieval/evidence-sets",
            post(create).layer(DefaultBodyLimit::max(16 * 1024)),
        )
        .route(
            "/api/retrieval/evidence-sets/{id}",
            get(read).delete(remove),
        )
        .route("/api/retrieval/evidence-sets/{id}/context", get(context))
        .route(
            "/api/retrieval/evidence-sets/{id}/passages",
            post(passages).layer(DefaultBodyLimit::max(8192)),
        )
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateEvidence {
    request_id: String,
    search: search::SearchQuery,
}

#[derive(Deserialize)]
pub(super) struct StoredEvidence {
    pub status: String,
    evidence: Option<Value>,
}

#[derive(Deserialize)]
struct ContextRead {
    status: String,
    context: Option<ContextCandidates>,
}

#[derive(Deserialize)]
struct ContextCandidates {
    evidence_id: String,
    locale: String,
    captured_count: usize,
    sources: Vec<ContextCandidate>,
}

#[derive(Serialize)]
pub(super) struct RetrievalContext {
    pub evidence_id: String,
    pub locale: String,
    policy: &'static str,
    characters: usize,
    omitted: usize,
    pub sources: Vec<ContextSource>,
    #[serde(skip)]
    has_public_lessons: bool,
}

#[derive(Serialize)]
pub(super) struct ContextSource {
    pub citation: String,
    #[serde(flatten)]
    pub source: ContextCandidate,
}

#[derive(Deserialize, Serialize)]
pub(super) struct ContextCandidate {
    rank: u8,
    pub kind: search::SourceKind,
    pub source_id: String,
    revision: i32,
    content_hash: String,
    graph_path: Option<search::GraphPath>,
    pub title: String,
    pub excerpt: String,
    truncated: bool,
}

impl ContextCandidates {
    fn assemble(self) -> Option<RetrievalContext> {
        const CONTEXT_CHARACTER_BUDGET: usize = 16_000;
        let mut characters = 0;
        let mut sources = Vec::with_capacity(self.sources.len());
        let has_public_lessons = self
            .sources
            .iter()
            .any(|source| source.kind == search::SourceKind::Lesson);
        for mut source in self.sources {
            let remaining = CONTEXT_CHARACTER_BUDGET - characters;
            let title_length = source.title.chars().count();
            let minimum = title_length + usize::from(!source.excerpt.is_empty());
            if minimum > remaining {
                break;
            }
            let excerpt_budget = remaining - title_length;
            if let Some((offset, _)) = source.excerpt.char_indices().nth(excerpt_budget) {
                source.excerpt.truncate(offset);
                source.truncated = true;
            }
            characters += title_length + source.excerpt.chars().count();
            sources.push(ContextSource {
                citation: format!("S{}", source.rank),
                source,
            });
        }
        Some(RetrievalContext {
            evidence_id: self.evidence_id,
            locale: self.locale,
            policy: "ranked-prefix/1",
            characters,
            omitted: self.captured_count.checked_sub(sources.len())?,
            sources,
            has_public_lessons,
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PassageRequest {
    question: String,
}

#[derive(Serialize)]
pub(super) struct PassageAnswer<'a> {
    evidence_id: &'a str,
    context_policy: &'static str,
    policy: &'static str,
    status: &'static str,
    pub passages: Vec<CitedPassage<'a>>,
}

#[derive(Serialize)]
pub(super) struct CitedPassage<'a> {
    pub citation: &'a str,
    pub kind: search::SourceKind,
    pub source_id: &'a str,
    revision: i32,
    content_hash: &'a str,
    pub title: &'a str,
    pub text: &'a str,
    start: usize,
    end: usize,
}

impl RetrievalContext {
    pub(super) fn has_public_lessons(&self) -> bool {
        self.has_public_lessons
    }

    pub(super) fn answer(&self, question: &str) -> Result<PassageAnswer<'_>> {
        let sources: Vec<_> = self
            .sources
            .iter()
            .map(|entry| retrieval::Source {
                citation: &entry.citation,
                excerpt: &entry.source.excerpt,
            })
            .collect();
        let draft =
            retrieval::select_passages(question, &sources).map_err(|error| match error {
                retrieval::PassageError::InvalidQuestion => StatusCode::UNPROCESSABLE_ENTITY,
                _ => StatusCode::SERVICE_UNAVAILABLE,
            })?;
        let verified = retrieval::validate_passages(&draft, &sources)
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let passages = verified
            .into_iter()
            .map(|passage| {
                let source = &self
                    .sources
                    .iter()
                    .find(|entry| entry.citation == passage.citation)
                    .ok_or(StatusCode::SERVICE_UNAVAILABLE)?
                    .source;
                Ok(CitedPassage {
                    citation: passage.citation,
                    kind: source.kind,
                    source_id: &source.source_id,
                    revision: source.revision,
                    content_hash: &source.content_hash,
                    title: &source.title,
                    text: passage.text,
                    start: passage.start,
                    end: passage.end,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(PassageAnswer {
            evidence_id: &self.evidence_id,
            policy: "extractive-passages/1",
            context_policy: self.policy,
            status: if passages.is_empty() {
                "insufficient_evidence"
            } else {
                "found"
            },
            passages,
        })
    }
}

fn stored_response<T: serde::de::DeserializeOwned>(raw: &str) -> Result<T> {
    serde_json::from_str(raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)
}

fn evidence_response(stored: StoredEvidence) -> Result<Response> {
    let status = match stored.status.as_str() {
        "created" => StatusCode::CREATED,
        "replayed" | "found" => StatusCode::OK,
        status => return Err(evidence_error(status)),
    };
    let evidence = stored.evidence.ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    Ok((status, Json(evidence)).into_response())
}

pub(super) fn evidence_error(status: &str) -> StatusCode {
    match status {
        "invalid" => StatusCode::UNPROCESSABLE_ENTITY,
        "stale" => StatusCode::CONFLICT,
        "gone" => StatusCode::GONE,
        "not_found" => StatusCode::NOT_FOUND,
        "unauthenticated" => StatusCode::UNAUTHORIZED,
        "restricted" => StatusCode::LOCKED,
        _ => StatusCode::SERVICE_UNAVAILABLE,
    }
}

pub(super) fn same_origin_token(headers: &HeaderMap) -> Result<&str> {
    if let Some(site) = headers.get("sec-fetch-site")
        && !matches!(site.as_bytes(), b"same-origin" | b"none")
    {
        return Err(StatusCode::FORBIDDEN);
    }
    session_token(headers).ok_or(StatusCode::UNAUTHORIZED)
}

async fn load(pool: &PgPool, token: &str, id: &str) -> Result<StoredEvidence> {
    let raw: String = sqlx::query_scalar("SELECT retrieval.read_evidence_set($1,$2::uuid)::text")
        .bind(token)
        .bind(id)
        .fetch_one(pool)
        .await
        .map_err(catalog_admin::database_error)?;
    stored_response(&raw)
}

async fn create(
    State(pool): State<PgPool>,
    graph: Option<Extension<search::GraphSearch>>,
    semantic: Option<Extension<search::SemanticSearch>>,
    headers: HeaderMap,
    Json(request): Json<CreateEvidence>,
) -> Result<Response> {
    let token = same_origin_token(&headers)?;
    let id = Uuid::parse_str(&request.request_id)
        .map_err(|_| StatusCode::BAD_REQUEST)?
        .to_string();
    let stored = capture_or_replay(
        &pool,
        token,
        &id,
        graph.as_ref().map(|extension| &extension.0),
        semantic.as_ref().map(|extension| &extension.0),
        request.search,
    )
    .await?;
    evidence_response(stored)
}

pub(super) async fn capture_or_replay(
    pool: &PgPool,
    token: &str,
    id: &str,
    graph: Option<&search::GraphSearch>,
    semantic: Option<&search::SemanticSearch>,
    query: search::SearchQuery,
) -> Result<StoredEvidence> {
    let previous = load(pool, token, id).await?;
    if previous.status != "not_found" {
        return Ok(previous);
    }

    let manifest = search::capture_evidence(pool, token, graph, semantic, query).await?;
    let raw: String =
        sqlx::query_scalar("SELECT retrieval.save_evidence_set($1,$2::uuid,$3::jsonb)::text")
            .bind(token)
            .bind(id)
            .bind(manifest.to_string())
            .fetch_one(pool)
            .await
            .map_err(catalog_admin::database_error)?;
    stored_response(&raw)
}

async fn read(
    State(pool): State<PgPool>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Response> {
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    evidence_response(load(&pool, token, &editorial::canonical_id(&id)?).await?)
}

async fn context(
    State(pool): State<PgPool>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<RetrievalContext>> {
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let id = editorial::canonical_id(&id)?;
    Ok(Json(load_context(&pool, token, &id).await?))
}

pub(super) async fn load_context(pool: &PgPool, token: &str, id: &str) -> Result<RetrievalContext> {
    let raw: String =
        sqlx::query_scalar("SELECT retrieval.read_evidence_context($1,$2::uuid)::text")
            .bind(token)
            .bind(id)
            .fetch_one(pool)
            .await
            .map_err(catalog_admin::database_error)?;
    let result: ContextRead = stored_response(&raw)?;
    if result.status != "found" {
        return Err(evidence_error(&result.status));
    }
    result
        .context
        .and_then(ContextCandidates::assemble)
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)
}

async fn passages(
    State(pool): State<PgPool>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<PassageRequest>,
) -> Result<Response> {
    let token = same_origin_token(&headers)?;
    let id = editorial::canonical_id(&id)?;
    let context = load_context(&pool, token, &id).await?;
    Ok(Json(context.answer(&request.question)?).into_response())
}

async fn remove(
    State(pool): State<PgPool>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode> {
    let token = same_origin_token(&headers)?;
    let id = editorial::canonical_id(&id)?;
    let status: String = sqlx::query_scalar("SELECT retrieval.delete_evidence_set($1,$2::uuid)")
        .bind(token)
        .bind(id)
        .fetch_one(&pool)
        .await
        .map_err(catalog_admin::database_error)?;
    match status.as_str() {
        "deleted" => Ok(StatusCode::NO_CONTENT),
        status => Err(evidence_error(status)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(rank: u8, title: String, excerpt: String, truncated: bool) -> ContextCandidate {
        ContextCandidate {
            rank,
            kind: search::SourceKind::Lesson,
            source_id: format!("source-{rank}"),
            revision: 1,
            content_hash: "a".repeat(64),
            graph_path: None,
            title,
            excerpt,
            truncated,
        }
    }

    fn candidates(captured_count: usize, sources: Vec<ContextCandidate>) -> ContextCandidates {
        ContextCandidates {
            evidence_id: "evidence-id".to_owned(),
            locale: "pt-BR".to_owned(),
            captured_count,
            sources,
        }
    }

    #[test]
    fn clips_combined_context_at_a_unicode_character_boundary() {
        let raw = (1..=6)
            .map(|rank| candidate(rank, "é".repeat(256), "🧪".repeat(4096), false))
            .collect();
        let context = candidates(6, raw).assemble().unwrap();
        assert_eq!(context.policy, "ranked-prefix/1");
        assert_eq!(context.characters, 16_000);
        assert_eq!(context.omitted, 2);
        assert_eq!(context.sources.len(), 4);
        let last = &context.sources[3];
        assert_eq!(last.citation, "S4");
        assert_eq!(last.source.excerpt, "🧪".repeat(2688));
        assert!(last.source.truncated);
    }

    #[test]
    fn stops_at_the_first_source_whose_title_leaves_no_room_for_its_excerpt() {
        let mut raw: Vec<_> = (1..=3)
            .map(|rank| candidate(rank, "é".repeat(256), "a".repeat(4096), false))
            .collect();
        raw.push(candidate(4, "é".repeat(256), "b".repeat(2687), true));
        raw.push(candidate(5, "é".to_owned(), "b".to_owned(), false));
        raw.push(candidate(6, String::new(), "c".to_owned(), false));
        let context = candidates(6, raw).assemble().unwrap();
        assert_eq!(context.characters, 15_999);
        assert_eq!(context.omitted, 2);
        assert_eq!(context.sources.len(), 4);
        assert!(context.sources[3].source.truncated);
    }

    #[test]
    fn reports_database_omissions_and_empty_evidence() {
        let raw = (1..=8)
            .map(|rank| candidate(rank, "title".to_owned(), "excerpt".to_owned(), false))
            .collect();
        let context = candidates(9, raw).assemble().unwrap();
        assert_eq!(context.characters, 96);
        assert_eq!(context.omitted, 1);
        assert_eq!(context.sources[7].citation, "S8");

        let context = candidates(0, Vec::new()).assemble().unwrap();
        assert_eq!(context.characters, 0);
        assert_eq!(context.omitted, 0);
        assert!(context.sources.is_empty());
    }

    #[test]
    fn detects_generation_sources_outside_the_extractive_display_budget() {
        let notes = || {
            (1..=4)
                .map(|rank| {
                    let mut source = candidate(rank, "Note".repeat(64), "a".repeat(4096), false);
                    source.kind = search::SourceKind::Note;
                    source
                })
                .collect::<Vec<_>>()
        };
        assert!(
            !candidates(4, notes())
                .assemble()
                .unwrap()
                .has_public_lessons()
        );
        let mut raw = notes();
        raw.push(candidate(
            5,
            "Public source".to_owned(),
            "Quoted lesson".to_owned(),
            false,
        ));
        let context = candidates(5, raw).assemble().unwrap();
        assert!(context.has_public_lessons());
        assert_eq!(context.sources.len(), 4);
        let serialized = serde_json::to_value(&context).unwrap();
        assert!(serialized.get("has_public_lessons").is_none());
    }
}
