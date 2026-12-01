use super::Metric;
use opentelemetry::{KeyValue, Value};
use opentelemetry_sdk::{
    error::{OTelSdkError, OTelSdkResult},
    metrics::{
        Temporality,
        data::{AggregatedMetrics, Histogram, MetricData, ResourceMetrics},
        exporter::PushMetricExporter,
    },
};
use serde::Serialize;
use sqlx::PgPool;
use std::{
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    sync::mpsc,
    task::JoinHandle,
    time::{sleep, timeout},
};
use uuid::Builder;

const WINDOW_BUFFER: usize = 8;
const DATABASE_ATTEMPT_TIMEOUT: Duration = Duration::from_secs(3);
const RETRY_DELAYS: [Duration; 5] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
    Duration::from_secs(8),
    Duration::from_secs(15),
];

pub(super) struct Exporter {
    metric: Metric,
    sender: Mutex<Option<mpsc::Sender<Window>>>,
}

#[derive(Debug)]
struct Window {
    id: String,
    start_ms: i64,
    end_ms: i64,
    payload: String,
}

#[derive(Debug, Serialize)]
struct Point {
    #[serde(flatten)]
    labels: Labels,
    elapsed_us_sum: u64,
    buckets: Vec<u64>,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
enum Labels {
    Http {
        operation: String,
        method: String,
        status_class: String,
        request_count: u64,
    },
    Worker {
        workload: String,
        outcome: String,
        run_count: u64,
    },
    Terminal {
        phase: String,
        outcome: String,
        sample_count: u64,
    },
}

pub(super) fn pipeline(metric: Metric, pool: PgPool) -> (Exporter, JoinHandle<()>) {
    let (sender, receiver) = mpsc::channel(WINDOW_BUFFER);
    let writer = tokio::spawn(storage_writer(metric, pool, receiver));
    (
        Exporter {
            metric,
            sender: Mutex::new(Some(sender)),
        },
        writer,
    )
}

impl PushMetricExporter for Exporter {
    fn export(
        &self,
        metrics: &ResourceMetrics,
    ) -> impl std::future::Future<Output = OTelSdkResult> + Send {
        std::future::ready(self.enqueue(metrics))
    }

    fn force_flush(&self) -> OTelSdkResult {
        Ok(())
    }

    fn shutdown_with_timeout(&self, _timeout: Duration) -> OTelSdkResult {
        let mut sender = self
            .sender
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if sender.take().is_some() {
            Ok(())
        } else {
            Err(OTelSdkError::AlreadyShutdown)
        }
    }

