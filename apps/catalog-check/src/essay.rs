//! Essay prompts (ADR 0025): an author stores a revision, and a different
//! reviewer approves exactly the reviewed file.

use learning_domain::essay::EssayPrompt;
use sqlx::PgPool;
use std::{env, error::Error, fs, path::Path};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub fn load(path: &Path) -> Result<(EssayPrompt, serde_json::Value)> {
    let text = fs::read_to_string(path)?;
    let prompt: EssayPrompt = serde_json::from_str(&text)?;
    prompt.validate()?;
    Ok((prompt, serde_json::from_str(&text)?))
}

pub async fn import(path: &Path) -> Result<()> {
    let (prompt, document) = load(path)?;
    let pool = PgPool::connect(&env::var("DATABASE_URL")?).await?;
    let inserted = sqlx::query(
        "INSERT INTO assessment.essay_prompt(program_id,curriculum_version,objective_id,essay_id,
            revision,locale,document) VALUES($1,$2,$3,$4,$5,$6,$7::jsonb) ON CONFLICT DO NOTHING",
    )
    .bind(&prompt.program)
    .bind(&prompt.curriculum_version)
    .bind(&prompt.objective)
    .bind(&prompt.id)
    .bind(prompt.revision)
    .bind(&prompt.locale)
    .bind(document.to_string())
    .execute(&pool)
    .await?
    .rows_affected();
    if inserted == 0 && !matches(&pool, &prompt, &document).await? {
        return Err("this essay revision already contains a different document".into());
    }
    println!(
        "Imported essay {} revision {} ({})",
        prompt.id, prompt.revision, prompt.locale
    );
    Ok(())
}

async fn matches(
    pool: &PgPool,
    prompt: &EssayPrompt,
    document: &serde_json::Value,
) -> Result<bool> {
    Ok(sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT FROM assessment.essay_prompt WHERE program_id=$1 AND curriculum_version=$2
            AND essay_id=$3 AND revision=$4 AND locale=$5 AND document=$6::jsonb)",
    )
    .bind(&prompt.program)
    .bind(&prompt.curriculum_version)
    .bind(&prompt.id)
    .bind(prompt.revision)
    .bind(&prompt.locale)
    .bind(document.to_string())
    .fetch_one(pool)
    .await?)
}

pub async fn approve(path: &Path, rationale: &str) -> Result<()> {
    let (prompt, document) = load(path)?;
    let rationale = rationale.trim();
    if rationale.is_empty() || rationale.chars().count() > 8192 {
        return Err("expected a nonempty review rationale of at most 8192 characters".into());
    }
    let pool = PgPool::connect(&env::var("DATABASE_URL")?).await?;
    if !matches(&pool, &prompt, &document).await? {
        return Err("reviewed file does not match the imported essay".into());
    }
    let inserted = sqlx::query(
        "INSERT INTO assessment.essay_approval(program_id,curriculum_version,essay_id,revision,locale,rationale)
         VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT DO NOTHING",
    )
    .bind(&prompt.program)
    .bind(&prompt.curriculum_version)
    .bind(&prompt.id)
    .bind(prompt.revision)
    .bind(&prompt.locale)
    .bind(rationale)
    .execute(&pool)
    .await?
    .rows_affected();
    println!(
        "{} essay {} revision {} ({})",
        if inserted == 1 {
            "Approved"
        } else {
            "Already approved:"
        },
        prompt.id,
        prompt.revision,
        prompt.locale
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_package_essay_is_valid() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/programs");
        let mut essays = 0;
        for vendor in fs::read_dir(&root).unwrap() {
            for program in fs::read_dir(vendor.unwrap().path()).unwrap() {
                let Ok(entries) = fs::read_dir(program.unwrap().path().join("essays")) else {
                    continue;
                };
                for entry in entries {
                    let path = entry.unwrap().path();
                    load(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
                    essays += 1;
                }
            }
        }
        assert!(essays >= 1);
    }
}
