use super::Result;
use kind_rbac_lab::{
    kind::NODE_IMAGE,
    task::{ExamVerifyReport, VerifyReport},
};
use learning_domain::{kubernetes_exam, kubernetes_task};
use learning_lab::{Scenario, qualify_scenario};
use learning_telemetry::{ExecutionOutcome, WorkerTelemetry, Workload};
use sha2::{Digest, Sha256};
use sqlx::{Connection, PgConnection, Row, postgres::PgRow};
use std::{
    env, fmt,
    io::{self, Read},
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    time::timeout,
};
use uuid::Uuid;

// A composed exam (ADR 0019) is the largest scenario document.
const DOCUMENT_LIMIT: u64 = 1_048_576;
const REPORT_LIMIT: u64 = 65_536;
// Reserve five seconds inside the five-minute worker bound to kill and reap a
// child before the six-minute database lease can expire.
const RUN_TIMEOUT: Duration = Duration::from_secs(295);
// Kubernetes tasks create a kind cluster; their lease is 15 minutes (ADR 0018).
const KUBERNETES_TASK_TIMEOUT: Duration = Duration::from_secs(840);
// Exams create a cluster per context; their lease is 30 minutes (ADR 0019).
const KUBERNETES_EXAM_TIMEOUT: Duration = Duration::from_secs(1740);
const CHILD_ENVIRONMENT: [&str; 9] = [
    "PATH",
    "HOME",
    "XDG_RUNTIME_DIR",
    "DOCKER_HOST",
    "DOCKER_CONTEXT",
    "DOCKER_CONFIG",
    "DOCKER_API_VERSION",
    "DOCKER_TLS_VERIFY",
    "DOCKER_CERT_PATH",
];

pub(super) enum Mode {
    Once,
    Loop,
    Requested(String),
}

impl Mode {
    pub(super) fn requested(value: &str) -> Result<Self> {
        let id = Uuid::parse_str(value)?;
        if id.is_nil() {
            return Err("scenario qualification requires a revision UUID".into());
        }
        Ok(Self::Requested(id.to_string()))
    }

    fn requested_id(&self) -> Option<&str> {
        match self {
            Self::Requested(id) => Some(id),
            Self::Once | Self::Loop => None,
        }
    }

    fn is_once(&self) -> bool {
        matches!(self, Self::Once | Self::Requested(_))
    }
}

struct Claim {
    scenario_id: String,
    lease_token: String,
    document: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QualificationFailure {
    ProviderFailed,
    ProviderTimeout,
    InvalidReport,
}

impl QualificationFailure {
    fn code(self) -> &'static str {
        match self {
            Self::ProviderFailed => "provider_failed",
            Self::ProviderTimeout => "provider_timeout",
            Self::InvalidReport => "invalid_report",
        }
    }
}

impl fmt::Display for QualificationFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

#[derive(Clone, Copy, Debug)]
enum ClaimOutcome {
    Completed,
    /// The queue recorded the failure and scheduled another attempt.
    Retried(QualificationFailure),
    Failed(QualificationFailure),
    Lost,
}

impl ClaimOutcome {
    fn execution(self) -> ExecutionOutcome {
        match self {
            Self::Completed => ExecutionOutcome::Succeeded,
            Self::Retried(_) => ExecutionOutcome::Deferred,
            Self::Failed(_) => ExecutionOutcome::Failed,
            Self::Lost => ExecutionOutcome::Lost,
        }
    }
}

