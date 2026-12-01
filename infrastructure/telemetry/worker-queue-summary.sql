\if :{?lookback_minutes}
\else
\set lookback_minutes 60
\endif

WITH settings AS (
    SELECT statement_timestamp() AS report_at,
           greatest(1, least(10080, :'lookback_minutes'::integer)) AS lookback_minutes
), bounds AS (
    SELECT report_at,
           report_at - lookback_minutes * interval '1 minute' AS cutoff_at
    FROM settings
), sample_bounds AS (
    SELECT report_at, cutoff_at,
           date_bin(
               interval '1 minute',
               cutoff_at,
               timestamptz '2000-01-01 00:00:00+00'
           ) AS first_bucket_at
    FROM bounds
), live AS MATERIALIZED (
    SELECT observed_at, workload, ready_count, waiting_count,
           in_flight_count, blocked_count, oldest_ready_seconds
    FROM telemetry.worker_queue_backlog()
), samples AS (
    SELECT sample.workload,
           count(*)::bigint AS sample_count,
           max(sample.observed_at) AS last_sample_at,
           max(sample.ready_count) AS peak_ready_depth,
           max(sample.oldest_ready_seconds) AS peak_oldest_ready_seconds
    FROM telemetry.worker_queue_sample AS sample
    CROSS JOIN sample_bounds
    WHERE sample.bucket_at >= sample_bounds.first_bucket_at
      AND sample.observed_at >= sample_bounds.cutoff_at
      AND sample.observed_at <= sample_bounds.report_at
    GROUP BY sample.workload
)
SELECT live.workload,
       live.ready_count AS live_ready_count,
       live.waiting_count AS live_waiting_count,
       live.in_flight_count AS live_in_flight_count,
       live.blocked_count AS live_blocked_count,
       live.oldest_ready_seconds AS live_oldest_ready_seconds,
       live.observed_at AS live_observed_at,
       coalesce(samples.sample_count, 0)::bigint AS sample_count,
       samples.last_sample_at,
       samples.peak_ready_depth,
       samples.peak_oldest_ready_seconds
FROM live
LEFT JOIN samples ON samples.workload = live.workload
ORDER BY live.workload;