    fn temporality(&self) -> Temporality {
        Temporality::Delta
    }
}

impl Exporter {
    fn enqueue(&self, metrics: &ResourceMetrics) -> OTelSdkResult {
        let kind = self.metric;
        let sender = self
            .sender
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
            .ok_or(OTelSdkError::AlreadyShutdown)?;

        for scope in metrics.scope_metrics() {
            for metric in scope
                .metrics()
                .filter(|metric| metric.name() == kind.name())
            {
                let AggregatedMetrics::U64(MetricData::Histogram(histogram)) = metric.data() else {
                    tracing::warn!(event = %kind.event("export_shape_rejected"));
                    continue;
                };
                let Some(window) = build_window(kind, histogram) else {
                    tracing::warn!(event = %kind.event("export_shape_rejected"));
                    continue;
                };
                match sender.try_send(window) {
                    Ok(()) => {}
                    Err(mpsc::error::TrySendError::Full(_)) => {
                        tracing::warn!(event = %kind.event("window_buffer_full"));
                    }
                    Err(mpsc::error::TrySendError::Closed(_)) => {
                        return Err(OTelSdkError::AlreadyShutdown);
                    }
                }
            }
        }
        Ok(())
    }
}

impl Drop for Exporter {
    fn drop(&mut self) {
        self.sender
            .get_mut()
            .unwrap_or_else(|error| error.into_inner())
            .take();
    }
}

fn build_window(kind: Metric, histogram: &Histogram<u64>) -> Option<Window> {
    if histogram.temporality() != Temporality::Delta {
        return None;
    }
    let start_ms = epoch_milliseconds(histogram.start_time())?;
    let end_ms = epoch_milliseconds(histogram.time())?;
    if end_ms < start_ms {
        return None;
    }

    let mut payload = Vec::new();
    for point in histogram.data_points() {
        let bounds: Vec<_> = point.bounds().collect();
        let buckets: Vec<_> = point.bucket_counts().collect();
        let bucket_total = buckets
            .iter()
            .try_fold(0_u64, |total, count| total.checked_add(*count));
        if point.count() == 0
            || bounds.as_slice() != kind.bounds()
            || buckets.len() != kind.bounds().len() + 1
            || bucket_total != Some(point.count())
        {
            continue;
        }
        let Some(labels) = labels(kind, point.count(), point.attributes()) else {
            continue;
        };
        payload.push(Point {
            labels,
            elapsed_us_sum: point.sum(),
            buckets,
        });
    }
    if payload.is_empty() {
        return None;
    }

    let mut random = [0_u8; 16];
    if getrandom::fill(&mut random).is_err() {
        tracing::warn!(event = %kind.event("window_id_unavailable"));
        return None;
    }
    Some(Window {
        id: Builder::from_random_bytes(random).into_uuid().to_string(),
        start_ms,
        end_ms,
        payload: serde_json::to_string(&payload).ok()?,
    })
}

fn labels<'a>(
    kind: Metric,
    count: u64,
    attributes: impl Iterator<Item = &'a KeyValue>,
) -> Option<Labels> {
    match kind {
        Metric::Http => {
            let [operation, method, status_class] = string_dimensions(
                [
                    "matrix.operation",
                    "http.request.method",
                    "matrix.http.status_class",
                ],
                attributes,
            )?;
            Some(Labels::Http {
                operation,
                method,
                status_class,
                request_count: count,
            })
        }
        Metric::Worker => {
            let [workload, outcome] =
                string_dimensions(["matrix.workload", "matrix.outcome"], attributes)?;
            Some(Labels::Worker {
                workload,
                outcome,
                run_count: count,
            })
        }
        Metric::Terminal => {
            let [phase, outcome] =
                string_dimensions(["matrix.terminal.phase", "matrix.outcome"], attributes)?;
            Some(Labels::Terminal {
                phase,
                outcome,
                sample_count: count,
            })
        }
    }
}

fn string_dimensions<'a, const N: usize>(
    keys: [&str; N],
    attributes: impl Iterator<Item = &'a KeyValue>,
) -> Option<[String; N]> {
    let mut values = keys.map(|_| None);
    for attribute in attributes {
        let Some(index) = keys.iter().position(|key| *key == attribute.key.as_str()) else {
            continue;
        };
        let Value::String(value) = &attribute.value else {
            return None;
        };
        if values[index].replace(value.as_str().to_owned()).is_some() {
            return None;
        }
    }
    if values.iter().any(Option::is_none) {
        return None;
    }
    Some(values.map(Option::unwrap_or_default))
}

fn epoch_milliseconds(time: SystemTime) -> Option<i64> {
    i64::try_from(time.duration_since(UNIX_EPOCH).ok()?.as_millis()).ok()
}

async fn storage_writer(kind: Metric, pool: PgPool, mut receiver: mpsc::Receiver<Window>) {
    while let Some(window) = receiver.recv().await {
        store_with_retry(kind, &pool, &window).await;
    }
}

