use learning_domain::authoring::LessonDraft;
use sqlx::PgPool;
use std::{error::Error, path::Path};

pub async fn import(path: &Path) -> Result<(), Box<dyn Error>> {
    let draft: LessonDraft = serde_json::from_slice(&std::fs::read(path)?)?;
    draft.validate()?;
    let pool = PgPool::connect(&std::env::var("DATABASE_URL")?).await?;
    let mut tx = pool.begin().await?;
    let status = sqlx::query_scalar::<_, String>(
        "SELECT status FROM content.store_lesson_draft($1,$2,$3,$4,$5,$6,$7,$8,$9)",
    )
    .bind(&draft.program)
    .bind(&draft.curriculum_version)
    .bind(&draft.objective)
    .bind(&draft.lesson)
    .bind(draft.revision)
    .bind(&draft.locale)
    .bind(&draft.title)
    .bind(&draft.body)
    .bind(&draft.sources)
    .fetch_one(&mut *tx)
    .await?;
    match status.as_str() {
        "created" | "replayed" => {}
        "conflict" => {
            return Err("conflicting content for an existing lesson revision".into());
        }
        "invalid" => return Err("invalid lesson draft".into()),
        _ => return Err("unexpected lesson storage status".into()),
    }
    tx.commit().await?;
    println!(
        "Imported draft {} revision {} ({})",
        draft.lesson, draft.revision, draft.locale
    );
    Ok(())
}

pub async fn approve(edition: &str, rationale: &str) -> Result<(), Box<dyn Error>> {
    if rationale.trim().is_empty() {
        return Err("a review rationale is required".into());
    }
    let pool = PgPool::connect(&std::env::var("DATABASE_URL")?).await?;
    let result = sqlx::query("INSERT INTO content.approval (program_id,curriculum_version,lesson_id,locale,revision,rationale)
        SELECT program_id,curriculum_version,lesson_id,locale,revision,$2 FROM content.lesson WHERE edition_id=$1::uuid
        ON CONFLICT DO NOTHING")
        .bind(edition).bind(rationale).execute(&pool).await?;
    if result.rows_affected() == 0 {
        return Err("edition does not exist or already has a recorded approval".into());
    }
    println!("Recorded approval for edition {edition}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lesson_rejects_nul_before_postgres() {
        let mut lesson: LessonDraft = serde_json::from_str(include_str!(
            "../../../content/programs/cncf/cks/lessons/rbac.en-US.json"
        ))
        .unwrap();
        lesson.body.push('\0');
        assert!(lesson.validate().is_err());
    }
}
