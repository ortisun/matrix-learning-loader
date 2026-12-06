//! What the lesson page shows around the text: the course outline with the
//! learner's started lessons, the personal note, saved drawings and the number
//! of labs and practice questions. Each read is best effort, so a failure here
//! never hides the lesson itself.

use super::{assessment, editorial, highlights, lesson_completion, lesson_decks, notebook};
use learning_web::lesson_page::{
    Completion, DrawingSummary, LessonContext, NoteSummary, Outline, TopicLab, note_excerpt,
};
use sqlx::PgPool;

const NOTE_EXCERPT: usize = 280;

async fn outline(pool: &PgPool, token: &str, edition: &str) -> Option<Outline> {
    let raw: Option<String> =
        sqlx::query_scalar("SELECT workspace.lesson_outline($1,$2::uuid)::text")
            .bind(token)
            .bind(edition)
            .fetch_one(pool)
            .await
            .ok()?;
    serde_json::from_str(&raw?).ok()
}

/// Personal note, drawings and practice counts, read under the learner's
/// row-level security scope.
async fn workspace(pool: &PgPool, token: &str, edition: &str) -> Option<LessonContext> {
    let mut tx = notebook::scoped(pool, token).await.ok()?;
    let note: Option<(i32, String)> =
        sqlx::query_as("SELECT revision,body FROM workspace.note WHERE edition_id=$1::uuid")
            .bind(edition)
            .fetch_optional(&mut *tx)
            .await
            .ok()?;
    let drawings: Vec<(String, i32, String)> = sqlx::query_as(
        "SELECT DISTINCT ON (provider) provider,revision,to_char(saved_at AT TIME ZONE 'UTC','YYYY-MM-DD')
           FROM workspace.diagram_revision WHERE edition_id=$1::uuid
          ORDER BY provider,revision DESC",
    )
    .bind(edition)
    .fetch_all(&mut *tx)
    .await
    .ok()?;
    let labs: i64 =
        sqlx::query_scalar("SELECT count(*) FROM simulation.lesson_lab WHERE edition_id=$1::uuid")
            .bind(edition)
            .fetch_one(&mut *tx)
            .await
            .ok()?;
    let questions: i64 = sqlx::query_scalar(
        "SELECT count(DISTINCT p.item_id) FROM assessment.approved_prompt p
           JOIN content.approved_edition e USING(program_id,curriculum_version,objective_id,locale)
          WHERE e.edition_id=$1::uuid",
    )
    .bind(edition)
    .fetch_one(&mut *tx)
    .await
    .ok()?;
    // The labs of this lesson's objective, launched with the lab list's form.
    let canonical = editorial::canonical_id(edition).unwrap_or_else(|_| edition.to_owned());
    let topic_labs: Vec<LabRow> =
        sqlx::query_as(
            "SELECT id::text,title,format,nodes,ttl_seconds FROM simulation.lesson_lab
          WHERE edition_id=$1::uuid ORDER BY title,id LIMIT 3",
        )
        .bind(edition)
        .fetch_all(&mut *tx)
        .await
        .ok()?;
    let topic_labs = topic_labs
        .into_iter()
        .map(|(scenario, title, format, nodes, ttl)| {
            let request = uuid::Uuid::new_v4().to_string();
            TopicLab {
                cluster: format.as_deref() == Some("kubernetes-task/v1"),
                nodes,
                minutes: ttl.map(|seconds| seconds / 60),
                csrf: notebook::form_key(
                    token,
                    &format!("launch/{canonical}/{scenario}/{request}"),
                ),
                scenario,
                request,
                title,
            }
        })
        .collect();
    let quiz = assessment::lesson_questions(&mut tx, token, edition)
        .await
        .unwrap_or_default();
    tx.commit().await.ok()?;
    Some(LessonContext {
        outline: None,
        note: note.map(|(revision, body)| NoteSummary {
            excerpt: note_excerpt(&body, NOTE_EXCERPT),
            revision,
        }),
        drawings: drawings
            .into_iter()
            .map(|(provider, revision, saved_on)| DrawingSummary {
                provider,
                revision,
                saved_on,
            })
            .collect(),
        labs,
        questions,
        completion: None,
        quiz,
        pending_cards: 0,
        decks: Vec::new(),
        deck_key: String::new(),
        topic_labs,
        quiz_focus: None,
    })
}

/// A laboratory of the lesson's topic: id, title, format, nodes, seconds.
type LabRow = (String, String, Option<String>, Option<i32>, Option<i32>);

pub(super) async fn load(pool: &PgPool, token: &str, edition: &str) -> LessonContext {
    let (mut outline, workspace, completed, pending, decks) = tokio::join!(
        outline(pool, token, edition),
        workspace(pool, token, edition),
        lesson_completion::completed(pool, token),
        highlights::without_cards(pool, token, edition),
        lesson_decks::list(pool, token, edition)
    );
    let deck_key = lesson_decks::key(
        token,
        &editorial::canonical_id(edition).unwrap_or_else(|_| edition.to_owned()),
    );
    let mut completed_on = None;
    if let Some(outline) = outline.as_mut() {
        for module in &mut outline.modules {
            for lesson in &mut module.lessons {
                let key = (
                    outline.program.clone(),
                    outline.version.clone(),
                    lesson.lesson.clone(),
                );
                if let Some(at) = completed.get(&key) {
                    lesson.completed = true;
                    if lesson.lesson == outline.lesson {
                        completed_on = Some(at.get(..10).unwrap_or(at).to_owned());
                    }
                }
            }
        }
    }
    LessonContext {
        outline,
        completion: Some(Completion {
            completed_on,
            csrf: lesson_completion::key(
                token,
                &editorial::canonical_id(edition).unwrap_or_else(|_| edition.to_owned()),
            ),
        }),
        decks,
        deck_key,
        pending_cards: pending
            .iter()
            .filter(|highlight| {
                learning_domain::highlight_cards::highlight_card(
                    &highlight.quote,
                    highlight.note.as_deref(),
                )
                .is_some()
            })
            .count(),
        ..workspace.unwrap_or_default()
    }
}
