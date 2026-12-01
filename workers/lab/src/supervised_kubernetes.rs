use std::{
    env,
    fs::File,
    io::Read,
    path::Path,
    time::{Duration, Instant},
};

use kind_rbac_lab::{capture_authorization, replay_authorization, validate_authorization_policy};
use learning_telemetry::{ExecutionOutcome, WorkerTelemetry, Workload};
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use super::Result;

const MAX_POLICY_BYTES: u64 = 64 * 1024;
const POLL_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Clone, Copy)]
pub(crate) enum Stage {
    Capture,
    Grade,
}

type Job = (String, String, String, String, Option<String>);

impl Stage {
    pub(crate) fn from_argument(value: &str) -> Option<(Self, bool)> {
        match value {
            "--kubernetes-capture-once" => Some((Self::Capture, true)),
            "--kubernetes-capture-loop" => Some((Self::Capture, false)),
            "--kubernetes-grade-once" => Some((Self::Grade, true)),
            "--kubernetes-grade-loop" => Some((Self::Grade, false)),
            _ => None,
        }
    }

    async fn claim(self, db: &mut PgConnection) -> Result<Option<Job>> {
        let statement = match self {
            Self::Capture => {
                "SELECT attempt_id::text,lease_id::text,specification,policy,evidence
                              FROM simulation.claim_supervised_kubernetes_capture()"
            }
            Self::Grade => {
                "SELECT attempt_id::text,lease_id::text,specification,policy,evidence
                            FROM simulation.claim_supervised_kubernetes_grade()"
            }
        };
        Ok(sqlx::query_as(statement).fetch_optional(db).await?)
    }

    async fn acknowledge(
        self,
        db: &mut PgConnection,
        attempt: &str,
        lease: &str,
        payload: &str,
    ) -> Result<bool> {
        let statement = match self {
            Self::Capture => {
                "SELECT simulation.seal_supervised_kubernetes_lab($1::uuid,$2::uuid,$3::jsonb)"
            }
            Self::Grade => {
                "SELECT simulation.complete_supervised_kubernetes_lab($1::uuid,$2::uuid,$3::jsonb)"
            }
        };
        Ok(sqlx::query_scalar(statement)
            .bind(attempt)
            .bind(lease)
            .bind(payload)
            .fetch_one(db)
            .await?)
    }

    async fn defer(self, db: &mut PgConnection, attempt: &str, lease: &str) -> Result<bool> {
        let statement = match self {
            Self::Capture => {
                "SELECT simulation.defer_supervised_kubernetes_capture($1::uuid,$2::uuid)"
            }
            Self::Grade => "SELECT simulation.defer_supervised_kubernetes_grade($1::uuid,$2::uuid)",
        };
        Ok(sqlx::query_scalar(statement)
            .bind(attempt)
            .bind(lease)
            .fetch_one(db)
            .await?)
    }
}

pub(crate) async fn request(
    attempt: &str,
    edition: &str,
    scenario: &str,
    path: &str,
) -> Result<()> {
    for id in [attempt, edition, scenario] {
        if Uuid::parse_str(id)?.is_nil() {
            return Err("Kubernetes laboratory identifiers must be nonempty UUIDs".into());
        }
    }
    let path = Path::new(path);
    if !path.metadata()?.is_file() {
        return Err("Kubernetes policy must be a regular file".into());
    }
    let mut policy = String::new();
    File::open(path)?
        .take(MAX_POLICY_BYTES + 1)
        .read_to_string(&mut policy)?;
    if policy.len() as u64 > MAX_POLICY_BYTES {
        return Err("Kubernetes policy exceeds 64 KiB".into());
    }
    validate_authorization_policy(&policy)?;
    let learner_session = env::var("MATRIX_SESSION_TOKEN")?;
    let mut db = PgConnection::connect(&env::var("DATABASE_URL")?).await?;
    let id: Option<String> = sqlx::query_scalar(
        "SELECT simulation.request_supervised_kubernetes_lab($1,$2::uuid,$3::uuid,$4::uuid,$5::jsonb)::text",
    )
    .bind(learner_session)
    .bind(attempt)
    .bind(edition)
    .bind(scenario)
    .bind(policy)
    .fetch_one(&mut db)
    .await?;
    println!(
        "{}",
        id.ok_or("supervised Kubernetes attempt was not admitted")?
    );
    Ok(())
}

pub(crate) async fn run(stage: Stage, once: bool, telemetry: &WorkerTelemetry) -> Result<()> {
    let mut db = PgConnection::connect(&env::var("DATABASE_URL")?).await?;
    loop {
        if telemetry.is_shutting_down() {
            return Ok(());
        }
        let job = stage.claim(&mut db).await?;
        let Some((attempt, lease, specification, policy, source)) = job else {
            if once || telemetry.sleep_or_shutdown(POLL_INTERVAL).await {
                return Ok(());
            }
            continue;
        };
        let start = Instant::now();
        let payload = match stage {
            // The SQL lease is already committed. Provisioning holds no transaction open.
            Stage::Capture => tokio::task::spawn_blocking(move || {
                capture_authorization(&specification, &policy).map_err(|error| error.to_string())
            })
            .await
            .unwrap_or_else(|_| Err("capture task stopped before returning evidence".into())),
            Stage::Grade => match source {
                Some(evidence) => replay_authorization(&specification, &policy, &evidence)
                    .map_err(|error| error.to_string()),
                None => Err("sealed authorization evidence is missing".into()),
            },
        };
        let outcome = match payload {
            Ok(output)
                if stage
                    .acknowledge(&mut db, &attempt, &lease, &output)
                    .await? =>
            {
                ExecutionOutcome::Succeeded
            }
            Ok(_) => ExecutionOutcome::Lost,
            Err(error) => {
                eprintln!("Supervised Kubernetes operation deferred for {attempt}. {error}");
                if stage.defer(&mut db, &attempt, &lease).await? {
                    ExecutionOutcome::Error
                } else {
                    ExecutionOutcome::Lost
                }
            }
        };
        telemetry.record(Workload::LaboratoryWork, outcome, start);
        if once {
            return Ok(());
        }
    }
}