async fn store_with_retry(kind: Metric, pool: &PgPool, window: &Window) {
    let retry_delays = RETRY_DELAYS.into_iter().map(Some).chain([None]);
    for (attempt, retry_delay) in retry_delays.enumerate() {
        let query = sqlx::query_scalar::<_, String>(kind.record_sql())
            .bind(&window.id)
            .bind(window.start_ms)
            .bind(window.end_ms)
            .bind(&window.payload)
            .fetch_one(pool);

        let failure = match timeout(DATABASE_ATTEMPT_TIMEOUT, query).await {
            Ok(Ok(status)) if matches!(status.as_str(), "created" | "replayed") => return,
            Ok(Ok(status)) if matches!(status.as_str(), "conflict" | "invalid") => {
                tracing::warn!(
                    event = %kind.event("window_rejected"),
                    status = status.as_str()
                );
                return;
            }
            Ok(Ok(_)) => {
                tracing::warn!(event = %kind.event("storage_response_invalid"));
                return;
            }
            Ok(Err(error)) => storage_failure(&error),
            Err(_) => "attempt_timeout",
        };
        let Some(delay) = retry_delay else {
            tracing::warn!(
                event = %kind.event("storage_abandoned"),
                attempts = attempt + 1,
                failure
            );
            return;
        };
        tracing::warn!(
            event = %kind.event("storage_retry"),
            attempt = attempt + 1,
            retry_after_seconds = delay.as_secs(),
            failure
        );
        sleep(delay).await;
    }
}

fn storage_failure(error: &sqlx::Error) -> &'static str {
    match error {
        sqlx::Error::PoolTimedOut => "pool_timeout",
        sqlx::Error::PoolClosed => "pool_closed",
        sqlx::Error::Io(_) | sqlx::Error::Tls(_) => "connection_error",
        sqlx::Error::Database(error) => match error.code().as_deref() {
            Some("42501") => "permission_denied",
            Some("42883" | "42P01" | "3F000") => "schema_unavailable",
            Some("57014") => "statement_timeout",
            _ => "database_error",
        },
        _ => "storage_error",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_payload_contains_only_the_fixed_dimensions_and_histogram_values() {
        let attributes = [
            KeyValue::new("matrix.workload", "source_verification"),
            KeyValue::new("matrix.outcome", "deferred"),
            KeyValue::new("discarded", "private fixture"),
        ];
        let labels = labels(Metric::Worker, 2, attributes.iter()).unwrap();
        let mut buckets = vec![0; Metric::Worker.bounds().len() + 1];
        buckets[0] = 2;
        let payload = serde_json::to_value(Point {
            labels,
            elapsed_us_sum: 42,
            buckets,
        })
        .unwrap();
        assert_eq!(payload["workload"], "source_verification");
        assert_eq!(payload["outcome"], "deferred");
        assert_eq!(payload["run_count"], 2);
        assert_eq!(payload["elapsed_us_sum"], 42);
        assert_eq!(payload["buckets"].as_array().unwrap().len(), 17);
        assert_eq!(payload.as_object().unwrap().len(), 5);
    }

    #[test]
    fn dimensions_reject_missing_duplicate_or_nonstring_attributes() {
        let keys = ["required"];
        assert_eq!(string_dimensions(keys, [].iter()), None);
        assert_eq!(
            string_dimensions(keys, [KeyValue::new("required", 2_i64)].iter()),
            None
        );
        assert_eq!(
            string_dimensions(
                keys,
                [
                    KeyValue::new("required", "a"),
                    KeyValue::new("required", "b")
                ]
                .iter()
            ),
            None
        );
    }

    #[test]
    fn terminal_window_uses_the_terminal_storage_contract() {
        let attrs = [
            KeyValue::new("matrix.terminal.phase", "broker_attach"),
            KeyValue::new("matrix.outcome", "resumed"),
            KeyValue::new("discarded", "fixture terminal contents"),
        ];
        let labels = labels(Metric::Terminal, 1, attrs.iter()).unwrap();
        let mut buckets = vec![0; Metric::Terminal.bounds().len() + 1];
        buckets[0] = 1;
        let point = serde_json::to_value(Point {
            labels,
            elapsed_us_sum: 2_000,
            buckets,
        })
        .unwrap();
        assert_eq!(point["phase"], "broker_attach");
        assert_eq!(point["outcome"], "resumed");
        assert_eq!(point["sample_count"], 1);
        assert_eq!(point["buckets"].as_array().unwrap().len(), 22);
        assert_eq!(point.as_object().unwrap().len(), 5);
    }
}
