use learning_telemetry::{ExecutionOutcome, WorkerTelemetry, Workload};
use semantic_embeddings::Deployment;
use sqlx::{PgConnection, PgPool, Row, postgres::PgPoolOptions};
use std::{
    env,
    error::Error,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn stored_outcome(stored: bool) -> ExecutionOutcome {
    if stored {
        ExecutionOutcome::Succeeded
    } else {
        ExecutionOutcome::Lost
    }
}

fn deferred_outcome(deferred: bool) -> ExecutionOutcome {
    if deferred {
        ExecutionOutcome::Deferred
    } else {
        ExecutionOutcome::Lost
    }
}

async fn project_batch(
    db: &mut PgConnection,
    deployment: &Deployment,
    telemetry: &WorkerTelemetry,
) -> Result<usize> {
    let pending = sqlx::query(
        "SELECT edition_id::text,revision,title,body,input_hash
           FROM retrieval.embedding_pending($1,8)",
    )
    .bind(&deployment.model_id)
    .fetch_all(&mut *db)
    .await?;
    let count = pending.len();
    for item in pending {
        if telemetry.is_shutting_down() {
            break;
        }
        let started = Instant::now();
        let edition: &str = item.get("edition_id");
        let revision: i32 = item.get("revision");
        let hash: &str = item.get("input_hash");
        let projected = tokio::time::timeout(
            Duration::from_secs(120),
            deployment
                .embedder
                .lesson(item.get("title"), item.get("body")),
        )
        .await
        .map_err(|_| semantic_embeddings::Error::Transport)
        .and_then(|result| result);
        match projected {
            Ok(vector) => {
                let literal = match vector.postgres_literal() {
                    Ok(literal) => literal,
                    Err(error) => {
                        telemetry.record(
                            Workload::EmbeddingProjection,
                            ExecutionOutcome::Error,
                            started,
                        );
                        return Err(error.into());
                    }
                };
                let stored: bool = match sqlx::query_scalar(
                    "SELECT retrieval.store_lesson_embedding($1,$2::uuid,$3,$4,$5::public.vector)",
                )
                .bind(&deployment.model_id)
                .bind(edition)
                .bind(revision)
                .bind(hash)
                .bind(literal)
                .fetch_one(&mut *db)
                .await
                {
                    Ok(stored) => stored,
                    Err(error) => {
                        telemetry.record(
                            Workload::EmbeddingProjection,
                            ExecutionOutcome::Error,
                            started,
                        );
                        return Err(error.into());
                    }
                };
                telemetry.record(
                    Workload::EmbeddingProjection,
                    stored_outcome(stored),
                    started,
                );
                if stored {
                    println!("Indexed public lesson edition {edition} revision {revision}.");
                }
            }
            Err(error) => {
                let deferred: bool = match sqlx::query_scalar(
                    "SELECT retrieval.defer_lesson_embedding($1,$2::uuid,$3,$4)",
                )
                .bind(&deployment.model_id)
                .bind(edition)
                .bind(revision)
                .bind(hash)
                .fetch_one(&mut *db)
                .await
                {
                    Ok(deferred) => deferred,
                    Err(database_error) => {
                        telemetry.record(
                            Workload::EmbeddingProjection,
                            ExecutionOutcome::Error,
                            started,
                        );
                        return Err(database_error.into());
                    }
                };
                telemetry.record(
                    Workload::EmbeddingProjection,
                    deferred_outcome(deferred),
                    started,
                );
                eprintln!("Deferred embedding for public lesson edition {edition}: {error}");
            }
        }
    }
    Ok(count)
}

async fn run(telemetry: &WorkerTelemetry) -> Result<()> {
    let once = match env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => false,
        [arg] if arg == "--once" => true,
        _ => return Err("usage: embedding-worker [--once]".into()),
    };
    let pool: PgPool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&env::var("DATABASE_URL")?)
        .await?;
    let deployment = Deployment::from_environment(&pool, Duration::from_secs(30))
        .await?
        .ok_or("configure the embedding worker before running it")?;
    loop {
        if telemetry.is_shutting_down() {
            return Ok(());
        }
        // Per-model session lock avoids duplicate inference without holding a transaction over HTTP.
        let mut database = pool.acquire().await?;
        let acquired: bool =
            sqlx::query_scalar("SELECT pg_try_advisory_lock(hashtextextended($1,3029))")
                .bind(&deployment.model_id)
                .fetch_one(&mut *database)
                .await?;
        let count = if acquired {
            let result = project_batch(&mut database, &deployment, telemetry).await;
            sqlx::query("SELECT pg_advisory_unlock(hashtextextended($1,3029))")
                .bind(&deployment.model_id)
                .execute(&mut *database)
                .await?;
            result?
        } else {
            0
        };
        if once {
            return Ok(());
        }
        drop(database);
        if count == 0 {
            let _ = telemetry.sleep_or_shutdown(Duration::from_secs(15)).await;
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let telemetry = WorkerTelemetry::from_environment("embedding-worker");
    let result = run(&telemetry).await;
    telemetry.shutdown().await;
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_acknowledgement_distinguishes_success_from_lost_work() {
        assert!(matches!(stored_outcome(true), ExecutionOutcome::Succeeded));
        assert!(matches!(stored_outcome(false), ExecutionOutcome::Lost));
    }

    #[test]
    fn retry_acknowledgement_distinguishes_deferral_from_lost_work() {
        assert!(matches!(deferred_outcome(true), ExecutionOutcome::Deferred));
        assert!(matches!(deferred_outcome(false), ExecutionOutcome::Lost));
    }
}
