use learning_domain::examination::{GradingInput, grade};
use learning_telemetry::{ExecutionOutcome, WorkerTelemetry, Workload};
use sqlx::{
    ConnectOptions, Connection, PgConnection, Postgres, Transaction, postgres::PgConnectOptions,
};
use std::{
    env,
    process::ExitCode,
    time::{Duration, Instant},
};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const PROCESS_TIMEOUT: Duration = Duration::from_secs(20);
const IDLE_INTERVAL: Duration = Duration::from_secs(2);
const BUSY_INTERVAL: Duration = Duration::from_millis(250);
const MAX_BACKOFF: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Deferral {
    InvalidSnapshot,
    InvalidResult,
}

impl Deferral {
    fn code(self) -> &'static str {
        match self {
            Self::InvalidSnapshot => "invalid_snapshot",
            Self::InvalidResult => "invalid_result",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Idle,
    Submitted,
    Deferred(Deferral),
    Quarantined(Deferral),
}

impl Outcome {
    fn log(&self) {
        match self {
            Self::Idle => println!("examination-worker status=idle"),
            Self::Submitted => println!("examination-worker status=submitted"),
            Self::Deferred(reason) => eprintln!(
                "examination-worker status=deferred reason={}; inspect the examination retry queue",
                reason.code()
            ),
            Self::Quarantined(reason) => eprintln!(
                "examination-worker status=quarantined reason={}; operator review is required",
                reason.code()
            ),
        }
    }
}

// Never retain or display database messages: they can contain private material.
#[derive(Debug)]
struct Failure {
    stage: &'static str,
    advice: &'static str,
}

impl Failure {
    fn database(stage: &'static str, error: sqlx::Error) -> Self {
        let code = error.as_database_error().and_then(|error| error.code());
        let advice = match code.as_deref() {
            Some("42501") => "check the examination worker role's schema and function grants",
            Some("42883") => "apply the examination worker database migration",
            Some("57014" | "55P03" | "25P03") => {
                "check database load, lock waits and worker timeouts"
            }
            _ => "check database connectivity, availability and the worker role configuration",
        };
        Self { stage, advice }
    }

    fn protocol(stage: &'static str) -> Self {
        Self {
            stage,
            advice: "check the examination SQL API version and returned status contract",
        }
    }

    fn timeout(stage: &'static str) -> Self {
        Self {
            stage,
            advice: "check database reachability and lock waits; the connection will be replaced",
        }
    }

    fn log(&self) {
        eprintln!(
            "examination-worker status=error stage={}; {}; completion was not acknowledged",
            self.stage, self.advice
        );
    }
}

fn grade_snapshot(inputs: Option<&str>) -> Result<String, Deferral> {
    let inputs = inputs.ok_or(Deferral::InvalidSnapshot)?;
    let inputs: Vec<GradingInput> =
        serde_json::from_str(inputs).map_err(|_| Deferral::InvalidSnapshot)?;
    let result = grade(inputs).map_err(|_| Deferral::InvalidSnapshot)?;
    serde_json::to_string(&result).map_err(|_| Deferral::InvalidResult)
}

async fn defer(
    tx: &mut Transaction<'_, Postgres>,
    attempt: &str,
    reason: Deferral,
) -> Result<Outcome, Failure> {
    let status: String =
        sqlx::query_scalar("SELECT examination.defer_expired_attempt($1::uuid,$2)")
            .bind(attempt)
            .bind(reason.code())
            .fetch_one(&mut **tx)
            .await
            .map_err(|error| Failure::database("defer", error))?;
    match status.as_str() {
        "deferred" => Ok(Outcome::Deferred(reason)),
        "quarantined" => Ok(Outcome::Quarantined(reason)),
        _ => Err(Failure::protocol("defer")),
    }
}

async fn claim_and_grade(
    tx: &mut Transaction<'_, Postgres>,
    started: &mut Option<Instant>,
) -> Result<Outcome, Failure> {
    let claim: Option<(String, Option<String>)> = sqlx::query_as(
        "SELECT attempt_id::text,inputs::text FROM examination.claim_expired_attempt()",
    )
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| Failure::database("claim", error))?;
    let Some((attempt, inputs)) = claim else {
        return Ok(Outcome::Idle);
    };
    *started = Some(Instant::now());
    let result = match grade_snapshot(inputs.as_deref()) {
        Ok(result) => result,
        Err(reason) => return defer(tx, &attempt, reason).await,
    };
    let status: String =
        sqlx::query_scalar("SELECT examination.finish_expired_attempt($1::uuid,$2::jsonb)")
            .bind(&attempt)
            .bind(result)
            .fetch_one(&mut **tx)
            .await
            .map_err(|error| Failure::database("finish", error))?;
    match status.as_str() {
        "submitted" => Ok(Outcome::Submitted),
        "invalid" => defer(tx, &attempt, Deferral::InvalidResult).await,
        _ => Err(Failure::protocol("finish")),
    }
}

async fn process_one(
    connection: &mut PgConnection,
    started: &mut Option<Instant>,
) -> Result<Outcome, Failure> {
    let mut tx = connection
        .begin()
        .await
        .map_err(|error| Failure::database("begin", error))?;
    match claim_and_grade(&mut tx, started).await {
        Ok(outcome) => {
            tx.commit()
                .await
                .map_err(|error| Failure::database("commit", error))?;
            Ok(outcome)
        }
        Err(failure) => {
            // If transport is already broken, dropping the connection below
            // still ends the server transaction. No retry state is committed.
            let _ = tx.rollback().await;
            Err(failure)
        }
    }
}

