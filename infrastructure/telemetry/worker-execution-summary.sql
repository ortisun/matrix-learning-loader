\if :{?lookback_minutes}
\else
\set lookback_minutes 30
\endif

WITH settings AS (
    SELECT floor(extract(epoch FROM statement_timestamp())*1000)::bigint AS report_at_ms,
           greatest(1,least(10080,:'lookback_minutes'::integer)) AS lookback_minutes
), bounds AS (
    SELECT report_at_ms,
           report_at_ms-lookback_minutes::bigint*60000 AS cutoff_ms
    FROM settings
), workloads(workload) AS (
    VALUES ('source_verification'),('grounded_generation'),('examination_deadline'),
           ('laboratory_work'),('laboratory_cleanup'),('embedding_projection')
), points AS (
    SELECT point.*
    FROM telemetry.worker_execution_window AS batch
    CROSS JOIN bounds
    CROSS JOIN LATERAL jsonb_to_recordset(batch.points) AS point(
        workload text,
        outcome text,
        run_count bigint,
        buckets jsonb
    )
    WHERE batch.ended_at_ms >= bounds.cutoff_ms
      AND batch.ended_at_ms <= bounds.report_at_ms
), outcomes AS (
    SELECT workload,
           sum(run_count) AS total_runs,
           coalesce(sum(run_count) FILTER (WHERE outcome='succeeded'),0) AS succeeded_runs,
           coalesce(sum(run_count) FILTER (WHERE outcome='deferred'),0) AS deferred_runs,
           coalesce(sum(run_count) FILTER (WHERE outcome='failed'),0) AS failed_runs,
           coalesce(sum(run_count) FILTER (WHERE outcome='lost'),0) AS lost_runs,
           coalesce(sum(run_count) FILTER (WHERE outcome='error'),0) AS error_runs
    FROM points
    GROUP BY workload
), histograms AS (
    SELECT workload,ordinal,sum(bucket_count::bigint) AS runs
    FROM points
    CROSS JOIN LATERAL jsonb_array_elements_text(points.buckets)
        WITH ORDINALITY AS bucket(bucket_count,ordinal)
    GROUP BY workload,ordinal
), cumulative AS (
    SELECT workload,ordinal,runs,
           sum(runs) OVER (PARTITION BY workload ORDER BY ordinal) AS runs_at_or_below
    FROM histograms
)
SELECT known.workload,
       coalesce(outcomes.total_runs,0) AS total_runs,
       coalesce(outcomes.succeeded_runs,0) AS succeeded_runs,
       coalesce(outcomes.deferred_runs,0) AS deferred_runs,
       coalesce(outcomes.failed_runs,0) AS failed_runs,
       coalesce(outcomes.lost_runs,0) AS lost_runs,
       coalesce(outcomes.error_runs,0) AS error_runs,
       (ARRAY[
           5,10,25,50,100,200,300,500,1000,2500,5000,10000,
           20000,30000,60000,120000
       ])[p95.ordinal::integer] AS p95_upper_bound_ms,
       coalesce(overflow.runs,0) AS runs_above_120000_ms
FROM workloads AS known
LEFT JOIN outcomes ON outcomes.workload=known.workload
LEFT JOIN LATERAL (
    SELECT ordinal
    FROM cumulative
    WHERE cumulative.workload=known.workload
      AND cumulative.runs_at_or_below*100 >= outcomes.total_runs*95
    ORDER BY ordinal
    LIMIT 1
) AS p95 ON true
LEFT JOIN cumulative AS overflow
    ON overflow.workload=known.workload AND overflow.ordinal=17
ORDER BY coalesce(outcomes.total_runs,0) DESC,known.workload;
