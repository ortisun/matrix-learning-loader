use learning_lab::{Container, Scenario};
use learning_telemetry::{ExecutionOutcome, WorkerTelemetry, Workload};
use sqlx::{Connection, PgConnection, Row};
use std::{
    env,
    error::Error,
    time::{Duration, Instant},
};
use uuid::Uuid;

mod kubernetes_tasks;
mod qualification;
mod supervised_kubernetes;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

// A dedicated connection holds the lock across short transactions. A worker crash releases it.
async fn tick(
    db: &mut PgConnection,
    runtime_host: Option<Uuid>,
    telemetry: &WorkerTelemetry,
) -> Result<bool> {
    let candidates: Vec<String> = sqlx::query_scalar(
        "SELECT id::text FROM simulation.attempt
        WHERE execution_provider='container' AND (cleaned_at IS NULL OR state='assessing')
        AND next_try<=now() AND (state<>'ready' OR expires_at<=now())
        AND (practical_blueprint_id IS NULL OR state NOT IN ('queued','provisioning')
             OR expires_at<=now() OR $1)
        AND (state<>'capturing' OR expires_at<=clock_timestamp()
             OR terminal_io_until IS NULL OR terminal_io_until<=clock_timestamp())
        ORDER BY next_try,created_at LIMIT 32",
    )
    .bind(runtime_host.is_some())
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
        let result = process(db, &id, runtime_host, telemetry).await;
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
    runtime_host: Option<Uuid>,
    telemetry: &WorkerTelemetry,
) -> Result<()> {
    let Some(row) = sqlx::query(
        "SELECT state,specification::text,practical_blueprint_id IS NOT NULL AS terminal_required,
         ceil(extract(epoch FROM expires_at))::bigint AS deadline,ceil(extract(epoch FROM expires_at-now()))::int AS ttl
        FROM simulation.attempt WHERE id=$1::uuid AND execution_provider='container'
        AND (cleaned_at IS NULL OR state='assessing') AND next_try<=now()",
    )
    .bind(id)
    .fetch_optional(&mut *db)
    .await?
    else {
        return Ok(());
    };
    let ttl: i32 = row.get("ttl");
    let state: String = row.get("state");
    let workload = workload(&state, ttl);
    let started = Instant::now();
    match process_claim(db, id, runtime_host, row, &state, ttl).await {
        Ok(outcome) => {
            telemetry.record(workload, outcome, started);
            Ok(())
        }
        Err(error) => {
            telemetry.record(workload, ExecutionOutcome::Error, started);
            Err(error)
        }
    }
}