fn execution_outcome(result: &Result<Outcome, Failure>, claimed: bool) -> Option<ExecutionOutcome> {
    if !claimed {
        return None;
    }
    match result {
        Ok(Outcome::Submitted) => Some(ExecutionOutcome::Succeeded),
        Ok(Outcome::Deferred(_)) => Some(ExecutionOutcome::Deferred),
        Ok(Outcome::Quarantined(_)) => Some(ExecutionOutcome::Failed),
        Ok(Outcome::Idle) => None,
        Err(_) => Some(ExecutionOutcome::Error),
    }
}

async fn connect(options: &PgConnectOptions) -> Result<PgConnection, Failure> {
    tokio::time::timeout(CONNECT_TIMEOUT, PgConnection::connect_with(options))
        .await
        .map_err(|_| Failure::timeout("connect"))?
        .map_err(|error| Failure::database("connect", error))
}

async fn run(telemetry: &WorkerTelemetry) -> ExitCode {
    let once = match env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => false,
        [argument] if argument == "--once" => true,
        _ => {
            eprintln!("usage: examination-worker [--once]");
            return ExitCode::from(2);
        }
    };
    let options = match env::var("DATABASE_URL")
        .ok()
        .and_then(|value| value.parse::<PgConnectOptions>().ok())
    {
        Some(options) => options,
        None => {
            eprintln!("examination-worker status=configuration_error; set DATABASE_URL for the restricted examination worker role");
            return ExitCode::from(2);
        }
    }
    .application_name("examination-worker")
    .options([
        ("statement_timeout", "5s"),
        ("lock_timeout", "2s"),
        ("idle_in_transaction_session_timeout", "10s"),
    ])
    .disable_statement_logging();

    let mut connection = None;
    let mut backoff = IDLE_INTERVAL;
    loop {
        if telemetry.is_shutting_down() {
            return ExitCode::SUCCESS;
        }
        if connection.is_none() {
            match connect(&options).await {
                Ok(opened) => connection = Some(opened),
                Err(failure) => {
                    failure.log();
                    if once {
                        return ExitCode::FAILURE;
                    }
                    if telemetry.sleep_or_shutdown(backoff).await {
                        return ExitCode::SUCCESS;
                    }
                    backoff = (backoff * 2).min(MAX_BACKOFF);
                    continue;
                }
            }
        }
        if telemetry.is_shutting_down() {
            return ExitCode::SUCCESS;
        }
        let mut started = None;
        let result = tokio::time::timeout(
            PROCESS_TIMEOUT,
            process_one(
                connection.as_mut().expect("connection established"),
                &mut started,
            ),
        )
        .await
        .unwrap_or_else(|_| Err(Failure::timeout("transaction")));
        if let Some(outcome) = execution_outcome(&result, started.is_some()) {
            telemetry.record(
                Workload::ExaminationDeadline,
                outcome,
                started.expect("claimed work has a start time"),
            );
        }
        match result {
            Ok(outcome) => {
                if once || outcome != Outcome::Idle {
                    outcome.log();
                }
                if once {
                    return ExitCode::SUCCESS;
                }
                backoff = IDLE_INTERVAL;
                let interval = if outcome == Outcome::Idle {
                    IDLE_INTERVAL
                } else {
                    BUSY_INTERVAL
                };
                if telemetry.sleep_or_shutdown(interval).await {
                    return ExitCode::SUCCESS;
                }
            }
            Err(failure) => {
                failure.log();
                // Also drops a cancelled query's transaction on a local timeout.
                connection = None;
                if once {
                    return ExitCode::FAILURE;
                }
                if telemetry.sleep_or_shutdown(backoff).await {
                    return ExitCode::SUCCESS;
                }
                backoff = (backoff * 2).min(MAX_BACKOFF);
            }
        }
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let telemetry = WorkerTelemetry::from_environment("examination-worker");
    let exit_code = run(&telemetry).await;
    telemetry.shutdown().await;
    exit_code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn execution_metrics_classify_only_claimed_terminal_outcomes() {
        assert!(execution_outcome(&Ok(Outcome::Idle), false).is_none());
        assert!(execution_outcome(&Err(Failure::timeout("claim")), false).is_none());
        assert!(matches!(
            execution_outcome(&Ok(Outcome::Submitted), true),
            Some(ExecutionOutcome::Succeeded)
        ));
        assert!(matches!(
            execution_outcome(&Ok(Outcome::Deferred(Deferral::InvalidSnapshot)), true),
            Some(ExecutionOutcome::Deferred)
        ));
        assert!(matches!(
            execution_outcome(&Ok(Outcome::Quarantined(Deferral::InvalidResult)), true),
            Some(ExecutionOutcome::Failed)
        ));
        assert!(matches!(
            execution_outcome(&Err(Failure::timeout("transaction")), true),
            Some(ExecutionOutcome::Error)
        ));
    }

    #[test]
    fn malformed_or_ungradable_claims_have_a_fixed_private_failure_reason() {
        for snapshot in [
            None,
            Some("not json"),
            Some("null"),
            Some("[]"),
            Some("[{}]"),
        ] {
            assert_eq!(grade_snapshot(snapshot), Err(Deferral::InvalidSnapshot));
        }
    }

    #[test]
    fn database_diagnostics_never_retain_private_error_text() {
        let failure = Failure::database(
            "claim",
            sqlx::Error::Protocol("private-answer-and-connection-secret".into()),
        );
        assert_eq!(failure.stage, "claim");
        assert!(!format!("{failure:?}").contains("private-answer-and-connection-secret"));
    }
}