/// Qualification database failures exit nonzero, matching the ordinary lab
/// worker. The process supervisor reconnects by restarting with a fresh login.
pub(super) async fn run(mode: Mode, telemetry: &WorkerTelemetry) -> Result<()> {
    let mut db = PgConnection::connect(&env::var("DATABASE_URL")?).await?;
    loop {
        if telemetry.is_shutting_down() {
            return Ok(());
        }
        let Some(claim) = claim(&mut db, mode.requested_id()).await? else {
            if let Some(id) = mode.requested_id() {
                return Err(format!("no pending qualification for revision {id}").into());
            }
            if mode.is_once() {
                return Ok(());
            }
            if telemetry.sleep_or_shutdown(Duration::from_secs(1)).await {
                return Ok(());
            }
            continue;
        };
        let scenario_id = claim.scenario_id.clone();
        let contract = match format(&claim.document).as_deref() {
            Some(kubernetes_task::FORMAT) => kubernetes_task::FORMAT,
            Some(kubernetes_exam::FORMAT) => kubernetes_exam::FORMAT,
            _ => learning_lab::QUALIFICATION_CONTRACT,
        };
        let started = std::time::Instant::now();
        let outcome = match process_claim(&mut db, claim).await {
            Ok(outcome) => {
                telemetry.record(
                    Workload::ScenarioQualification,
                    outcome.execution(),
                    started,
                );
                outcome
            }
            Err(error) => {
                telemetry.record(
                    Workload::ScenarioQualification,
                    ExecutionOutcome::Error,
                    started,
                );
                return Err(error);
            }
        };
        match outcome {
            ClaimOutcome::Completed => println!("Qualified {scenario_id} under {contract}"),
            ClaimOutcome::Retried(failure) | ClaimOutcome::Failed(failure) => {
                eprintln!("Scenario qualification {scenario_id} failed ({failure})")
            }
            ClaimOutcome::Lost => {
                eprintln!("Scenario qualification {scenario_id} lost its lease or was cancelled")
            }
        }
        if let Mode::Requested(_) = mode {
            return match outcome {
                ClaimOutcome::Completed => Ok(()),
                ClaimOutcome::Retried(failure) | ClaimOutcome::Failed(failure) => {
                    Err(format!("scenario qualification failed ({failure})").into())
                }
                ClaimOutcome::Lost => {
                    Err("scenario qualification lease was lost or cancelled".into())
                }
            };
        }
        if mode.is_once() {
            return Ok(());
        }
    }
}

async fn claim(db: &mut PgConnection, requested: Option<&str>) -> Result<Option<Claim>> {
    let requested = requested.map(str::to_owned);
    let row: Option<PgRow> = sqlx::query(
        "SELECT scenario_id::text,lease_token::text,document
         FROM simulation.claim_scenario_qualification($1::uuid)",
    )
    .bind(requested)
    .fetch_optional(&mut *db)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let scenario_id: String = row.get("scenario_id");
    let lease_token: String = row.get("lease_token");
    if !canonical_uuid(&scenario_id) || !canonical_uuid(&lease_token) {
        return Err("qualification claim returned an invalid identity".into());
    }
    Ok(Some(Claim {
        scenario_id,
        lease_token,
        document: row.get("document"),
    }))
}

fn canonical_uuid(value: &str) -> bool {
    Uuid::parse_str(value).is_ok_and(|id| !id.is_nil() && id.to_string() == value)
}

async fn process_claim(db: &mut PgConnection, claim: Claim) -> Result<ClaimOutcome> {
    let mut command = match qualification_command() {
        Ok(command) => command,
        Err(_) => {
            return persist_failure(db, &claim, QualificationFailure::ProviderFailed).await;
        }
    };
    let budget = match format(&claim.document).as_deref() {
        Some(kubernetes_task::FORMAT) => KUBERNETES_TASK_TIMEOUT,
        Some(kubernetes_exam::FORMAT) => KUBERNETES_EXAM_TIMEOUT,
        _ => RUN_TIMEOUT,
    };
    match run_provider(&mut command, &claim.document, budget).await {
        Ok(report) => {
            let status: String = sqlx::query_scalar(
                "SELECT simulation.finish_scenario_qualification($1::uuid,$2::uuid,$3::jsonb)",
            )
            .bind(&claim.scenario_id)
            .bind(&claim.lease_token)
            .bind(report)
            .fetch_one(&mut *db)
            .await?;
            finish_outcome(&status)
        }
        Err(failure) => persist_failure(db, &claim, failure).await,
    }
}

