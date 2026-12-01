use crate::{HistogramTelemetry, Metric};
use opentelemetry::{KeyValue, metrics::Histogram};
use std::time::Duration;

pub(super) const BOUNDS_US: [f64; 21] = [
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
    300_000_000.,
    600_000_000.,
    1_200_000_000.,
    3_600_000_000.,
    7_200_000_000.,
];

#[derive(Clone, Copy)]
pub enum TerminalPhase {
    GatewayUpgrade,
    GatewayAttach,
    GatewayTransport,
    GatewayInput,
    GatewayOutput,
    BrokerAttach,
    BrokerTransport,
}

impl TerminalPhase {
    fn label(self) -> &'static str {
        match self {
            Self::GatewayUpgrade => "gateway_upgrade",
            Self::GatewayAttach => "gateway_attach",
            Self::GatewayTransport => "gateway_transport",
            Self::GatewayInput => "gateway_input",
            Self::GatewayOutput => "gateway_output",
            Self::BrokerAttach => "broker_attach",
            Self::BrokerTransport => "broker_transport",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerminalOutcome {
    Accepted,
    Attached,
    Resumed,
    ResumedWithReset,
    Restarted,
    Denied,
    Invalid,
    Capacity,
    Unavailable,
    Expired,
    ServiceError,
    Disconnected,
    ShellExited,
    Shutdown,
    Forwarded,
    Detached,
}

impl TerminalOutcome {
    fn label(self) -> &'static str {
        match self {
            Self::Accepted => "accepted",
            Self::Attached => "attached",
            Self::Resumed => "resumed",
            Self::ResumedWithReset => "resumed_with_reset",
            Self::Restarted => "restarted",
            Self::Denied => "denied",
            Self::Invalid => "invalid",
            Self::Capacity => "capacity",
            Self::Unavailable => "unavailable",
            Self::Expired => "expired",
            Self::ServiceError => "service_error",
            Self::Disconnected => "disconnected",
            Self::ShellExited => "shell_exited",
            Self::Shutdown => "shutdown",
            Self::Forwarded => "forwarded",
            Self::Detached => "detached",
        }
    }
}

pub struct TerminalTelemetry(Option<HistogramTelemetry>);

impl TerminalTelemetry {
    pub fn from_environment(service_name: &'static str) -> Self {
        match HistogramTelemetry::from_environment(Metric::Terminal, service_name) {
            Ok(histogram) => Self(histogram),
            Err(setting) => {
                eprintln!("terminal_metrics_configuration_error setting={setting}");
                Self(None)
            }
        }
    }

    pub fn instrument(&self) -> TerminalMetrics {
        TerminalMetrics(self.0.as_ref().map(|metrics| metrics.duration.clone()))
    }

    pub fn enabled(&self) -> bool {
        self.0.is_some()
    }

    pub async fn shutdown(self) {
        if let Some(histogram) = self.0 {
            histogram.shutdown().await;
        }
    }
}

#[derive(Clone, Default)]
pub struct TerminalMetrics(Option<Histogram<u64>>);

impl TerminalMetrics {
    pub fn record(&self, phase: TerminalPhase, outcome: TerminalOutcome, elapsed: Duration) {
        if let Some(histogram) = &self.0 {
            let microseconds = u64::try_from(elapsed.as_micros()).unwrap_or(u64::MAX);
            histogram.record(
                microseconds,
                &[
                    KeyValue::new("matrix.terminal.phase", phase.label()),
                    KeyValue::new("matrix.outcome", outcome.label()),
                ],
            );
        }
    }
}
