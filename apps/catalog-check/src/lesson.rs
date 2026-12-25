use learning_domain::authoring::{LessonDraft, referenced_figures, validate_svg};
use sqlx::PgPool;
use std::{error::Error, path::Path};

pub async fn import(path: &Path) -> Result<(), Box<dyn Error>> {
    import_with(None, path).await
}

pub async fn import_dir(directory: &Path) -> Result<(), Box<dyn Error>> {
    let files = crate::json_files(directory)?;
    let pool = PgPool::connect(&std::env::var("DATABASE_URL")?).await?;
    for path in files {
        import_with(Some(&pool), &path)
            .await
            .map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(())
}

async fn import_with(pool: Option<&PgPool>, path: &Path) -> Result<(), Box<dyn Error>> {
    let draft: LessonDraft = serde_json::from_slice(&std::fs::read(path)?)?;
    draft.validate()?;
    // Figures live in the package's assets/ directory next to lessons/.
    let assets = path
        .parent()
        .and_then(Path::parent)
        .ok_or("lesson file must be inside a package lessons/ directory")?
        .join("assets");
    let mut figures = Vec::new();
    for name in referenced_figures(&draft.body) {
        let bytes = std::fs::read(assets.join(&name))
            .map_err(|_| format!("missing figure assets/{name}"))?;
        validate_svg(&bytes).map_err(|reason| format!("figure {name}: {reason}"))?;
        figures.push((name, bytes));
    }
    let standalone;
    let pool = match pool {
        Some(pool) => pool,
        None => {
            standalone = PgPool::connect(&std::env::var("DATABASE_URL")?).await?;
            &standalone
        }
    };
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
    if !figures.is_empty() {
        let edition: String = sqlx::query_scalar(
            "SELECT edition_id::text FROM content.lesson WHERE program_id=$1 AND curriculum_version=$2
               AND lesson_id=$3 AND revision=$4 AND locale=$5",
        )
        .bind(&draft.program)
        .bind(&draft.curriculum_version)
        .bind(&draft.lesson)
        .bind(draft.revision)
        .bind(&draft.locale)
        .fetch_one(&mut *tx)
        .await?;
        for (name, bytes) in &figures {
            let status: String = sqlx::query_scalar(
                "SELECT content.attach_lesson_asset($1::uuid,$2,'image/svg+xml',$3)",
            )
            .bind(&edition)
            .bind(name)
            .bind(bytes)
            .fetch_one(&mut *tx)
            .await?;
            match status.as_str() {
                "created" | "replayed" => {}
                "conflict" => {
                    return Err(format!("figure {name} differs from the stored revision").into());
                }
                "approved" => {
                    return Err(
                        format!("figure {name} cannot be added to an approved edition").into(),
                    );
                }
                _ => return Err(format!("figure {name} was rejected").into()),
            }
        }
    }
    tx.commit().await?;
    println!(
        "Imported draft {} revision {} ({})",
        draft.lesson, draft.revision, draft.locale
    );
    Ok(())
}

pub async fn approve<'a>(
    editions: impl IntoIterator<Item = &'a str>,
    rationale: &str,
) -> Result<(), Box<dyn Error>> {
    if rationale.trim().is_empty() {
        return Err("a review rationale is required".into());
    }
    let mut editions = editions.into_iter().peekable();
    if editions.peek().is_none() {
        return Err("expected at least one edition UUID".into());
    }
    let pool = PgPool::connect(&std::env::var("DATABASE_URL")?).await?;
    let mut tx = pool.begin().await?;
    for edition in editions {
        let result = sqlx::query("INSERT INTO content.approval (program_id,curriculum_version,lesson_id,locale,revision,rationale)
        SELECT program_id,curriculum_version,lesson_id,locale,revision,$2 FROM content.lesson WHERE edition_id=$1::uuid
        ON CONFLICT DO NOTHING")
        .bind(edition).bind(rationale).execute(&mut *tx).await?;
        if result.rows_affected() == 0 {
            return Err(format!(
                "edition {edition} does not exist or already has a recorded approval"
            )
            .into());
        }
    }
    tx.commit().await?;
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
