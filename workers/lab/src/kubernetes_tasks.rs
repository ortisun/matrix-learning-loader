//! Learner attempts of `kubernetes-task/v1` laboratories (ADR 0018): one kind
//! cluster per attempt, a kubectl terminal on the attempt's network, grading
//! with the administrator kubeconfig and removal on completion or expiry.
//!
//! Provider calls block for up to minutes, so they run on the blocking pool
//! and this loop runs as its own process (`--kubernetes-tasks-loop`).

use super::{Result, acknowledged, backoff, workload};
use learning_domain::kubernetes_task::{self, Task};
use learning_telemetry::{ExecutionOutcome, WorkerTelemetry, Workload};
use serde::{Deserialize, Serialize};
use sqlx::{Connection, PgConnection, Row};
use std::{env, time::Duration};
use uuid::Uuid;

pub(super) const EVALUATOR: &str = "kubernetes-task/1";
pub(super) const EVIDENCE_FORMAT: &str = "kubernetes-task/evidence-v1";
const DEFAULT_CLUSTER_LIMIT: i64 = 4;

pub(super) struct Settings {
    host: Uuid,
    trusted: bool,
    cluster_limit: i64,
}

impl Settings {
    pub(super) fn from_environment() -> Result<Self> {
        let host = Uuid::parse_str(&env::var("LAB_HOST_ID")?)?;
        if host.is_nil() {
            return Err("LAB_HOST_ID must identify the execution host".into());
        }
        let trusted = match env::var("MATRIX_KIND_TRUSTED_LEARNERS").as_deref() {
            Ok("1") => true,
            Ok("0") | Err(env::VarError::NotPresent) => false,
            _ => return Err("MATRIX_KIND_TRUSTED_LEARNERS must be 0 or 1".into()),
        };
        let cluster_limit = match env::var("MATRIX_KIND_CLUSTER_LIMIT") {
            Ok(value) => value
                .parse::<i64>()
                .ok()
                .filter(|limit| (1..=64).contains(limit))
                .ok_or("MATRIX_KIND_CLUSTER_LIMIT must be 1 to 64")?,
            Err(_) => DEFAULT_CLUSTER_LIMIT,
        };
        Ok(Self {
            host,
            trusted,
            cluster_limit,
        })
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub(super) struct CheckEvidence {
    id: String,
    passed: bool,
    points: u32,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub(super) struct Evidence {
    format: String,
    scenario: String,
    version: u32,
    fingerprint: String,
    checks: Vec<CheckEvidence>,
}

#[derive(Debug, Serialize)]
struct Criterion {
    path: String,
    earned: u32,
    possible: u32,
}

#[derive(Debug, Serialize)]
pub(super) struct Grade {
    scenario: String,
    version: u32,
    evaluator: &'static str,
    score: u32,
    maximum: u32,
    criteria: Vec<Criterion>,
}

/// Score stored evidence against the task. Only the task's own checks count,
/// in the task's order, and the domain computes the score.
pub(super) fn grade(task: &Task, evidence: &Evidence, fingerprint: &str) -> Result<Grade> {
    if evidence.format != EVIDENCE_FORMAT
        || evidence.scenario != task.id
        || evidence.version != task.version
        || evidence.fingerprint != fingerprint
        || evidence.checks.len() != task.checks.len()
    {
        return Err("kubernetes task evidence does not match its attempt".into());
    }
    let mut passed = Vec::new();
    let mut criteria = Vec::new();
    for (check, observed) in task.checks.iter().zip(&evidence.checks) {
        if observed.id != check.id || observed.points != check.points {
            return Err("kubernetes task evidence does not match its checks".into());
        }
        if observed.passed {
            passed.push(check.id.as_str());
        }
        criteria.push(Criterion {
            path: check.id.clone(),
            earned: if observed.passed { check.points } else { 0 },
            possible: check.points,
        });
    }
    Ok(Grade {
        scenario: task.id.clone(),
        version: task.version,
        evaluator: EVALUATOR,
        score: task.score(&passed),
        maximum: criteria.iter().map(|criterion| criterion.possible).sum(),
        criteria,
    })
}

pub(super) async fn run(once: bool, telemetry: &WorkerTelemetry) -> Result<()> {
    let settings = Settings::from_environment()?;
    let mut db = PgConnection::connect(&env::var("DATABASE_URL")?).await?;
    loop {
        if telemetry.is_shutting_down() {
            return Ok(());
        }
        let processed = tick(&mut db, &settings, telemetry).await?;
        if once {
            return Ok(());
        }
        if !processed && telemetry.sleep_or_shutdown(Duration::from_secs(2)).await {
            return Ok(());
        }
    }
}

async fn tick(
    db: &mut PgConnection,
    settings: &Settings,
    telemetry: &WorkerTelemetry,
) -> Result<bool> {
    let candidates: Vec<String> = sqlx::query_scalar(
        "SELECT id::text FROM simulation.attempt
         WHERE execution_provider='kubernetes-task' AND (cleaned_at IS NULL OR state='assessing')
         AND next_try<=now() AND (state<>'ready' OR expires_at<=now())
         AND (state<>'capturing' OR expires_at<=clock_timestamp()
              OR terminal_io_until IS NULL OR terminal_io_until<=clock_timestamp())
         ORDER BY next_try,created_at LIMIT 32",
    )
    .fetch_all(&mut *db)
    .await?;
    for id in candidates {
        let locked: bool =
            sqlx::query_scalar("SELECT pg_try_advisory_lock(hashtextextended($1,42))")
                .bind(&id)
                .fetch_one(&mut *db)
                .await?;
        if !locked {
            continue;
        }
        let result = process(db, &id, settings, telemetry).await;
        sqlx::query("SELECT pg_advisory_unlock(hashtextextended($1,42))")
            .bind(&id)
            .execute(&mut *db)
            .await?;
        return result.map(|_| true);
    }
    Ok(false)
}

async fn process(
    db: &mut PgConnection,
    id: &str,
    settings: &Settings,
    telemetry: &WorkerTelemetry,
) -> Result<()> {
    let Some(row) = sqlx::query(
        "SELECT state,specification::text AS specification,
         encode(public.digest(specification::text,'sha256'),'hex') AS fingerprint,
         ceil(extract(epoch FROM expires_at))::bigint AS deadline,
         ceil(extract(epoch FROM expires_at-now()))::int AS ttl
         FROM simulation.attempt WHERE id=$1::uuid AND execution_provider='kubernetes-task'
         AND (cleaned_at IS NULL OR state='assessing') AND next_try<=now()",
    )
    .bind(id)
    .fetch_optional(&mut *db)
    .await?
    else {
        return Ok(());
    };
    let state: String = row.get("state");
    let ttl: i32 = row.get("ttl");
    let kind = workload(&state, ttl);
    let started = std::time::Instant::now();
    let outcome = step(db, id, settings, &row, &state, ttl).await;
    telemetry.record(
        kind,
        *outcome.as_ref().unwrap_or(&ExecutionOutcome::Error),
        started,
    );
    outcome.map(|_| ())
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> std::result::Result<T, String> + Send + 'static,
) -> std::result::Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|_| Err("kubernetes task worker panicked".to_owned()))
}

async fn step(
    db: &mut PgConnection,
    id: &str,
    settings: &Settings,
    row: &sqlx::postgres::PgRow,
    state: &str,
    ttl: i32,
) -> Result<ExecutionOutcome> {
    let attempt = Uuid::parse_str(id)?;
    if matches!(workload(state, ttl), Workload::LaboratoryCleanup) {
        if ttl <= 0 {
            sqlx::query("UPDATE simulation.attempt SET state='expired' WHERE id=$1::uuid AND state IN ('queued','provisioning','ready','capturing')")
                .bind(id).execute(&mut *db).await?;
        }
        let removed = blocking(move || {
            learning_lab::kubectl_terminal::remove(attempt).map_err(|error| error.to_string())?;
            kind_rbac_lab::task::remove(attempt).map_err(|error| error.to_string())
        })
        .await;
        if let Err(error) = removed {
            eprintln!("Kubernetes task cleanup deferred for {id}: {error}");
            return backoff(db, id, false).await;
        }
        let updated =
            sqlx::query("UPDATE simulation.attempt SET cleaned_at=now() WHERE id=$1::uuid")
                .bind(id)
                .execute(&mut *db)
                .await?
                .rows_affected();
        return Ok(acknowledged(updated, ExecutionOutcome::Succeeded));
    }
    let specification: String = row.get("specification");
    let fingerprint: String = row.get("fingerprint");
    let task = match serde_json::from_str::<Task>(&specification)
        .ok()
        .filter(|task| task.format == kubernetes_task::FORMAT && task.validate().is_ok())
    {
        Some(task) => task,
        None => return fail(db, id).await,
    };
    match state {
        "queued" | "provisioning" => {
            if task.cluster.access == kubernetes_task::Access::ClusterAdmin && !settings.trusted {
                eprintln!(
                    "Kubernetes task {id} needs trusted learners (MATRIX_KIND_TRUSTED_LEARNERS=1)"
                );
                return fail(db, id).await;
            }
            let active: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM simulation.attempt
                 WHERE execution_provider='kubernetes-task' AND cleaned_at IS NULL AND id<>$1::uuid
                 AND state IN ('provisioning','ready','capturing')",
            )
            .bind(id)
            .fetch_one(&mut *db)
            .await?;
            if active >= settings.cluster_limit {
                sqlx::query("UPDATE simulation.attempt SET next_try=now()+interval '15 seconds' WHERE id=$1::uuid")
                    .bind(id)
                    .execute(&mut *db)
                    .await?;
                return Ok(ExecutionOutcome::Deferred);
            }
            sqlx::query("UPDATE simulation.attempt SET state='provisioning' WHERE id=$1::uuid AND state='queued'")
                .bind(id)
                .execute(&mut *db)
                .await?;
            let deadline = u64::try_from(row.get::<i64, _>("deadline"))?;
            let ttl_seconds = u32::try_from(ttl.max(1))?;
            let trusted = settings.trusted;
            let terminal_fingerprint = fingerprint.clone();
            let provisioned = blocking(move || {
                let provisioned =
                    kind_rbac_lab::task::provision(&task, attempt, ttl_seconds, trusted)
                        .map_err(|error| error.to_string())?;
                learning_lab::kubectl_terminal::ensure(
                    attempt,
                    &terminal_fingerprint,
                    deadline,
                    &provisioned.kubeconfig,
                )
                .map_err(|error| error.to_string())
            })
            .await;
            let runtime = match provisioned {
                Ok(runtime) => runtime,
                Err(error) => {
                    eprintln!("Kubernetes task provisioning deferred for {id}: {error}");
                    return backoff(db, id, true).await;
                }
            };
            let mut tx = db.begin().await?;
            let status: String = sqlx::query_scalar(
                "SELECT status FROM simulation.register_terminal_runtime($1::uuid,$2::uuid,$3,decode($4,'hex'))",
            )
            .bind(id)
            .bind(settings.host.to_string())
            .bind(&runtime.container_id)
            .bind(&runtime.scenario_fingerprint)
            .fetch_one(&mut *tx)
            .await?;
            if !matches!(status.as_str(), "registered" | "expired") {
                tx.rollback().await?;
                eprintln!("Kubernetes task terminal registration for {id} returned {status}");
                return backoff(db, id, true).await;
            }
            let state: Option<String> = sqlx::query_scalar(
                "UPDATE simulation.attempt SET state=CASE WHEN expires_at>clock_timestamp() THEN 'ready' ELSE 'expired' END,retries=0
                 WHERE id=$1::uuid AND state='provisioning' RETURNING state",
            )
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
            tx.commit().await?;
            Ok(if state.as_deref() == Some("ready") {
                ExecutionOutcome::Succeeded
            } else {
                ExecutionOutcome::Lost
            })
        }
        "capturing" => {
            // Close the learner's only path into the cluster before observing it,
            // so the evidence describes one final state.
            let graded_task = task.clone();
            let evaluation = blocking(move || {
                learning_lab::kubectl_terminal::remove(attempt)
                    .map_err(|error| error.to_string())?;
                kind_rbac_lab::task::grade(&graded_task, attempt).map_err(|error| error.to_string())
            })
            .await;
            let evaluation = match evaluation {
                Ok(evaluation) => evaluation,
                Err(error) => {
                    eprintln!("Kubernetes task grading deferred for {id}: {error}");
                    return backoff(db, id, true).await;
                }
            };
            let evidence = Evidence {
                format: EVIDENCE_FORMAT.to_owned(),
                scenario: task.id.clone(),
                version: task.version,
                fingerprint,
                checks: evaluation
                    .checks
                    .into_iter()
                    .map(|check| CheckEvidence {
                        id: check.id,
                        passed: check.passed,
                        points: check.points,
                    })
                    .collect(),
            };
            let mut tx = db.begin().await?;
            sqlx::query(
                "INSERT INTO simulation.submission(attempt_id,sealed_at,evidence,execution_provider)
                 VALUES ($1::uuid,clock_timestamp(),$2::jsonb,'kubernetes-task')",
            )
            .bind(id)
            .bind(serde_json::to_string(&evidence)?)
            .execute(&mut *tx)
            .await?;
            let updated = sqlx::query(
                "UPDATE simulation.attempt SET state='assessing',retries=0,next_try=now()
                 WHERE id=$1::uuid AND state='capturing'",
            )
            .bind(id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
            tx.commit().await?;
            Ok(acknowledged(updated, ExecutionOutcome::Succeeded))
        }
        "assessing" => {
            let encoded: String = sqlx::query_scalar(
                "SELECT evidence::text FROM simulation.submission WHERE attempt_id=$1::uuid",
            )
            .bind(id)
            .fetch_one(&mut *db)
            .await?;
            let graded = serde_json::from_str::<Evidence>(&encoded)
                .map_err(Into::into)
                .and_then(|evidence| grade(&task, &evidence, &fingerprint));
            let Ok(result) = graded else {
                return backoff(db, id, true).await;
            };
            let updated = sqlx::query(
                "UPDATE simulation.attempt SET result=$2::jsonb,state='completed',next_try=now()
                 WHERE id=$1::uuid AND state='assessing'",
            )
            .bind(id)
            .bind(serde_json::to_string(&result)?)
            .execute(&mut *db)
            .await?
            .rows_affected();
            Ok(acknowledged(updated, ExecutionOutcome::Succeeded))
        }
        _ => Ok(ExecutionOutcome::Lost),
    }
}

async fn fail(db: &mut PgConnection, id: &str) -> Result<ExecutionOutcome> {
    let updated = sqlx::query(
        "UPDATE simulation.attempt SET state='failed',next_try=now() WHERE id=$1::uuid
         AND state IN ('queued','provisioning','ready','capturing','assessing')",
    )
    .bind(id)
    .execute(&mut *db)
    .await?
    .rows_affected();
    Ok(acknowledged(updated, ExecutionOutcome::Failed))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task() -> Task {
        serde_json::from_str(include_str!(
            "../../../providers/kubernetes/examples/scale-web.task.json"
        ))
        .unwrap()
    }

    fn evidence(task: &Task, passed: &[bool]) -> Evidence {
        Evidence {
            format: EVIDENCE_FORMAT.to_owned(),
            scenario: task.id.clone(),
            version: task.version,
            fingerprint: "f".repeat(64),
            checks: task
                .checks
                .iter()
                .zip(passed)
                .map(|(check, passed)| CheckEvidence {
                    id: check.id.clone(),
                    passed: *passed,
                    points: check.points,
                })
                .collect(),
        }
    }

    #[test]
    fn grades_follow_the_task_checks_and_domain_score() {
        let task = task();
        let all = vec![true; task.checks.len()];
        let grade = grade(&task, &evidence(&task, &all), &"f".repeat(64)).unwrap();
        assert_eq!((grade.score, grade.maximum), (100, 100));
        assert_eq!(grade.criteria.len(), task.checks.len());
        assert_eq!(grade.evaluator, EVALUATOR);

        let mut some = vec![false; task.checks.len()];
        some[0] = true;
        let grade = grade_of(&task, &some);
        assert_eq!(grade.score, task.checks[0].points);
        assert_eq!(grade.criteria[1].earned, 0);
    }

    fn grade_of(task: &Task, passed: &[bool]) -> Grade {
        grade(task, &evidence(task, passed), &"f".repeat(64)).unwrap()
    }

    #[test]
    fn evidence_for_another_document_or_altered_checks_is_rejected() {
        let task = task();
        let all = vec![true; task.checks.len()];
        assert!(grade(&task, &evidence(&task, &all), &"e".repeat(64)).is_err());
        let mut altered = evidence(&task, &all);
        altered.checks[0].points += 1;
        assert!(grade(&task, &altered, &"f".repeat(64)).is_err());
        let mut short = evidence(&task, &all);
        short.checks.pop();
        assert!(grade(&task, &short, &"f".repeat(64)).is_err());
    }
}
