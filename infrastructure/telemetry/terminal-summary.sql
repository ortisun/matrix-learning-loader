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
), points AS (
    SELECT point.*
    FROM telemetry.terminal_window AS batch
    CROSS JOIN bounds
    CROSS JOIN LATERAL jsonb_to_recordset(batch.points) AS point(
        phase text,
        outcome text,
        sample_count bigint,
        elapsed_us_sum bigint,
        buckets jsonb
    )
    WHERE batch.ended_at_ms >= bounds.cutoff_ms
      AND batch.ended_at_ms <= bounds.report_at_ms
), expanded AS (
    SELECT phase,outcome,sample_count,elapsed_us_sum,buckets
    FROM points
    UNION ALL
    SELECT phase,'all',sample_count,elapsed_us_sum,buckets
    FROM points
), counts AS (
    SELECT phase,outcome,
           sum(sample_count) AS total_samples,
           sum(elapsed_us_sum) AS elapsed_us_sum
    FROM expanded
    GROUP BY phase,outcome
), histograms AS (
    SELECT phase,outcome,ordinal,sum(bucket_count::bigint) AS samples
    FROM expanded
    CROSS JOIN LATERAL jsonb_array_elements_text(expanded.buckets)
        WITH ORDINALITY AS bucket(bucket_count,ordinal)
    GROUP BY phase,outcome,ordinal
), cumulative AS (
    SELECT phase,outcome,ordinal,samples,
           sum(samples) OVER (
               PARTITION BY phase,outcome ORDER BY ordinal
           ) AS samples_at_or_below
    FROM histograms
)
SELECT counts.phase,
       counts.outcome,
       counts.total_samples,
       counts.elapsed_us_sum,
       round(counts.elapsed_us_sum/counts.total_samples/1000,3) AS mean_elapsed_ms,
       (ARRAY[
           5,10,25,50,100,200,300,500,1000,2500,5000,10000,
           20000,30000,60000,120000,300000,600000,1200000,3600000,7200000
       ])[p95.ordinal::integer] AS p95_upper_bound_ms,
       bucket_100.samples_at_or_below AS samples_at_or_below_100_ms,
       overflow.samples AS samples_above_7200000_ms
FROM counts
LEFT JOIN LATERAL (
    SELECT ordinal
    FROM cumulative
    WHERE cumulative.phase=counts.phase
      AND cumulative.outcome=counts.outcome
      AND cumulative.samples_at_or_below*100 >= counts.total_samples*95
    ORDER BY ordinal
    LIMIT 1
) AS p95 ON true
JOIN cumulative AS bucket_100
    ON bucket_100.phase=counts.phase
   AND bucket_100.outcome=counts.outcome
   AND bucket_100.ordinal=5
JOIN cumulative AS overflow
    ON overflow.phase=counts.phase
   AND overflow.outcome=counts.outcome
   AND overflow.ordinal=22
ORDER BY counts.phase,
         CASE WHEN counts.outcome='all' THEN 0 ELSE 1 END,
         counts.outcome;
