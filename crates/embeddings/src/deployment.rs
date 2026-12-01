use super::{Error, LocalEmbedder, PREPROCESSING};
use sqlx::{PgPool, Row};
use std::{env, time::Duration};

#[derive(Clone)]
pub struct Deployment {
    pub model_id: String,
    pub embedder: LocalEmbedder,
}

impl Deployment {
    pub async fn from_environment(
        pool: &PgPool,
        timeout: Duration,
    ) -> Result<Option<Self>, Box<dyn std::error::Error>> {
        let model_id = env::var("RETRIEVAL_EMBEDDING_MODEL");
        let origin = env::var("RETRIEVAL_OLLAMA_ORIGIN");
        let (model_id, origin) = match (model_id, origin) {
            (Err(env::VarError::NotPresent), Err(env::VarError::NotPresent)) => return Ok(None),
            (Ok(model_id), Ok(origin)) if !model_id.is_empty() => (model_id, origin),
            _ => {
                return Err(
                    "configure both RETRIEVAL_EMBEDDING_MODEL and RETRIEVAL_OLLAMA_ORIGIN".into(),
                );
            }
        };
        let row = sqlx::query(
            "SELECT provider,provider_model,provider_digest,dimensions,preprocessing
               FROM retrieval.embedding_configuration($1)",
        )
        .bind(&model_id)
        .fetch_optional(pool)
        .await?
        .ok_or("embedding model not registered in PostgreSQL")?;
        if row.get::<&str, _>("provider") != "ollama"
            || row.get::<&str, _>("preprocessing") != PREPROCESSING
        {
            return Err(Error::Configuration.into());
        }
        let dimensions = usize::try_from(row.get::<i32, _>("dimensions"))?;
        let embedder = LocalEmbedder::new(
            &origin,
            row.get("provider_model"),
            row.get("provider_digest"),
            dimensions,
            timeout,
        )?;
        Ok(Some(Self { model_id, embedder }))
    }
}
