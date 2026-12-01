//! Process-local OpenTelemetry collection with a bounded PostgreSQL exporter.

mod export;
mod shutdown;
mod terminal;

pub use terminal::{TerminalMetrics, TerminalOutcome, TerminalPhase, TerminalTelemetry};

use opentelemetry::{
    KeyValue,
    metrics::{Histogram, MeterProvider},
};
use opentelemetry_sdk::{
    Resource,
    metrics::{PeriodicReader, SdkMeterProvider},
};
use sqlx::{
    ConnectOptions,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use std::{
    env,
    time::{Duration, Instant},
};
use tokio::task::JoinHandle;
use tracing_subscriber::{filter::Targets, prelude::*};

const HTTP_BOUNDS_US: [f64; 12] = [
    5_000.,
    10_000.,
    25_000.,
    50_000.,
    100_000.,
    200_000.,
    300_000.,
    500_000.,
    1_000_000.,
    2_500_000.,
    5_000_000.,
    10_000_000.,
];
const WORKER_BOUNDS_US: [f64; 16] = [
    5_000.,
    10_000.,
    25_000.,
    50_000.,
    100_000.,
    200_000.,
    300_000.,
    500_000.,
    1_000_000.,
    2_500_000.,
    5_000_000.,
    10_000_000.,
    20_000_000.,
    30_000_000.,
    60_000_000.,
    120_000_000.,
];
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(4);

#[derive(Clone, Copy)]
enum Metric {
    Http,
    Worker,
    Terminal,
}

impl Metric {
    fn name(self) -> &'static str {
        match self {
            Self::Http => "matrix.http.server.request.duration",
            Self::Worker => "matrix.worker.execution.duration",
            Self::Terminal => "matrix.terminal.phase.duration",
        }
    }

    fn bounds(self) -> &'static [f64] {
        match self {
            Self::Http => &HTTP_BOUNDS_US,
            Self::Worker => &WORKER_BOUNDS_US,
            Self::Terminal => &terminal::BOUNDS_US,
        }
    }

    fn record_sql(self) -> &'static str {
        match self {
            Self::Http => "SELECT telemetry.record_http_window($1::uuid,$2,$3,$4::jsonb)",
            Self::Worker => {
                "SELECT telemetry.record_worker_execution_window($1::uuid,$2,$3,$4::jsonb)"
            }
            Self::Terminal => "SELECT telemetry.record_terminal_window($1::uuid,$2,$3,$4::jsonb)",
        }
    }

    fn event(self, name: &str) -> String {
        let prefix = match self {
            Self::Http => "http_metrics",
            Self::Worker => "worker_metrics",
            Self::Terminal => "terminal_metrics",
        };
        format!("{prefix}_{name}")
    }
}

struct HistogramTelemetry {
    metric: Metric,
    provider: SdkMeterProvider,
    duration: Histogram<u64>,
    writer: JoinHandle<()>,
}

impl HistogramTelemetry {
    fn from_environment(
        metric: Metric,
        service: &'static str,
    ) -> Result<Option<Self>, &'static str> {
        let (url_key, interval_key, scope, description) = match metric {
            Metric::Http => (
                "HTTP_METRICS_DATABASE_URL",
                "HTTP_METRICS_INTERVAL_SECONDS",
                "matrix.http",
                "Time to produce an HTTP response by application operation",
            ),
            Metric::Worker => (
                "WORKER_METRICS_DATABASE_URL",
                "WORKER_METRICS_INTERVAL_SECONDS",
                "matrix.worker",
                "Elapsed time for an acknowledged worker execution or observed failure",
            ),
            Metric::Terminal => (
                "TERMINAL_METRICS_DATABASE_URL",
                "TERMINAL_METRICS_INTERVAL_SECONDS",
                "matrix.terminal",
                "Elapsed time for a terminal transport phase and observed outcome",
            ),
        };
        let url = match env::var(url_key) {
            Ok(url) => url,
            Err(env::VarError::NotPresent) => return Ok(None),
            Err(_) => return Err(url_key),
        };
        let seconds = match env::var(interval_key) {
            Ok(value) => value.parse::<u64>().map_err(|_| interval_key)?,
            Err(env::VarError::NotPresent) => 30,
            Err(_) => return Err(interval_key),
        };
        if !(1..=600).contains(&seconds) {
            return Err(interval_key);
        }
        let options = url
            .parse::<PgConnectOptions>()
            .map_err(|_| url_key)?
            .options([
                ("statement_timeout", "3500"),
                ("idle_in_transaction_session_timeout", "3500"),
            ])
            .disable_statement_logging();
        let _ = tracing_subscriber::registry()
            .with(
                tracing_subscriber::fmt::layer()
                    .json()
                    .with_writer(std::io::stderr),
            )
            .with(Targets::new().with_target(module_path!(), tracing::Level::WARN))
            .try_init();

