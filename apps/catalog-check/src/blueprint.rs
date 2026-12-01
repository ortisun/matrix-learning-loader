use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::{env, error::Error, fs, path::Path};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BlueprintDraft {
    schema: String,
    id: uuid::Uuid,
    program_id: String,
    curriculum_version: String,
    locale: String,
    title: String,
    duration_seconds: i32,
    objective_minimum_bps: Option<i16>,
    items: Vec<ItemRef>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ItemRef {
    objective_id: String,
    item_id: String,
    revision: i32,
}

pub async fn import(path: &Path) -> Result<()> {
    let draft: BlueprintDraft = serde_json::from_str(&fs::read_to_string(path)?)?;
    if draft.schema != "timed-exam-blueprint/1" || draft.id.is_nil() {
        return Err("expected a timed-exam-blueprint/1 draft with a non-nil identifier".into());
    }
    let pool = PgPool::connect(&env::var("DATABASE_URL")?).await?;
    let status: String = sqlx::query_scalar(
        "SELECT examination.store_blueprint_draft($1::uuid,$2,$3,$4,$5,$6,$7,$8::jsonb)",
    )
    .bind(draft.id.to_string())
    .bind(&draft.program_id)
    .bind(&draft.curriculum_version)
    .bind(&draft.locale)
    .bind(&draft.title)
    .bind(draft.duration_seconds)
    .bind(draft.objective_minimum_bps)
    .bind(serde_json::to_string(&draft.items)?)
    .fetch_one(&pool)
    .await?;
    match status.as_str() {
        "created" | "replayed" => {}
        "conflict" => return Err("blueprint ID already contains a different recipe".into()),
        "invalid" => return Err("invalid blueprint or unknown question revision".into()),
        _ => return Err("unexpected blueprint import status".into()),
    }
    println!("Imported examination draft {} ({})", draft.id, draft.locale);
    Ok(())
}
