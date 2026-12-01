# Operational telemetry

## HTTP metrics

Use the HTTP summary to see which operations are slow, which return server errors, and whether examination or assessment traffic is meeting its latency targets. The summary distinguishes client errors from server errors. A 4xx can reflect expected access control. The report groups up to seven days of complete export windows by operation.

`learning-server` measures the time from Axum middleware entry through response creation using a monotonic clock. This includes admission and handler database waits. The counts cover requests that reach response creation. Streaming response transfer, browser startup and terminal transport have separate measurement boundaries. The OpenTelemetry Rust SDK exports a delta histogram with a fixed twelve-boundary schema in microseconds. The final bucket counts requests above 10 seconds. [HTTP duration conventions](https://opentelemetry.io/docs/specs/semconv/http/http-metrics/)

Labels come from the router's matched templates and fixed HTTP method and status groups. PostgreSQL stores the operation, method, status class, count, total time and bucket counts per window. The export contains no request IDs, concrete paths, URLs, identities, bodies, headers or database messages. The exporter uses a separate pool and the application continues serving during an export outage. At most eight windows wait behind the active writer. The writer makes up to six attempts per window, with a three-second timeout per attempt and 1, 2, 4, 8 and 15 seconds between attempts. Retries preserve the window ID and PostgreSQL accepts identical replays once. The writer gets four seconds to drain after the SDK collects its final window on graceful shutdown.

A prolonged outage, a full buffer, or a process killed before export can leave gaps. The application records `http_metrics_storage_retry`, `http_metrics_storage_abandoned` or `http_metrics_window_buffer_full` as bounded operational events. After connectivity returns, compare the export windows to the expected collection intervals while requests were arriving.

### Configure HTTP collection

Apply migration 0066. Provision separate logins for ingestion, reporting and maintenance. Grant only their intended capabilities.

```sql
GRANT USAGE ON SCHEMA telemetry TO learning_metrics_writer, learning_metrics_reader, learning_maintenance;
GRANT EXECUTE ON FUNCTION telemetry.record_http_window(uuid,bigint,bigint,jsonb) TO learning_metrics_writer;
GRANT SELECT ON telemetry.http_window TO learning_metrics_reader;
GRANT EXECUTE ON FUNCTION telemetry.purge_http_windows(integer) TO learning_maintenance;
```

Set `HTTP_METRICS_DATABASE_URL` to the writer login on the authoritative PostgreSQL database. It is separate from `DATABASE_URL`. The writer pool has one connection per web process. Set `HTTP_METRICS_INTERVAL_SECONDS` within 1–600 seconds to override the 30-second collection interval. Omitting the writer URL disables the instrument. Keep the SDK defaults for other services unless they implement this contract.

As the maintenance login with the existing `cron` access, schedule the bounded removal of windows older than seven days. Adjust the cadence to ingest volume and verify that old windows age out. [pg_cron](https://github.com/citusdata/pg_cron#managing-and-creating-jobs)

```sql
SELECT cron.schedule('http-telemetry-retention', '*/10 * * * *',
    'SELECT telemetry.purge_http_windows(1000)');
```

### Read and verify HTTP metrics

Open a `psql` connection as the reporting login. Provide `lookback_minutes` for a 1–10,080 minute lookback. The query defaults to 30 minutes and uses the end timestamp of each window. The returned p95 is the upper bound of its histogram bucket. A null p95 bound indicates the percentile is above the last finite boundary. The 200 and 300 ms columns report exact counts at or below those boundaries.

```sh
psql -X -v ON_ERROR_STOP=1 -v lookback_minutes=30 -f infrastructure/telemetry/http-summary.sql
infrastructure/telemetry/verify-http.sh
VERIFY_HTTP_TELEMETRY_SHUTDOWN=1 infrastructure/telemetry/verify-http.sh
```

The local HTTP drill uses a disposable PostgreSQL database and separate restricted connections.

## Worker queues

The queue report answers three questions. How much work can run now? How long has the oldest eligible job been waiting? Which jobs have exhausted retries or are waiting for a known deadline? Read the current counts alongside the recent sampled peaks. A sample count of zero and null peaks indicate missing history. A zero peak means the sampler observed an empty ready queue.

The PostgreSQL report derives its counts from one committed snapshot of the existing queues. Each pending record contributes to at most one state in one workload. The reported age measures seconds since the current attempt became eligible, after any scheduled backoff. Live counts can include rows held by another worker, since examination and laboratory claims use transaction or advisory locks. The generation worker also checks session, examination, model and evidence eligibility at claim time.

| Workload | Reported work |
|---|---|
| `source_verification` | Due checks, scheduled checks and live leases. Five attempts with no live lease are blocked. |
| `grounded_generation` | Queued requests, live leases and due retries. Requests past their useful lifetime or retry budget are blocked until the worker reconciles them. |
| `examination_deadline` | Active examinations past their deadlines. Retry backoff is waiting and quarantine is blocked. |
| `laboratory_work` | Provisioning, evidence capture and grading. The terminal drain deadline can delay capture. Expired attempts with sealed evidence can still require grading. |
| `laboratory_cleanup` | Attempts awaiting runtime cleanup after completion, failure or expiry, including cleanup retries. Healthy learner sessions disappear from the active work counts until expiry or submission. |
| `embedding_retry` | Retries for current public lesson inputs with missing embeddings, across registered models. The report excludes first-time indexing and has no per-item worker lease. |
| `scenario_qualification` | Studio drafts waiting for the trusted container test, including delayed retries. A running job whose lease expired counts as ready because the next claim recovers it. |
| `laboratory_generation` | Model-proposed laboratory drafts. Expired requests and requests out of retries are blocked until the next claim records their failure. |

The scheduled collector records eight rows per sampled minute, including empty workloads. Concurrent collectors keep the first committed observation for that minute. The database stores only workload labels, counts, timestamps and the oldest eligible age. The report exposes no learner, model, source, job, or lease identifiers. A missed collection interval leaves a gap.

### Schedule collection and set permissions

Apply migration 0067. Give the reporting login live and historical read access. Give the sampling login permission to capture an observation. Grant retention separately. Keep these operational permissions separate from web and worker roles. [PostgreSQL function privileges](https://www.postgresql.org/docs/17/sql-createfunction.html#SQL-CREATEFUNCTION-SECURITY)

```sql
GRANT USAGE ON SCHEMA telemetry TO learning_metrics_reader, learning_queue_sampler, learning_maintenance;
GRANT USAGE ON SCHEMA cron TO learning_queue_sampler, learning_maintenance;
GRANT EXECUTE ON FUNCTION telemetry.worker_queue_backlog() TO learning_metrics_reader;
GRANT SELECT ON telemetry.worker_queue_sample TO learning_metrics_reader;
GRANT EXECUTE ON FUNCTION telemetry.capture_worker_queue_sample() TO learning_queue_sampler;
GRANT EXECUTE ON FUNCTION telemetry.purge_worker_queue_samples(integer) TO learning_maintenance;
```

Schedule the capture under the sampler login with `cron` schema access. Schedule cleanup under the maintenance login. The purge removes up to 1,000 samples older than seven days per invocation. [pg_cron job management](https://github.com/citusdata/pg_cron#managing-and-creating-jobs)

```sql
SET ROLE learning_queue_sampler;
SELECT cron.schedule('worker-queue-sample', '* * * * *',
    'SELECT telemetry.capture_worker_queue_sample()');
RESET ROLE;
SET ROLE learning_maintenance;
SELECT cron.schedule('worker-queue-retention', '*/10 * * * *',
    'SELECT telemetry.purge_worker_queue_samples(1000)');
RESET ROLE;
```

Open a `psql` connection as the reporting login. The lookback defaults to 60 minutes and accepts a range of 1–10,080 minutes. Compare last sample time and sample count with the schedule before interpreting the peaks. The report shows sampled backlog, so a job that arrives and completes between samples may appear only in the domain records.

```sh
psql -X -v ON_ERROR_STOP=1 -v lookback_minutes=60 -f infrastructure/telemetry/worker-queue-summary.sql
infrastructure/telemetry/verify-worker-queues.sh
```

## Worker executions

The OpenTelemetry histogram `matrix.worker.execution.duration` measures elapsed time using a monotonic clock. Measurements begin once a worker has a claimed or selected item and end when the worker observes the persistence acknowledgement or a failure. Idle polls, contention before a claim and initial connection errors are outside these measurements. Use the queue report for backlog and the worker's service health for failures before a claim. Each completed observation is counted once in its export window. One item can contribute multiple executions when it is retried or advances through laboratory stages. [OpenTelemetry histogram data model](https://opentelemetry.io/docs/specs/otel/metrics/data-model/#histogram)

| Workload | Measurement scope |
|---|---|
| `examination_deadline` | An overdue examination from claim through commit of its result, deferral or quarantine. |
| `source_verification` | A source check from claim through the verification or backoff commit. |
| `grounded_generation` | A claimed request through source tool, provider and commit acknowledgement. A committed abstention is a successful execution. |
| `laboratory_work` | A provisioning, evidence capture or grading action. An acknowledged grade is a successful execution regardless of score. |
| `laboratory_cleanup` | A cleanup attempt or its retry. Cleanup can run after grading or an earlier failed laboratory action. |
| `embedding_projection` | An individual lesson projection attempt, including both first-time projection and retries. |
| `scenario_qualification` | One claimed qualification run. A failure that schedules another attempt is `deferred`; the third failure is `failed`. |
| `laboratory_generation` | One claimed draft request. Provider unavailability that requeues it is `deferred`; rejected model output is `failed`. |

The outcome has five values. `succeeded` means the intended write was acknowledged. `deferred` means a retry was recorded. `failed` means a terminal failure or quarantine was recorded. `lost` means the worker observed stale or superseded authority. `error` means the worker encountered a technical failure after execution began. A lost database response can leave the authoritative result uncertain from the worker's perspective. Inspect the corresponding queue or result when diagnosing it.

Each delta window contains only workload and outcome labels, aggregate counts and timings. PostgreSQL is authoritative for accepted windows. A separate connection pool and bounded buffer use the same retry budget as the HTTP exporter. An extended outage or forced stop can leave gaps. Normal and one-shot workers flush on exit. When collection is enabled, SIGTERM or SIGINT asks a running worker to stop after the current operation and flush the remaining window. A repeated signal forces exit. Set the deployment's termination grace period to accommodate the worker's dependency timeouts and the final export attempt.

### Configure execution metrics

Apply migration 0068. Provision a worker metrics writer with the ingest function, a reporting login with read access, and the maintenance login with bounded purge. Worker and HTTP permissions can be granted to their respective logins independently.

```sql
GRANT USAGE ON SCHEMA telemetry TO learning_worker_metrics_writer, learning_metrics_reader, learning_maintenance;
GRANT EXECUTE ON FUNCTION telemetry.record_worker_execution_window(uuid,bigint,bigint,jsonb)
    TO learning_worker_metrics_writer;
GRANT SELECT ON telemetry.worker_execution_window TO learning_metrics_reader;
GRANT EXECUTE ON FUNCTION telemetry.purge_worker_execution_windows(integer) TO learning_maintenance;
```

Set `WORKER_METRICS_DATABASE_URL` to the separate writer login on the authoritative PostgreSQL database. Set `WORKER_METRICS_INTERVAL_SECONDS` to override the 30-second default with an integer from 1 through 600. Omitting the writer URL leaves collection off. A malformed setting emits a bounded configuration event. Each instrumented process may allocate one writer connection. As the maintenance login with `cron` access, schedule the bounded removal of windows older than seven days.

```sql
SELECT cron.schedule('worker-execution-retention', '*/10 * * * *',
    'SELECT telemetry.purge_worker_execution_windows(1000)');
```

### Read and verify execution metrics

The reporting query shows execution counts by outcome and a p95 histogram bound per workload across all outcomes. A null p95 with recorded runs means the p95 fell above the 120-second boundary. Counts include complete export windows selected by end timestamp. Use a connection with reporting permissions.

```sh
psql -X -v ON_ERROR_STOP=1 -v lookback_minutes=60 -f infrastructure/telemetry/worker-execution-summary.sql
infrastructure/telemetry/verify-worker-execution.sh
```

## Laboratory terminal

The gateway and broker record `matrix.terminal.phase.duration` in microseconds. PostgreSQL stores the phase, a bounded outcome, the sample count, total time and histogram counts for each delta window. The exporter has the same private bounded queue and retry budget as the HTTP exporter. Gateway and broker operations continue using their existing transport and authorization paths during a metrics outage.

| Phase | Measurement scope |
|---|---|
| `gateway_upgrade` | Time spent in the upgrade handler, including origin rejection and gateway capacity rejection. |
| `gateway_attach` | Time inside an upgraded WebSocket before the first broker attachment is forwarded or the attempt terminates. |
| `gateway_transport` | Duration from the forwarded attachment to the end of the browser connection observed by the gateway. |
| `gateway_input` and `gateway_output` | Time inside the gateway for validated binary frames, including validation and the downstream write until it resolves, times out or is canceled. |
| `broker_attach` | Unix socket authentication, runtime authority and attached state publication. Reports fresh attachment, actual retained-shell reuse, reuse with an output reset, and a new shell after a resume request. |
| `broker_transport` | Duration of an initialized broker connection until its input/output driver returns. |

The phase report shows counts by outcome, p95 histogram bounds and the exact sample count at or below 100 ms. Compare the 100 ms counts primarily on gateway forwarding phases. The write boundary ends when the local transport accepts the frame. Full browser round-trip measurements also cover network transit, broker and runtime work, and display. A session with a reconnect contributes separate transport observations. Broker reuse outcomes come from the retained shell and replay state. The aggregate labels contain no learner, attempt, connection or runtime identifiers, commands, output, origins, tickets, or frame sizes.

### Configure terminal metrics

Apply migration 0069. Give the gateway and broker a dedicated telemetry login. Its only application permission is to ingest bounded terminal windows. Use separate reporting and maintenance roles.

```sql
GRANT USAGE ON SCHEMA telemetry TO learning_terminal_metrics_writer, learning_metrics_reader, learning_maintenance;
GRANT EXECUTE ON FUNCTION telemetry.record_terminal_window(uuid,bigint,bigint,jsonb)
    TO learning_terminal_metrics_writer;
GRANT SELECT ON telemetry.terminal_window TO learning_metrics_reader;
GRANT EXECUTE ON FUNCTION telemetry.purge_terminal_windows(integer) TO learning_maintenance;
```

Set `TERMINAL_METRICS_DATABASE_URL` in the terminal gateway and broker. Omit it to disable collection. The optional `TERMINAL_METRICS_INTERVAL_SECONDS` accepts 1–600 seconds with a 30-second default. Each instrumented process opens at most one dedicated writer connection. A prolonged export outage or forced process exit can leave gaps. Schedule the seven-day purge as the maintenance role with `cron` access.

```sql
SELECT cron.schedule('terminal-metrics-retention', '*/10 * * * *',
    'SELECT telemetry.purge_terminal_windows(1000)');
```

### Read and verify the terminal report

The report reads complete windows selected by their end timestamp. The percentile bound is null for a phase and outcome whose p95 is above the last finite boundary of two hours. The browser drill uses independently scoped roles and a disposable database.

```sh
psql -X -v ON_ERROR_STOP=1 -v lookback_minutes=30 -f infrastructure/telemetry/terminal-summary.sql
VERIFY_TERMINAL_METRICS=1 infrastructure/web/verify.sh
```

The release still requires external integration metrics, trace propagation, representative sampling cost and measured deployed SLOs. [Release acceptance](../../docs/discovery/release-acceptance.md)
