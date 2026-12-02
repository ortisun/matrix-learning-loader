//! What the lesson page shows around the text: the course outline with the
//! learner's started lessons, the personal note, saved drawings and the number
//! of labs and practice questions. Each read is best effort, so a failure here
//! never hides the lesson itself.

use super::notebook;
use learning_web::lesson_page::{
    DrawingSummary, LessonContext, NoteSummary, Outline, note_excerpt,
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
    })
}

pub(super) async fn load(pool: &PgPool, token: &str, edition: &str) -> LessonContext {
    let (outline, workspace) = tokio::join!(
        outline(pool, token, edition),
        workspace(pool, token, edition)
    );
    LessonContext {
        outline,
        ..workspace.unwrap_or_default()
    }
}