async fn persist_failure(
    db: &mut PgConnection,
    claim: &Claim,
    failure: QualificationFailure,
) -> Result<ClaimOutcome> {
    let status: String =
        sqlx::query_scalar("SELECT simulation.fail_scenario_qualification($1::uuid,$2::uuid,$3)")
            .bind(&claim.scenario_id)
            .bind(&claim.lease_token)
            .bind(failure.code())
            .fetch_one(&mut *db)
            .await?;
    failure_outcome(&status, failure)
}

fn finish_outcome(status: &str) -> Result<ClaimOutcome> {
    match status {
        "completed" | "replayed" => Ok(ClaimOutcome::Completed),
        "lost" | "cancelled" => Ok(ClaimOutcome::Lost),
        // The database has already persisted invalid_report and consumed the
        // lease before returning this status; a second fail call would be lost.
        "invalid" => Ok(ClaimOutcome::Failed(QualificationFailure::InvalidReport)),
        _ => Err(format!("invalid qualification finish status ({status})").into()),
    }
}

fn failure_outcome(status: &str, failure: QualificationFailure) -> Result<ClaimOutcome> {
    match status {
        "retry" => Ok(ClaimOutcome::Retried(failure)),
        "failed" => Ok(ClaimOutcome::Failed(failure)),
        "lost" | "cancelled" => Ok(ClaimOutcome::Lost),
        "invalid" => Err("qualification failure code was rejected".into()),
        _ => Err(format!("invalid qualification failure status ({status})").into()),
    }
}

fn qualification_command() -> Result<Command> {
    let mut command = Command::new(env::current_exe()?);
    command.arg("--qualification-child").env_clear();
    for key in CHILD_ENVIRONMENT {
        if let Some(value) = env::var_os(key) {
            command.env(key, value);
        }
    }
    command.stderr(Stdio::null());
    Ok(command)
}

// The provider has synchronous Docker calls. Run them beyond the SQL login
// and terminate this subprocess if it cannot produce a bounded response.
// The host reaper independently removes any expired or paused containers.
async fn run_provider(
    command: &mut Command,
    document: &str,
    budget: Duration,
) -> std::result::Result<String, QualificationFailure> {
    if document.len() > DOCUMENT_LIMIT as usize {
        return Err(QualificationFailure::ProviderFailed);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| QualificationFailure::ProviderFailed)?;
    let completed = timeout(budget, async {
        let mut input = child
            .stdin
            .take()
            .ok_or(QualificationFailure::ProviderFailed)?;
        input
            .write_all(document.as_bytes())
            .await
            .map_err(|_| QualificationFailure::ProviderFailed)?;
        drop(input);

        let mut report = Vec::new();
        child
            .stdout
            .take()
            .ok_or(QualificationFailure::ProviderFailed)?
            .take(REPORT_LIMIT + 1)
            .read_to_end(&mut report)
            .await
            .map_err(|_| QualificationFailure::ProviderFailed)?;
        let success = child
            .wait()
            .await
            .map_err(|_| QualificationFailure::ProviderFailed)?
            .success();
        if !success {
            return Err(QualificationFailure::ProviderFailed);
        }
        if report.len() > REPORT_LIMIT as usize {
            return Err(QualificationFailure::InvalidReport);
        }
        let report = String::from_utf8(report).map_err(|_| QualificationFailure::InvalidReport)?;
        let value: serde_json::Value =
            serde_json::from_str(&report).map_err(|_| QualificationFailure::InvalidReport)?;
        if !value.is_object() {
            return Err(QualificationFailure::InvalidReport);
        }
        Ok(report)
    })
    .await;
    match completed {
        Ok(result) => result,
        Err(_) => {
            let _ = child.start_kill();
            let _ = timeout(Duration::from_secs(5), child.wait()).await;
            Err(QualificationFailure::ProviderTimeout)
        }
    }
}

