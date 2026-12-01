use learning_telemetry::{ExecutionOutcome, WorkerTelemetry, Workload};
use reqwest::{Client, Url};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::{
    collections::HashSet,
    env,
    error::Error,
    time::{Duration, Instant},
};

const MAX_BYTES: usize = 16 * 1024 * 1024;
const MAX_ATTEMPTS: i32 = 5;

type AppResult<T> = std::result::Result<T, Box<dyn Error>>;

fn allowed_url(raw: &str, hosts: &HashSet<String>) -> Option<Url> {
    let url = Url::parse(raw).ok()?;
    (url.scheme() == "https"
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
        && url.domain().is_some_and(|host| hosts.contains(host)))
    .then_some(url)
}

async fn observe(client: &Client, url: Url) -> std::result::Result<Vec<u8>, &'static str> {
    let mut response = client.get(url).send().await.map_err(|_| "request failed")?;
    if !response.status().is_success() {
        return Err("unsuccessful HTTP response");
    }
    let mut bytes = 0;
    let mut hash = Sha256::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| "incomplete response")? {
        bytes += chunk.len();
        if bytes > MAX_BYTES {
            return Err("size limit exceeded");
        }
        hash.update(&chunk);
    }
    Ok(hash.finalize().to_vec())
}

fn verification_failure_outcome(attempts: i32) -> ExecutionOutcome {
    if attempts >= MAX_ATTEMPTS {
        ExecutionOutcome::Failed
    } else {
        ExecutionOutcome::Deferred
    }
}

async fn run(telemetry: &WorkerTelemetry) -> AppResult<()> {
    let pool = PgPool::connect(&env::var("DATABASE_URL")?).await?;
    let hosts = env::var("SOURCE_HOSTS")?
        .split(',')
        .map(|host| host.trim().to_ascii_lowercase())
        .collect();
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(25))
        .user_agent("MatrixLearning-SourceMonitor/0.1")
        .build()?;
    if telemetry.is_shutting_down() {
        return Ok(());
    }
    let claim: Option<(String, String, String, i32)> = sqlx::query_as(
        "WITH next AS (SELECT source_id FROM sources.verification WHERE due_at<=now() AND attempts<5 ORDER BY due_at,source_id FOR UPDATE SKIP LOCKED LIMIT 1)
         UPDATE sources.verification q SET lease=gen_random_uuid(),due_at=now()+interval '2 minutes',attempts=attempts+1
         FROM next, sources.reference s WHERE q.source_id=next.source_id AND s.source_id=q.source_id RETURNING q.source_id::text,q.lease::text,s.url,q.attempts"
    ).fetch_optional(&pool).await?;
    let Some((id, lease, raw, attempts)) = claim else {
        return Ok(());
    };
    let started = Instant::now();
    let observed = match allowed_url(&raw, &hosts) {
        Some(url) => observe(&client, url).await,
        None => Err("origin not approved"),
    };
    let mut tx = match pool.begin().await {
        Ok(tx) => tx,
        Err(error) => {
            telemetry.record(
                Workload::SourceVerification,
                ExecutionOutcome::Error,
                started,
            );
            return Err(error.into());
        }
    };
    let owns_lease = match sqlx::query("SELECT 1 FROM sources.verification WHERE source_id=$1::uuid AND lease=$2::uuid AND due_at>now() FOR UPDATE")
        .bind(&id)
        .bind(lease)
        .fetch_optional(&mut *tx)
        .await
    {
        Ok(row) => row.is_some(),
        Err(error) => {
            telemetry.record(
                Workload::SourceVerification,
                ExecutionOutcome::Error,
                started,
            );
            return Err(error.into());
        }
    };
    if !owns_lease {
        telemetry.record(
            Workload::SourceVerification,
            ExecutionOutcome::Lost,
            started,
        );
        return Err("lease expired or reassigned".into());
    }
    match observed {
        Ok(hash) => {
            let persistence: AppResult<()> = async {
                sqlx::query("INSERT INTO sources.review(source_id,observed_hash)
                SELECT source_id,$2 FROM sources.reference WHERE source_id=$1::uuid AND approved_hash<>$2 ON CONFLICT DO NOTHING")
                    .bind(&id)
                    .bind(&hash)
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("UPDATE sources.reference SET last_checked_at=now(),last_observed_hash=$2 WHERE source_id=$1::uuid")
                    .bind(&id)
                    .bind(hash)
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("DELETE FROM sources.verification WHERE source_id=$1::uuid")
                    .bind(&id)
                    .execute(&mut *tx)
                    .await?;
                tx.commit().await?;
                Ok(())
            }
            .await;
            if let Err(error) = persistence {
                telemetry.record(
                    Workload::SourceVerification,
                    ExecutionOutcome::Error,
                    started,
                );
                return Err(error);
            }
            telemetry.record(
                Workload::SourceVerification,
                ExecutionOutcome::Succeeded,
                started,
            );
            println!("Verified source {id}");
        }
        Err(message) => {
            let persistence: AppResult<()> = async {
                sqlx::query("UPDATE sources.verification SET last_error=$2,lease=NULL,due_at=now()+interval '1 minute'*(1 << attempts) WHERE source_id=$1::uuid")
                    .bind(id)
                    .bind(message)
                    .execute(&mut *tx)
                    .await?;
                tx.commit().await?;
                Ok(())
            }
            .await;
            if let Err(error) = persistence {
                telemetry.record(
                    Workload::SourceVerification,
                    ExecutionOutcome::Error,
                    started,
                );
                return Err(error);
            }
            telemetry.record(
                Workload::SourceVerification,
                verification_failure_outcome(attempts),
                started,
            );
            return Err(message.into());
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() -> AppResult<()> {
    let telemetry = WorkerTelemetry::from_environment("source-monitor");
    let result = run(&telemetry).await;
    telemetry.shutdown().await;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verification_is_limited_to_configured_tls_origins() {
        let hosts = HashSet::from(["kubernetes.io".to_owned()]);
        assert!(allowed_url("https://kubernetes.io/docs/", &hosts).is_some());
        for rejected in [
            "http://kubernetes.io/",
            "https://kubernetes.io.example.org/",
            "https://kubernetes.io:444/",
            "https://user@kubernetes.io/",
            "https://127.0.0.1/",
        ] {
            assert!(allowed_url(rejected, &hosts).is_none());
        }
    }

    #[test]
    fn verification_failures_are_deferred_until_attempts_are_exhausted() {
        assert!(matches!(
            verification_failure_outcome(MAX_ATTEMPTS - 1),
            ExecutionOutcome::Deferred
        ));
        assert!(matches!(
            verification_failure_outcome(MAX_ATTEMPTS),
            ExecutionOutcome::Failed
        ));
    }
}