async fn process_claim(
    db: &mut PgConnection,
    id: &str,
    runtime_host: Option<Uuid>,
    row: sqlx::postgres::PgRow,
    state: &str,
    ttl: i32,
) -> Result<ExecutionOutcome> {
    let container = Container {
        id: Uuid::parse_str(id)?,
    };
    if matches!(workload(state, ttl), Workload::LaboratoryCleanup) {
        if ttl <= 0 {
            sqlx::query("UPDATE simulation.attempt SET state='expired' WHERE id=$1::uuid AND state IN ('queued','provisioning','ready','capturing')").bind(id).execute(&mut *db).await?;
        }
        if container.cleanup().is_ok() {
            let updated =
                sqlx::query("UPDATE simulation.attempt SET cleaned_at=now() WHERE id=$1::uuid")
                    .bind(id)
                    .execute(&mut *db)
                    .await?
                    .rows_affected();
            return Ok(acknowledged(updated, ExecutionOutcome::Succeeded));
        } else {
            return backoff(db, id, false).await;
        }
    }
    let spec: String = row.get("specification");
    let scenario = match Scenario::load(&spec) {
        Ok(s) => s,
        Err(_) => {
            let updated =
                sqlx::query("UPDATE simulation.attempt SET state='failed' WHERE id=$1::uuid")
                    .bind(id)
                    .execute(&mut *db)
                    .await?
                    .rows_affected();
            return Ok(acknowledged(updated, ExecutionOutcome::Failed));
        }
    };
    match state {
        "queued" | "provisioning" => {
            sqlx::query("UPDATE simulation.attempt SET state='provisioning' WHERE id=$1::uuid")
                .bind(id)
                .execute(&mut *db)
                .await?;
            let deadline = u64::try_from(row.get::<i64, _>("deadline"))?;
            if Container::ensure(&scenario, container.id, deadline).is_err() {
                return backoff(db, id, true).await;
            }
            let metadata = match runtime_host {
                Some(host) => match container.verified_terminal_runtime(&scenario, deadline) {
                    Ok(runtime) => Some((host, runtime)),
                    Err(_) => {
                        return backoff(db, id, true).await;
                    }
                },
                None => None,
            };
            let mut tx = db.begin().await?;
            if let Some((host, runtime)) = metadata {
                let status: String = sqlx::query_scalar(
                    "SELECT status FROM simulation.register_terminal_runtime($1::uuid,$2::uuid,$3,decode($4,'hex'))",
                )
                .bind(runtime.attempt_id.to_string())
                .bind(host.to_string())
                .bind(runtime.container_id)
                .bind(runtime.scenario_fingerprint)
                .fetch_one(&mut *tx)
                .await?;
                if !matches!(
                    status.as_str(),
                    "registered" | "not_allowlisted" | "expired"
                ) || (status == "not_allowlisted" && row.get::<bool, _>("terminal_required"))
                {
                    tx.rollback().await?;
                    return backoff(db, id, true).await;
                }
            }
            let state: Option<String> = sqlx::query_scalar(
                "UPDATE simulation.attempt SET state=CASE WHEN expires_at>clock_timestamp() THEN 'ready' ELSE 'expired' END,retries=0
                 WHERE id=$1::uuid AND state='provisioning' RETURNING state",
            ).bind(id).fetch_optional(&mut *tx).await?;
            tx.commit().await?;
            Ok(if state.as_deref() == Some("ready") {
                ExecutionOutcome::Succeeded
            } else {
                ExecutionOutcome::Lost
            })
        }
        "capturing" => {
            // Selection may precede the last committed terminal operation. The
            // worker advisory lock is held here; wait for its durable horizon
            // without spending a retry or holding a transaction across Docker.
            let may_seal: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM simulation.attempt
                 WHERE id=$1::uuid AND state='capturing' AND cleaned_at IS NULL
                 AND expires_at>clock_timestamp()
                 AND (terminal_io_until IS NULL OR terminal_io_until<=clock_timestamp()))",
            )
            .bind(id)
            .fetch_one(&mut *db)
            .await?;
            if !may_seal {
                return Ok(ExecutionOutcome::Lost);
            }
            if container.seal().is_err() {
                return backoff(db, id, true).await;
            }
            let sealed: Option<String> = sqlx::query_scalar(
                "SELECT clock_timestamp()::text FROM simulation.attempt
                 WHERE id=$1::uuid AND state='capturing' AND cleaned_at IS NULL
                 AND expires_at>clock_timestamp()
                 AND (terminal_io_until IS NULL OR terminal_io_until<=clock_timestamp())",
            )
            .bind(id)
            .fetch_optional(&mut *db)
            .await?;
            let Some(sealed) = sealed else {
                return Ok(ExecutionOutcome::Lost);
            };
            match container.capture(&scenario) {
                Ok(evidence) => {
                    let encoded = serde_json::to_string(&evidence)?;
                    let mut tx = db.begin().await?;
                    sqlx::query(
                        "INSERT INTO simulation.submission(attempt_id,sealed_at,evidence)
                                 VALUES ($1::uuid,$2::timestamptz,$3::jsonb)",
                    )
                    .bind(id)
                    .bind(sealed)
                    .bind(encoded)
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
                Err(_) => backoff(db, id, true).await,
            }
        }
        "assessing" => {
            let encoded: String = sqlx::query_scalar(
                "SELECT evidence::text FROM simulation.submission WHERE attempt_id=$1::uuid",
            )
            .bind(id)
            .fetch_one(&mut *db)
            .await?;
            let result = serde_json::from_str(&encoded)
                .map_err(Into::into)
                .and_then(|submission| scenario.evaluate(&submission));
            let Ok(result) = result else {
                return backoff(db, id, true).await;
            };
            let updated = sqlx::query("UPDATE simulation.attempt SET result=$2::jsonb,state='completed',next_try=now() WHERE id=$1::uuid AND state='assessing'")
                .bind(id).bind(serde_json::to_string(&result)?).execute(&mut *db).await?.rows_affected();
            Ok(acknowledged(updated, ExecutionOutcome::Succeeded))
        }
        _ => Ok(ExecutionOutcome::Lost),
    }
}
async fn backoff(db: &mut PgConnection, id: &str, terminal: bool) -> Result<ExecutionOutcome> {
    let state: Option<String> = sqlx::query_scalar("UPDATE simulation.attempt SET retries=retries+1,next_try=now()+interval '1 second'*(1<<least(retries,6)),
        state=CASE WHEN $2 AND retries>=4 THEN 'failed' ELSE state END WHERE id=$1::uuid RETURNING state")
        .bind(id)
        .bind(terminal)
        .fetch_optional(db)
        .await?;
    eprintln!("Lab operation deferred for {id}");
    Ok(backoff_outcome(terminal, state.as_deref()))
}

fn workload(state: &str, ttl: i32) -> Workload {
    if matches!(state, "completed" | "failed" | "expired") || (ttl <= 0 && state != "assessing") {
        Workload::LaboratoryCleanup
    } else {
        Workload::LaboratoryWork
    }
}

fn acknowledged(rows_affected: u64, outcome: ExecutionOutcome) -> ExecutionOutcome {
    if rows_affected == 0 {
        ExecutionOutcome::Lost
    } else {
        outcome
    }
}

fn backoff_outcome(terminal: bool, state: Option<&str>) -> ExecutionOutcome {
    match state {
        None => ExecutionOutcome::Lost,
        Some("failed") if terminal => ExecutionOutcome::Failed,
        Some(_) => ExecutionOutcome::Deferred,
    }
}
#[tokio::main]
async fn main() -> Result<()> {
    let arguments = env::args().skip(1).collect::<Vec<_>>();
    if let [option, attempt, edition, scenario, policy] = arguments.as_slice()
        && option == "--request-kubernetes"
    {
        return supervised_kubernetes::request(attempt, edition, scenario, policy).await;
    }
    if let [option] = arguments.as_slice()
        && let Some((stage, once)) = supervised_kubernetes::Stage::from_argument(option)
    {
        let telemetry = WorkerTelemetry::from_environment("lab-worker").with_shutdown_signal();
        let result = supervised_kubernetes::run(stage, once, &telemetry).await;
        telemetry.shutdown().await;
        return result;
    }
    let kubernetes_tasks = match arguments.as_slice() {
        [option] if option == "--kubernetes-tasks-once" => Some(true),
        [option] if option == "--kubernetes-tasks-loop" => Some(false),
        _ => None,
    };
    if let Some(once) = kubernetes_tasks {
        let telemetry = WorkerTelemetry::from_environment("lab-worker").with_shutdown_signal();
        let result = kubernetes_tasks::run(once, &telemetry).await;
        telemetry.shutdown().await;
        return result;
    }
    if arguments == ["--qualification-child"] {
        return qualification::run_child();
    }
    let qualification_mode = match arguments.as_slice() {
        [option] if option == "--qualification-once" => Some(qualification::Mode::Once),
        [option] if option == "--qualification-loop" => Some(qualification::Mode::Loop),
        [option, scenario_id] if option == "--qualify-scenario" => {
            Some(qualification::Mode::requested(scenario_id)?)
        }
        _ => None,
    };
    if let Some(mode) = qualification_mode {
        let telemetry = WorkerTelemetry::from_environment("lab-worker").with_shutdown_signal();
        let result = qualification::run(mode, &telemetry).await;
        telemetry.shutdown().await;
        return result;
    }
    let once = match arguments.as_slice() {
        [] => false,
        [option] if option == "--once" => true,
        _ => {
            return Err(
                "usage: lab-worker [--once | --qualification-once | --qualification-loop | --qualify-scenario REVISION_UUID | --request-kubernetes ATTEMPT_UUID EDITION_UUID SCENARIO_UUID POLICY_JSON | --kubernetes-capture-once | --kubernetes-capture-loop | --kubernetes-grade-once | --kubernetes-grade-loop | --kubernetes-tasks-once | --kubernetes-tasks-loop]"
                    .into(),
            );
        }
    };
    let telemetry = WorkerTelemetry::from_environment("lab-worker");
    let result = run(once, &telemetry).await;
    telemetry.shutdown().await;
    result
}

async fn run(once: bool, telemetry: &WorkerTelemetry) -> Result<()> {
    let runtime_host = match env::var("LAB_TERMINAL_REGISTRATION_ENABLED").as_deref() {
        Ok("true") => {
            let host = Uuid::parse_str(&env::var("LAB_HOST_ID")?)?;
            if host.is_nil() {
                return Err("LAB_HOST_ID must identify the execution host".into());
            }
            Some(host)
        }
        Ok("false") | Err(env::VarError::NotPresent) => None,
        _ => return Err("LAB_TERMINAL_REGISTRATION_ENABLED must be true or false".into()),
    };
    let mut db = PgConnection::connect(&env::var("DATABASE_URL")?).await?;
    loop {
        if telemetry.is_shutting_down() {
            return Ok(());
        }
        let processed = tick(&mut db, runtime_host, telemetry).await?;
        if once {
            return Ok(());
        }
        if !processed && telemetry.sleep_or_shutdown(Duration::from_secs(1)).await {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleanup_workload_matches_the_worker_cleanup_branch() {
        for state in ["completed", "failed", "expired"] {
            assert!(matches!(workload(state, 60), Workload::LaboratoryCleanup));
        }
        assert!(matches!(workload("ready", 0), Workload::LaboratoryCleanup));
        assert!(matches!(workload("assessing", 0), Workload::LaboratoryWork));
        assert!(matches!(
            workload("capturing", 60),
            Workload::LaboratoryWork
        ));
    }

    #[test]
    fn authoritative_acknowledgements_distinguish_success_retry_failure_and_loss() {
        assert!(matches!(
            acknowledged(1, ExecutionOutcome::Succeeded),
            ExecutionOutcome::Succeeded
        ));
        assert!(matches!(
            acknowledged(0, ExecutionOutcome::Succeeded),
            ExecutionOutcome::Lost
        ));
        assert!(matches!(
            backoff_outcome(true, Some("capturing")),
            ExecutionOutcome::Deferred
        ));
        assert!(matches!(
            backoff_outcome(true, Some("failed")),
            ExecutionOutcome::Failed
        ));
        assert!(matches!(
            backoff_outcome(false, Some("failed")),
            ExecutionOutcome::Deferred
        ));
        assert!(matches!(
            backoff_outcome(false, None),
            ExecutionOutcome::Lost
        ));
    }
}