pub(super) fn run_child() -> Result<()> {
    let mut document = String::new();
    io::stdin()
        .take(DOCUMENT_LIMIT + 1)
        .read_to_string(&mut document)?;
    if document.len() > DOCUMENT_LIMIT as usize {
        return Err("qualification document exceeded its size limit".into());
    }
    if is_kubernetes_task(&document) {
        let report = qualify_kubernetes_task(&document)?;
        println!("{}", serde_json::to_string(&report)?);
        return Ok(());
    }
    if format(&document).as_deref() == Some(kubernetes_exam::FORMAT) {
        let report = qualify_kubernetes_exam(&document)?;
        println!("{}", serde_json::to_string(&report)?);
        return Ok(());
    }
    let scenario = Scenario::load(&document).map_err(|_| "invalid stored provider document")?;
    let report = qualify_scenario(&scenario)?;
    println!("{}", serde_json::to_string(&report)?);
    Ok(())
}

fn format(document: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(document)
        .ok()?
        .get("format")?
        .as_str()
        .map(str::to_owned)
}

/// Verify a whole exam on its clusters and report the evidence PostgreSQL
/// checks against the stored document (ADR 0019).
fn qualify_kubernetes_exam(document: &str) -> Result<serde_json::Value> {
    let exam: kubernetes_exam::Exam =
        serde_json::from_str(document).map_err(|_| "invalid stored kubernetes exam")?;
    let report = kind_rbac_lab::task::verify_exam(&exam)?;
    Ok(kubernetes_exam_report(document, &report))
}

fn kubernetes_exam_report(document: &str, report: &ExamVerifyReport) -> serde_json::Value {
    serde_json::json!({
        "contract": kubernetes_exam::FORMAT,
        "evaluator": "kubernetes-exam/1",
        "scenario": report.exam,
        "version": report.version,
        "scenario_fingerprint": hex(&Sha256::digest(document.as_bytes())),
        "node_image": NODE_IMAGE,
        "tasks": report.tasks,
    })
}

fn is_kubernetes_task(document: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(document).is_ok_and(|value| {
        value.get("format").and_then(serde_json::Value::as_str) == Some(kubernetes_task::FORMAT)
    })
}

/// Verify a task on a disposable cluster and report the evidence PostgreSQL
/// checks against the stored document (ADR 0018).
fn qualify_kubernetes_task(document: &str) -> Result<serde_json::Value> {
    let task: kubernetes_task::Task =
        serde_json::from_str(document).map_err(|_| "invalid stored kubernetes task")?;
    let report = kind_rbac_lab::task::verify(&task)?;
    Ok(kubernetes_task_report(document, &report))
}

