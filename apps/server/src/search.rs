use super::{notebook, session_token};
use axum::{
    Extension, Json,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use learning_web::Locale;
use semantic_embeddings::Deployment;
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Row, postgres::PgRow};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};
use tokio::sync::Semaphore;

const MAX_RESULTS: i32 = 20;
const MAX_QUERY_CHARS: usize = 2_000;
const MAX_CANDIDATES: i32 = 50;
const MAX_GRAPH_SEEDS: usize = 10;
const RRF_CONSTANT: f64 = 60.0;

#[derive(Clone)]
pub(super) struct GraphSearch;

#[derive(Clone)]
pub(super) struct SemanticSearch {
    deployment: Deployment,
    gates: Arc<Semaphore>,
}

impl SemanticSearch {
    pub fn new(deployment: Deployment) -> Self {
        Self {
            deployment,
            gates: Arc::new(Semaphore::new(2)),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SearchQuery {
    query: String,
    locale: String,
    program: Option<String>,
    curriculum: Option<String>,
    limit: Option<i32>,
}

impl SearchQuery {
    pub(super) fn in_language(query: String, locale: Locale) -> Self {
        Self {
            query,
            locale: locale.code().to_owned(),
            program: None,
            curriculum: None,
            limit: None,
        }
    }
}

#[derive(Clone, Copy, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum SourceKind {
    Lesson,
    Note,
}

#[derive(Serialize)]
struct SearchHit {
    kind: SourceKind,
    source_id: String,
    revision: i32,
    title: String,
    excerpt: String,
    href: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    graph_path: Option<GraphPath>,
    matched_via: Vec<Channel>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct GraphPath {
    anchor_edition_id: String,
    program_id: String,
    curriculum_version: String,
    objectives: Vec<String>,
    prerequisite_release: Option<Release>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Release {
    revision: i32,
    material_digest: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Channel {
    Lexical,
    Graph,
    Semantic,
}

#[derive(Serialize)]
struct SearchResponse {
    channels: Channels,
    hits: Vec<SearchHit>,
}

#[derive(Serialize)]
struct Channels {
    lexical: bool,
    semantic: bool,
    graph: bool,
}

#[derive(Serialize)]
struct CaptureChannels {
    lexical: bool,
    graph: bool,
    semantic: bool,
}

#[derive(Serialize)]
struct ChannelRank {
    channel: Channel,
    rank: usize,
}

struct RankedHit {
    hit: SearchHit,
    content_hash: Option<String>,
    channel_ranks: Vec<ChannelRank>,
}

struct SearchRun {
    locale: Locale,
    channels: Channels,
    embedding_model_id: Option<String>,
    embedding_model_digest: Option<String>,
    ranked: Vec<RankedHit>,
}

#[derive(Serialize)]
struct CaptureItem {
    kind: SourceKind,
    source_id: String,
    revision: i32,
    content_hash: String,
    channel_ranks: Vec<ChannelRank>,
    graph_path: Option<GraphPath>,
}

#[derive(Serialize)]
struct CaptureEvidence {
    locale: String,
    program: Option<String>,
    curriculum: Option<String>,
    channels: CaptureChannels,
    embedding_model_id: Option<String>,
    embedding_model_digest: Option<String>,
    items: Vec<CaptureItem>,
}

pub(super) async fn find(
    State(pool): State<PgPool>,
    graph: Option<Extension<GraphSearch>>,
    semantic: Option<Extension<SemanticSearch>>,
    headers: HeaderMap,
    Json(input): Json<SearchQuery>,
) -> Result<Response, StatusCode> {
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let result = run_search(
        &pool,
        token,
        graph.as_ref().map(|extension| &extension.0),
        semantic.as_ref().map(|extension| &extension.0),
        &input,
        false,
    )
    .await?;
    Ok(notebook::private(
        Json(SearchResponse {
            channels: result.channels,
            hits: result
                .ranked
                .into_iter()
                .map(|candidate| candidate.hit)
                .collect(),
        })
        .into_response(),
    ))
}

pub(super) async fn capture_evidence(
    pool: &PgPool,
    token: &str,
    graph: Option<&GraphSearch>,
    semantic: Option<&SemanticSearch>,
    input: SearchQuery,
) -> Result<serde_json::Value, StatusCode> {
    let result = run_search(pool, token, graph, semantic, &input, true).await?;
    capture_value(input, result)
}

async fn run_search(
    pool: &PgPool,
    token: &str,
    graph: Option<&GraphSearch>,
    semantic: Option<&SemanticSearch>,
    input: &SearchQuery,
    capture: bool,
) -> Result<SearchRun, StatusCode> {
    let locale = Locale::parse(&input.locale).ok_or(StatusCode::BAD_REQUEST)?;
    let query = input.query.trim();
    let limit = input.limit.unwrap_or(MAX_RESULTS);
    if query.is_empty()
        || query.chars().count() > MAX_QUERY_CHARS
        || !(1..=MAX_RESULTS).contains(&limit)
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut tx = notebook::scoped(pool, token).await?;
    let embedding = if let Some(search) = semantic
        && let Ok(_permit) = search.gates.try_acquire()
    {
        // Validate the session before any inference and release the pool slot while waiting.
        tx.commit()
            .await
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let needle = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            search.deployment.embedder.query(query),
        )
        .await
        .ok()
        .and_then(Result::ok);
        tx = notebook::scoped(pool, token).await?;
        needle.map(|vector| {
            (
                search.deployment.model_id.clone(),
                search.deployment.embedder.model_digest().to_owned(),
                vector,
            )
        })
    } else {
        None
    };
    macro_rules! source_query {
        ($prefix:literal, $suffix:literal) => {
            if capture {
                concat!(
                    $prefix,
                    "retrieval.lesson_embedding_input_hash(s.title,s.body)",
                    $suffix
                )
            } else {
                concat!($prefix, "NULL::text", $suffix)
            }
        };
    }
    let lexical_query = source_query!(
        "SELECT s.kind,s.source_id::text,s.revision,s.edition_id::text,s.title,
                left(s.body,240) AS excerpt,",
        " AS content_hash
         FROM retrieval.lexical_candidates($1,$2,$3,$4,$5) AS candidate
         JOIN retrieval.authorized_source s USING(kind,source_id,revision)
         ORDER BY candidate.score DESC,s.kind,s.source_id"
    );
    let rows = sqlx::query(lexical_query)
        .bind(query)
        .bind(locale.code())
        .bind(&input.program)
        .bind(&input.curriculum)
        .bind(if graph.is_some() || embedding.is_some() {
            MAX_CANDIDATES
        } else {
            limit
        })
        .fetch_all(&mut *tx)
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let semantic_rows = if let Some((model, digest, vector)) = &embedding {
        let semantic_query = source_query!(
            "SELECT s.kind,s.source_id::text,s.revision,s.edition_id::text,s.title,
                    left(s.body,240) AS excerpt,",
            " AS content_hash
             FROM retrieval.embedding_configuration($1) AS configuration
             CROSS JOIN LATERAL retrieval.vector_candidates(
                 $1,$3::public.vector,$4,$5,$6,$7
             ) AS candidate
             JOIN retrieval.authorized_source s USING(kind,source_id,revision)
             WHERE configuration.provider_digest=$2
             ORDER BY candidate.distance,s.kind,s.source_id"
        );
        sqlx::query(semantic_query)
            .bind(model)
            .bind(digest)
            .bind(
                vector
                    .postgres_literal()
                    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?,
            )
            .bind(locale.code())
            .bind(&input.program)
            .bind(&input.curriculum)
            .bind(MAX_CANDIDATES)
            .fetch_all(&mut *tx)
            .await
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
    } else {
        Vec::new()
    };
    let graph_rows = if graph.is_some() && (!rows.is_empty() || !semantic_rows.is_empty()) {
        let mut seen = HashSet::new();
        let candidates = if rows.is_empty() {
            &semantic_rows
        } else {
            &rows
        };
        let seeds: Vec<String> = candidates
            .iter()
            .map(|row| row.get::<String, _>("edition_id"))
            .filter(|id| seen.insert(id.clone()))
            .take(MAX_GRAPH_SEEDS)
            .collect();
        let graph_query = source_query!(
            "SELECT s.kind,s.source_id::text,s.revision,s.edition_id::text,s.title,
                    left(s.body,240) AS excerpt,candidate.graph_path::text AS graph_path,
                    ",
            " AS content_hash
             FROM retrieval.related_edition_paths($1::text[]::uuid[],$2,$3)
                  WITH ORDINALITY AS candidate
             JOIN retrieval.authorized_source s
               ON s.kind='lesson' AND s.edition_id=candidate.edition_id AND s.revision=candidate.revision
             ORDER BY candidate.ordinality"
        );
        sqlx::query(graph_query)
            .bind(seeds)
            .bind(locale.code())
            .bind(MAX_CANDIDATES)
            .fetch_all(&mut *tx)
            .await
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
    } else {
        Vec::new()
    };
    tx.commit()
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let ranked = fuse(
        locale,
        &[
            (Channel::Lexical, &rows),
            (Channel::Semantic, &semantic_rows),
            (Channel::Graph, &graph_rows),
        ],
        limit as usize,
    )?;
    Ok(SearchRun {
        locale,
        channels: Channels {
            lexical: true,
            semantic: embedding.is_some(),
            graph: graph.is_some(),
        },
        embedding_model_id: embedding.as_ref().map(|(model, _, _)| model.clone()),
        embedding_model_digest: embedding.as_ref().map(|(_, digest, _)| digest.clone()),
        ranked,
    })
}

fn canonical_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn capture_value(input: SearchQuery, result: SearchRun) -> Result<serde_json::Value, StatusCode> {
    if result.embedding_model_id.is_some() != result.embedding_model_digest.is_some()
        || result
            .embedding_model_digest
            .as_deref()
            .is_some_and(|digest| !canonical_digest(digest))
    {
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    }
    let items = result
        .ranked
        .into_iter()
        .map(|candidate| {
            let content_hash = candidate
                .content_hash
                .filter(|hash| canonical_digest(hash))
                .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
            Ok::<CaptureItem, StatusCode>(CaptureItem {
                kind: candidate.hit.kind,
                source_id: candidate.hit.source_id,
                revision: candidate.hit.revision,
                content_hash,
                channel_ranks: candidate.channel_ranks,
                graph_path: candidate.hit.graph_path,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    serde_json::to_value(CaptureEvidence {
        locale: result.locale.code().to_owned(),
        program: input.program,
        curriculum: input.curriculum,
        channels: CaptureChannels {
            lexical: result.channels.lexical,
            graph: result.channels.graph,
            semantic: result.channels.semantic,
        },
        embedding_model_id: result.embedding_model_id,
        embedding_model_digest: result.embedding_model_digest,
        items,
    })
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

fn fuse(
    locale: Locale,
    channels: &[(Channel, &[PgRow])],
    limit: usize,
) -> Result<Vec<RankedHit>, StatusCode> {
    let mut by_source = HashMap::<(SourceKind, String), (f64, RankedHit)>::new();
    for &(channel, rows) in channels {
        let mut seen = HashSet::new();
        for (index, row) in rows.iter().enumerate() {
            let rank = index + 1;
            if rank > MAX_CANDIDATES as usize {
                return Err(StatusCode::INTERNAL_SERVER_ERROR);
            }
            let edition: String = row.get("edition_id");
            let mut href = format!("/{}/lessons/{edition}", locale.code());
            let kind = match row.get::<&str, _>("kind") {
                "lesson" => SourceKind::Lesson,
                "note" => {
                    href.push_str("/note");
                    SourceKind::Note
                }
                _ => return Err(StatusCode::INTERNAL_SERVER_ERROR),
            };
            let source_id: String = row.get("source_id");
            if !seen.insert((kind, source_id.clone())) {
                continue;
            }
            let row_hash = row
                .try_get::<Option<String>, _>("content_hash")
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            let graph_path = if channel == Channel::Graph {
                Some(
                    serde_json::from_str::<GraphPath>(
                        &row.try_get::<String, _>("graph_path")
                            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?,
                    )
                    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?,
                )
            } else {
                None
            };
            let (score, candidate) =
                by_source
                    .entry((kind, source_id.clone()))
                    .or_insert_with(|| {
                        (
                            0.,
                            RankedHit {
                                hit: SearchHit {
                                    kind,
                                    source_id,
                                    revision: row.get("revision"),
                                    title: row.get("title"),
                                    excerpt: row.get("excerpt"),
                                    href,
                                    graph_path: None,
                                    matched_via: Vec::new(),
                                },
                                content_hash: row_hash.clone(),
                                channel_ranks: Vec::new(),
                            },
                        )
                    });
            if let (Some(stored), Some(observed)) = (&candidate.content_hash, &row_hash)
                && stored != observed
            {
                return Err(StatusCode::INTERNAL_SERVER_ERROR);
            }
            if candidate.content_hash.is_none() {
                candidate.content_hash = row_hash;
            }
            *score += 1.0 / (RRF_CONSTANT + rank as f64);
            if graph_path.is_some() {
                candidate.hit.graph_path = graph_path;
            }
            candidate.hit.matched_via.push(channel);
            candidate.channel_ranks.push(ChannelRank { channel, rank });
        }
    }
    let mut ranked: Vec<_> = by_source.into_values().collect();
    ranked.sort_by(|(left, a), (right, b)| {
        right
            .total_cmp(left)
            .then_with(|| {
                b.hit
                    .matched_via
                    .contains(&Channel::Lexical)
                    .cmp(&a.hit.matched_via.contains(&Channel::Lexical))
            })
            .then_with(|| a.hit.kind.cmp(&b.hit.kind))
            .then_with(|| a.hit.source_id.cmp(&b.hit.source_id))
    });
    Ok(ranked
        .into_iter()
        .take(limit)
        .map(|(_, candidate)| candidate)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn graph_path_uses_the_public_provenance_shape() {
        let encoded = json!({
            "anchor_edition_id": "11111111-1111-4111-8111-111111111111",
            "program_id": "cks",
            "curriculum_version": "2026",
            "objectives": ["setup-5", "setup-1"],
            "prerequisite_release": {
                "revision": 3,
                "material_digest": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
            }
        });

        let path: GraphPath = serde_json::from_value(encoded.clone()).unwrap();
        assert_eq!(serde_json::to_value(path).unwrap(), encoded);
    }

    #[test]
    fn non_graph_hits_omit_graph_path() {
        let hit = SearchHit {
            kind: SourceKind::Lesson,
            source_id: "lesson".into(),
            revision: 1,
            title: "Lesson".into(),
            excerpt: "Excerpt".into(),
            href: "/en-US/lessons/11111111-1111-4111-8111-111111111111".into(),
            graph_path: None,
            matched_via: vec![Channel::Lexical],
        };

        assert!(
            serde_json::to_value(hit)
                .unwrap()
                .get("graph_path")
                .is_none()
        );
    }

    #[test]
    fn capture_shape_keeps_private_rank_and_model_provenance() {
        let input = SearchQuery {
            query: "admission".into(),
            locale: "en-US".into(),
            program: Some("cks".into()),
            curriculum: Some("1.37".into()),
            limit: Some(5),
        };
        let path = GraphPath {
            anchor_edition_id: "11111111-1111-4111-8111-111111111111".into(),
            program_id: "cks".into(),
            curriculum_version: "1.37".into(),
            objectives: vec!["setup-5".into(), "setup-1".into()],
            prerequisite_release: Some(Release {
                revision: 2,
                material_digest: "a".repeat(64),
            }),
        };
        let ranked = vec![RankedHit {
            hit: SearchHit {
                kind: SourceKind::Lesson,
                source_id: "22222222-2222-4222-8222-222222222222".into(),
                revision: 7,
                title: "Private title not captured".into(),
                excerpt: "Private excerpt not captured".into(),
                href: "/private-href-not-captured".into(),
                graph_path: Some(path.clone()),
                matched_via: vec![Channel::Lexical, Channel::Graph],
            },
            content_hash: Some("c".repeat(64)),
            channel_ranks: vec![
                ChannelRank {
                    channel: Channel::Lexical,
                    rank: 2,
                },
                ChannelRank {
                    channel: Channel::Graph,
                    rank: 1,
                },
            ],
        }];
        let captured = capture_value(
            input,
            SearchRun {
                locale: Locale::English,
                channels: Channels {
                    lexical: true,
                    semantic: true,
                    graph: true,
                },
                embedding_model_id: Some("pinned-model".into()),
                embedding_model_digest: Some("b".repeat(64)),
                ranked,
            },
        )
        .unwrap();

        assert_eq!(captured["locale"], "en-US");
        assert_eq!(captured["program"], "cks");
        assert_eq!(captured["curriculum"], "1.37");
        assert_eq!(
            captured["channels"],
            json!({"lexical": true, "graph": true, "semantic": true})
        );
        assert_eq!(captured["embedding_model_id"], "pinned-model");
        assert_eq!(captured["embedding_model_digest"], "b".repeat(64));
        assert_eq!(captured["items"][0]["kind"], "lesson");
        assert_eq!(captured["items"][0]["revision"], 7);
        assert_eq!(captured["items"][0]["content_hash"], "c".repeat(64));
        assert_eq!(
            captured["items"][0]["channel_ranks"],
            json!([
                {"channel": "lexical", "rank": 2},
                {"channel": "graph", "rank": 1}
            ])
        );
        assert_eq!(
            captured["items"][0]["graph_path"],
            serde_json::to_value(path).unwrap()
        );
        for private in ["title", "excerpt", "href", "matched_via"] {
            assert!(captured["items"][0].get(private).is_none());
        }
    }

    #[test]
    fn capture_rejects_missing_hash_or_unpaired_model_provenance() {
        let input = || SearchQuery {
            query: "query".into(),
            locale: "en-US".into(),
            program: None,
            curriculum: None,
            limit: None,
        };
        let run = |content_hash: Option<String>, model: Option<String>, digest: Option<String>| {
            SearchRun {
                locale: Locale::English,
                channels: Channels {
                    lexical: true,
                    semantic: model.is_some(),
                    graph: false,
                },
                embedding_model_id: model,
                embedding_model_digest: digest,
                ranked: vec![RankedHit {
                    hit: SearchHit {
                        kind: SourceKind::Note,
                        source_id: "33333333-3333-4333-8333-333333333333".into(),
                        revision: 1,
                        title: String::new(),
                        excerpt: String::new(),
                        href: String::new(),
                        graph_path: None,
                        matched_via: vec![Channel::Lexical],
                    },
                    content_hash,
                    channel_ranks: vec![ChannelRank {
                        channel: Channel::Lexical,
                        rank: 1,
                    }],
                }],
            }
        };

        assert_eq!(
            capture_value(input(), run(None, None, None)).unwrap_err(),
            StatusCode::INTERNAL_SERVER_ERROR
        );
        assert_eq!(
            capture_value(
                input(),
                run(Some("d".repeat(64)), Some("model".into()), None)
            )
            .unwrap_err(),
            StatusCode::INTERNAL_SERVER_ERROR
        );
    }
}
