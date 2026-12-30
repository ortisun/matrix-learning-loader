//! The knowledge map (`/{locale}/map`): every objective of one of the
//! learner's tracks with its mastery (latest answers to its questions), the
//! predicted recall of its reviewed cards on the chosen day, its lessons,
//! laboratory and prerequisites. `workspace.knowledge_map_outline` provides
//! the curriculum outline; `learning_domain::knowledge_map` classifies
//! the signals and picks the suggested path.

use super::{lesson_completion, locale, notebook, render, session_token, tracks};
use axum::{
    Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use fsrs::{FSRS, MemoryState};
use learning_domain::knowledge_map::{self, Horizon, Memory};
use learning_web::{
    Page,
    knowledge_map_page::{KnowledgeMapPage, MapDomain, MapTopic, MapTrack},
};
use serde::Deserialize;
use sqlx::PgPool;
use std::collections::{HashMap, HashSet};

type Result<T> = std::result::Result<T, StatusCode>;
/// A card of the track: objective, reviews, difficulty, stability, fast
/// stability, days since the last review, due by the chosen day, days until
/// due.
type CardRow = (
    String,
    i32,
    Option<f32>,
    Option<f32>,
    Option<f32>,
    Option<i32>,
    bool,
    i32,
);

pub(super) fn router() -> Router<PgPool> {
    Router::new()
        .route("/{locale}/map", get(open))
        .layer(axum::middleware::map_response(|response: Response| async {
            notebook::private(response)
        }))
}

/// `workspace.knowledge_map_outline`: the track's domains, objectives and
/// approved prerequisite edges.
#[derive(Deserialize)]
struct Outline {
    status: String,
    #[serde(default)]
    program: String,
    #[serde(default)]
    domains: Vec<OutlineDomain>,
    #[serde(default)]
    edges: Vec<OutlineEdge>,
}

#[derive(Deserialize)]
struct OutlineDomain {
    id: String,
    title: String,
    objectives: Vec<OutlineObjective>,
}

#[derive(Deserialize)]
struct OutlineObjective {
    id: String,
    competency: String,
}

#[derive(Deserialize)]
struct OutlineEdge {
    from: String,
    to: String,
}

#[derive(Deserialize)]
struct MapQuery {
    track: Option<String>,
    horizon: Option<String>,
    topic: Option<String>,
}

/// Topic ids are curriculum slugs: they go into links unescaped.
fn slug(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 120
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn db(_: sqlx::Error) -> StatusCode {
    StatusCode::SERVICE_UNAVAILABLE
}

async fn open(
    State(pool): State<PgPool>,
    Path(code): Path<String>,
    Query(query): Query<MapQuery>,
    headers: HeaderMap,
) -> Result<Response> {
    let lang = locale(&code)?;
    let token = session_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let listed = tracks::listing(&pool, token, lang).await?;
    let Some(track) = query
        .track
        .as_deref()
        .and_then(|key| listed.iter().find(|track| track.program == key))
        .or_else(|| listed.iter().find(|track| track.focus))
        .or_else(|| listed.first())
    else {
        return Ok(Redirect::to(&format!("/{code}/courses")).into_response());
    };
    let horizon = query
        .horizon
        .as_deref()
        .and_then(Horizon::parse)
        .filter(|horizon| horizon.days(track.days_left).is_some())
        .unwrap_or(Horizon::Today);
    let days = horizon.days(track.days_left).unwrap_or(0);
    let completed = lesson_completion::completed(&pool, token).await;

    let raw: String =
        sqlx::query_scalar("SELECT workspace.knowledge_map_outline($1,$2::uuid,$3,$4)::text")
            .bind(token)
            .bind(&track.program)
            .bind(&track.version)
            .bind(lang.code())
            .fetch_one(&pool)
            .await
            .map_err(db)?;
    let outline: Outline =
        serde_json::from_str(&raw).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    match outline.status.as_str() {
        "ok" => {}
        "restricted" => return Err(StatusCode::FORBIDDEN),
        "not_found" => return Err(StatusCode::NOT_FOUND),
        _ => return Err(StatusCode::UNAUTHORIZED),
    }
    let program = outline.program;
    let version = &track.version;
    let objectives: Vec<(String, String, String, String)> = outline
        .domains
        .into_iter()
        .flat_map(|domain| {
            domain.objectives.into_iter().map(move |objective| {
                (
                    domain.id.clone(),
                    domain.title.clone(),
                    objective.id,
                    objective.competency,
                )
            })
        })
        .collect();
    let edges: Vec<(String, String)> = outline
        .edges
        .into_iter()
        .map(|edge| (edge.from, edge.to))
        .collect();
    let mut tx = notebook::scoped(&pool, token).await?;
    let lessons: Vec<(String, String, String, String, i32)> = sqlx::query_as(
        "SELECT objective_id,edition_id::text,lesson_id,title,
                coalesce(array_length(regexp_split_to_array(btrim(body),'\\s+'),1),0)
           FROM content.published_lesson
          WHERE program_id=$1 AND curriculum_version=$2 AND locale=$3
          ORDER BY objective_id,reading_position NULLS LAST,lesson_id",
    )
    .bind(&program)
    .bind(version)
    .bind(lang.code())
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    let questions: HashMap<String, i64> = sqlx::query_as(
        "SELECT objective_id,count(*) FROM assessment.approved_prompt
          WHERE program_id=$1 AND curriculum_version=$2 AND locale=$3 GROUP BY objective_id",
    )
    .bind(&program)
    .bind(version)
    .bind(lang.code())
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?
    .into_iter()
    .collect();
    // The latest answer to each question, in any language.
    let answers: HashMap<String, (i64, i64)> = sqlx::query_as(
        "SELECT objective_id,count(*),
                count(*) FILTER (WHERE (result->>'score')::numeric>=(result->>'maximum')::numeric)
           FROM (SELECT DISTINCT ON (item_id) objective_id,result FROM assessment.my_result
                  WHERE program_id=$1 AND curriculum_version=$2 AND result IS NOT NULL
                  ORDER BY item_id,responded_at DESC) latest
          GROUP BY objective_id",
    )
    .bind(&program)
    .bind(version)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?
    .into_iter()
    .map(|(objective, answered, correct): (String, i64, i64)| (objective, (answered, correct)))
    .collect();
    let cards: Vec<CardRow> = sqlx::query_as(
        "SELECT e.objective_id,s.reviews,s.difficulty,s.stability,s.stability_fast,
                CASE WHEN s.reviewed_at IS NOT NULL THEN memory.elapsed_days(s.reviewed_at,now()) END,
                s.due_at<=now()+make_interval(days=>$3),
                ceil(extract(epoch FROM s.due_at-now())/86400)::int
           FROM memory.schedule s
           JOIN content.approved_edition e ON e.edition_id=s.edition_id
          WHERE e.program_id=$1 AND e.curriculum_version=$2",
    )
    .bind(&program)
    .bind(version)
    .bind(i32::try_from(days).unwrap_or(i32::MAX))
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    let editions: Vec<String> = lessons.iter().map(|lesson| lesson.1.clone()).collect();
    let labs: HashSet<String> = sqlx::query_scalar(
        "SELECT DISTINCT edition_id::text FROM simulation.lesson_lab WHERE edition_id::text=ANY($1)",
    )
    .bind(&editions)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?
    .into_iter()
    .collect();
    tx.commit().await.map_err(db)?;

    let model = FSRS::default();
    let mut recall: HashMap<&str, (f32, u32)> = HashMap::new();
    let mut card_counts: HashMap<&str, (u32, u32, Option<i64>)> = HashMap::new();
    for (objective, reviews, difficulty, stability, fast, elapsed, due, due_in) in &cards {
        let counts = card_counts.entry(objective.as_str()).or_default();
        counts.0 += 1;
        counts.1 += u32::from(*due);
        counts.2 = Some(counts.2.map_or(i64::from(*due_in), |soonest| {
            soonest.min(i64::from(*due_in))
        }));
        if let (true, Some(difficulty), Some(stability), Some(elapsed)) =
            (*reviews > 0, difficulty, stability, elapsed)
        {
            let state = MemoryState {
                difficulty: *difficulty,
                stability: *stability,
                stability_fast: fast.unwrap_or(*stability),
            };
            let value = model.current_retrievability(state, (*elapsed as f32) + days as f32);
            let sum = recall.entry(objective.as_str()).or_default();
            sum.0 += value;
            sum.1 += 1;
        }
    }

    let mut requires: HashMap<&str, Vec<String>> = HashMap::new();
    for (from, to) in &edges {
        requires.entry(to.as_str()).or_default().push(from.clone());
    }
    let mut domains: Vec<(String, MapDomain)> = Vec::new();
    for (domain_id, domain_title, objective, competency) in &objectives {
        if !slug(objective) {
            continue;
        }
        let own: Vec<_> = lessons
            .iter()
            .filter(|lesson| &lesson.0 == objective)
            .collect();
        let done = |lesson_id: &str| {
            completed.contains_key(&(program.clone(), version.clone(), lesson_id.to_owned()))
        };
        let finished = own.iter().filter(|lesson| done(&lesson.2)).count() as u32;
        let next = own
            .iter()
            .find(|lesson| !done(&lesson.2))
            .or_else(|| own.first())
            .map(|lesson| {
                (
                    lesson.1.clone(),
                    lesson.3.clone(),
                    learning_web::reading_minutes(usize::try_from(lesson.4).unwrap_or(0)),
                )
            });
        let total = u32::try_from(*questions.get(objective).unwrap_or(&0)).unwrap_or(0);
        let (answered, correct) = answers.get(objective).copied().unwrap_or_default();
        let (cards, due, review_in) = card_counts
            .get(objective.as_str())
            .copied()
            .unwrap_or_default();
        let recall = recall
            .get(objective.as_str())
            .map(|(sum, count)| sum / *count as f32);
        let topic = MapTopic {
            id: objective.clone(),
            label: own
                .first()
                .map_or_else(|| competency.clone(), |lesson| lesson.3.clone()),
            mastery: knowledge_map::mastery(u32::try_from(correct).unwrap_or(0), total),
            recall,
            started: finished > 0 || answered > 0 || recall.is_some(),
            cards,
            due,
            review_in,
            lessons: own.len() as u32,
            completed: finished,
            questions: total,
            lab: own.iter().any(|lesson| labs.contains(&lesson.1)),
            lesson: next,
            review: format!("/{code}/reviews?deck={}:{domain_id}", track.program),
            requires: requires
                .get(objective.as_str())
                .cloned()
                .unwrap_or_default(),
        };
        match domains.iter_mut().find(|(id, _)| id == domain_id) {
            Some((_, domain)) => domain.topics.push(topic),
            None => domains.push((
                domain_id.clone(),
                MapDomain {
                    title: domain_title.clone(),
                    topics: vec![topic],
                },
            )),
        }
    }
    let domains: Vec<MapDomain> = domains.into_iter().map(|(_, domain)| domain).collect();
    let path = knowledge_map::suggested_path(
        &domains
            .iter()
            .flat_map(|domain| &domain.topics)
            .map(|topic| knowledge_map::Topic {
                id: topic.id.clone(),
                mastery: topic.mastery,
                memory: Memory::of(topic.recall),
                started: topic.started,
                requires: topic.requires.clone(),
            })
            .collect::<Vec<_>>(),
    );
    let known = |id: &str| {
        domains
            .iter()
            .any(|domain| domain.topics.iter().any(|topic| topic.id == id))
    };
    let selected = query
        .topic
        .filter(|topic| slug(topic) && known(topic))
        .or_else(|| path.first().cloned())
        .or_else(|| {
            domains
                .first()
                .and_then(|domain| domain.topics.first())
                .map(|topic| topic.id.clone())
        });
    let page = KnowledgeMapPage {
        tracks: listed
            .iter()
            .map(|track| MapTrack {
                key: track.program.clone(),
                title: track.title.clone(),
            })
            .collect(),
        track: MapTrack {
            key: track.program.clone(),
            title: track.title.clone(),
        },
        horizon,
        days_to_exam: track.days_left,
        graph: !edges.is_empty(),
        edges,
        domains,
        path,
        selected,
        explain: super::explanation::model().map(|_| super::explanation::csrf(token)),
    };
    Ok(render(lang, Page::KnowledgeMap(Box::new(page))))
}

#[cfg(test)]
mod tests {
    use super::slug;

    #[test]
    fn only_curriculum_slugs_reach_links() {
        assert!(slug("networking-2"));
        assert!(slug("supply_chain.3"));
        assert!(!slug(""));
        assert!(!slug("a&b"));
        assert!(!slug("x\"><script>"));
    }
}