fn kubernetes_task_report(document: &str, report: &VerifyReport) -> serde_json::Value {
    serde_json::json!({
        "contract": kubernetes_task::FORMAT,
        "evaluator": "kubernetes-task/1",
        "scenario": report.task,
        "version": report.version,
        "scenario_fingerprint": hex(&Sha256::digest(document.as_bytes())),
        "node_image": NODE_IMAGE,
        "setup": report.setup,
        "solution": report.solution,
    })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kubernetes_task_reports_carry_the_document_fingerprint() {
        use kind_rbac_lab::task::{CheckResult, Evaluation};
        let document = r#"{"format":"kubernetes-task/v1","id":"t"}"#;
        assert!(is_kubernetes_task(document));
        assert!(!is_kubernetes_task(r#"{"id":"t"}"#));
        let evaluation = |passed| Evaluation {
            score: if passed { 100 } else { 0 },
            checks: vec![CheckResult {
                id: "a".into(),
                passed,
                points: 100,
            }],
        };
        let report = kubernetes_task_report(
            document,
            &VerifyReport {
                task: "t".into(),
                version: 1,
                setup: evaluation(false),
                solution: evaluation(true),
            },
        );
        assert_eq!(report["contract"], "kubernetes-task/v1");
        assert_eq!(
            report["scenario_fingerprint"],
            hex(&Sha256::digest(document.as_bytes()))
        );
        assert_eq!(report["solution"]["checks"][0]["passed"], true);
        assert_eq!(report.as_object().unwrap().len(), 8);
    }

    #[tokio::test]
    async fn stalled_and_failed_providers_have_distinct_bounded_codes() {
        let mut command = Command::new("/bin/sleep");
        command.arg("5");
        let error = run_provider(&mut command, "", Duration::from_millis(30))
            .await
            .unwrap_err();
        assert_eq!(error, QualificationFailure::ProviderTimeout);

        let mut command = Command::new("/bin/sh");
        command.args(["-c", "exit 7"]);
        let error = run_provider(&mut command, "", Duration::from_secs(1))
            .await
            .unwrap_err();
        assert_eq!(error, QualificationFailure::ProviderFailed);
    }

    #[tokio::test]
    async fn malformed_successful_output_is_an_invalid_report() {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "printf 'not-json'"]);

        let error = run_provider(&mut command, "", Duration::from_secs(1))
            .await
            .unwrap_err();

        assert_eq!(error, QualificationFailure::InvalidReport);
    }

    #[tokio::test]
    async fn successful_object_report_is_preserved_for_database_validation() {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "printf '{\"contract\":\"test\"}'"]);

        let report = run_provider(&mut command, "", Duration::from_secs(1))
            .await
            .unwrap();

        assert_eq!(report, r#"{"contract":"test"}"#);
    }

    #[test]
    fn provider_child_inherits_only_the_explicit_docker_environment() {
        let command = qualification_command().unwrap();
        let keys = command
            .as_std()
            .get_envs()
            .filter_map(|(key, value)| value.map(|_| key.to_string_lossy().into_owned()))
            .collect::<Vec<_>>();

        assert!(
            keys.iter()
                .all(|key| CHILD_ENVIRONMENT.contains(&key.as_str()))
        );
        assert!(!keys.iter().any(|key| key == "DATABASE_URL"));
    }

    #[test]
    fn requested_mode_accepts_uuid_forms_and_binds_the_canonical_value() {
        let mode = Mode::requested("123e4567e89b12d3a456426614174000").unwrap();

        assert_eq!(
            mode.requested_id(),
            Some("123e4567-e89b-12d3-a456-426614174000")
        );
        assert!(Mode::requested("00000000-0000-0000-0000-000000000000").is_err());
    }

    #[test]
    fn database_statuses_are_closed_and_failure_codes_are_fixed() {
        assert_eq!(
            QualificationFailure::ProviderFailed.code(),
            "provider_failed"
        );
        assert_eq!(
            QualificationFailure::ProviderTimeout.code(),
            "provider_timeout"
        );
        assert_eq!(QualificationFailure::InvalidReport.code(), "invalid_report");
        assert!(matches!(
            finish_outcome("completed").unwrap(),
            ClaimOutcome::Completed
        ));
        assert!(matches!(
            finish_outcome("replayed").unwrap(),
            ClaimOutcome::Completed
        ));
        assert!(matches!(
            finish_outcome("lost").unwrap(),
            ClaimOutcome::Lost
        ));
        assert!(matches!(
            finish_outcome("cancelled").unwrap(),
            ClaimOutcome::Lost
        ));
        assert!(matches!(
            finish_outcome("invalid").unwrap(),
            ClaimOutcome::Failed(QualificationFailure::InvalidReport)
        ));
        assert!(finish_outcome("created").is_err());
        assert!(matches!(
            failure_outcome("retry", QualificationFailure::ProviderTimeout).unwrap(),
            ClaimOutcome::Retried(QualificationFailure::ProviderTimeout)
        ));
        assert!(matches!(
            ClaimOutcome::Retried(QualificationFailure::ProviderTimeout).execution(),
            ExecutionOutcome::Deferred
        ));
        assert!(matches!(
            ClaimOutcome::Failed(QualificationFailure::ProviderFailed).execution(),
            ExecutionOutcome::Failed
        ));
        assert!(matches!(
            failure_outcome("failed", QualificationFailure::ProviderFailed).unwrap(),
            ClaimOutcome::Failed(QualificationFailure::ProviderFailed)
        ));
        assert!(matches!(
            failure_outcome("lost", QualificationFailure::ProviderFailed).unwrap(),
            ClaimOutcome::Lost
        ));
        assert!(matches!(
            failure_outcome("cancelled", QualificationFailure::ProviderFailed).unwrap(),
            ClaimOutcome::Lost
        ));
        assert!(failure_outcome("invalid", QualificationFailure::ProviderFailed).is_err());
    }
}