        let pool = PgPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(Duration::from_secs(2))
            .connect_lazy_with(options);
        let (exporter, writer) = export::pipeline(metric, pool);
        let reader = PeriodicReader::builder(exporter)
            .with_interval(Duration::from_secs(seconds))
            .build();
        let provider = SdkMeterProvider::builder()
            .with_resource(Resource::builder_empty().with_service_name(service).build())
            .with_reader(reader)
            .build();
        let duration = provider
            .meter(scope)
            .u64_histogram(metric.name())
            .with_unit("us")
            .with_description(description)
            .with_boundaries(metric.bounds().to_vec())
            .build();
        Ok(Some(Self {
            metric,
            provider,
            duration,
            writer,
        }))
    }

    async fn shutdown(self) {
        let Self {
            metric,
            provider,
            duration,
            mut writer,
        } = self;
        drop(duration);
        if !matches!(
            tokio::task::spawn_blocking(move || provider.shutdown()).await,
            Ok(Ok(()))
        ) {
            tracing::warn!(event = %metric.event("collection_shutdown_failed"));
        }
        match tokio::time::timeout(SHUTDOWN_TIMEOUT, &mut writer).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) => tracing::warn!(event = %metric.event("writer_shutdown_failed")),
            Err(_) => {
                writer.abort();
                tracing::warn!(event = %metric.event("writer_shutdown_timed_out"));
            }
        }
    }
}

pub struct HttpTelemetry(HistogramTelemetry);

impl HttpTelemetry {
    pub fn from_environment() -> Result<Option<Self>, &'static str> {
        HistogramTelemetry::from_environment(Metric::Http, "learning-server")
            .map(|result| result.map(Self))
    }

    pub fn instrument(&self) -> Histogram<u64> {
        self.0.duration.clone()
    }

    pub async fn shutdown(self) {
        self.0.shutdown().await;
    }
}

#[derive(Clone, Copy)]
pub enum Workload {
    SourceVerification,
    GroundedGeneration,
    ExaminationDeadline,
    LaboratoryWork,
    LaboratoryCleanup,
    EmbeddingProjection,
    ScenarioQualification,
    LaboratoryGeneration,
}

impl Workload {
    fn label(self) -> &'static str {
        match self {
            Self::SourceVerification => "source_verification",
            Self::GroundedGeneration => "grounded_generation",
            Self::ExaminationDeadline => "examination_deadline",
            Self::LaboratoryWork => "laboratory_work",
            Self::LaboratoryCleanup => "laboratory_cleanup",
            Self::EmbeddingProjection => "embedding_projection",
            Self::ScenarioQualification => "scenario_qualification",
            Self::LaboratoryGeneration => "laboratory_generation",
        }
    }
}

#[derive(Clone, Copy)]
pub enum ExecutionOutcome {
    Succeeded,
    Deferred,
    Failed,
    Lost,
    Error,
}

impl ExecutionOutcome {
    fn label(self) -> &'static str {
        match self {
            Self::Succeeded => "succeeded",
            Self::Deferred => "deferred",
            Self::Failed => "failed",
            Self::Lost => "lost",
            Self::Error => "error",
        }
    }
}

pub struct WorkerTelemetry {
    histogram: Option<HistogramTelemetry>,
    shutdown: Option<shutdown::Shutdown>,
}

impl WorkerTelemetry {
    pub fn from_environment(service_name: &'static str) -> Self {
        let histogram = match HistogramTelemetry::from_environment(Metric::Worker, service_name) {
            Ok(histogram) => histogram,
            Err(setting) => {
                eprintln!("worker_metrics_configuration_error setting={setting}");
                None
            }
        };
        let telemetry = Self {
            histogram,
            shutdown: None,
        };
        if telemetry.histogram.is_some() {
            telemetry.with_shutdown_signal()
        } else {
            telemetry
        }
    }

    pub fn with_shutdown_signal(mut self) -> Self {
        if self.shutdown.is_none() {
            self.shutdown = match shutdown::Shutdown::install() {
                Ok(shutdown) => Some(shutdown),
                Err(_) => {
                    tracing::warn!(event = "worker_metrics_signal_listener_unavailable");
                    None
                }
            };
        }
        self
    }

    pub fn record(&self, workload: Workload, outcome: ExecutionOutcome, started: Instant) {
        if let Some(histogram) = &self.histogram {
            let elapsed = u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX);
            histogram.duration.record(
                elapsed,
                &[
                    KeyValue::new("matrix.workload", workload.label()),
                    KeyValue::new("matrix.outcome", outcome.label()),
                ],
            );
        }
    }

    pub fn is_shutting_down(&self) -> bool {
        self.shutdown
            .as_ref()
            .is_some_and(shutdown::Shutdown::requested)
    }

    pub async fn sleep_or_shutdown(&self, duration: Duration) -> bool {
        match &self.shutdown {
            Some(signal) => signal.sleep_or_shutdown(duration).await,
            None => {
                tokio::time::sleep(duration).await;
                false
            }
        }
    }

    pub async fn shutdown(self) {
        if let Some(histogram) = self.histogram {
            histogram.shutdown().await;
        }
    }
}

#[cfg(test)]
mod worker_tests {
    use super::WorkerTelemetry;

    #[tokio::test]
    async fn workers_can_handle_shutdown_without_a_metrics_exporter() {
        let worker = WorkerTelemetry {
            histogram: None,
            shutdown: None,
        }
        .with_shutdown_signal();
        assert!(worker.shutdown.is_some());
    }
}
