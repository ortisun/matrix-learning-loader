\if :{?lookback_minutes}
\else
\set lookback_minutes 30
\endif

WITH series AS (
    SELECT point.*
    FROM telemetry.http_window AS batch
    CROSS JOIN LATERAL jsonb_to_recordset(batch.series) AS point(
        operation text,
        status_class text,
        request_count bigint,
        buckets jsonb
    )
    WHERE batch.ended_at_ms >= floor(extract(epoch FROM statement_timestamp()) * 1000)::bigint
        - greatest(1, least(10080, :'lookback_minutes'::integer))::bigint * 60000
), requests AS (
    SELECT operation, sum(request_count) AS total,
           coalesce(sum(request_count) FILTER (WHERE status_class = '4xx'), 0) AS client_errors,
           coalesce(sum(request_count) FILTER (WHERE status_class = '5xx'), 0) AS server_errors
    FROM series GROUP BY operation
), histograms AS (
    SELECT operation, ordinal, sum(bucket_count::bigint) AS requests
    FROM series
    CROSS JOIN LATERAL jsonb_array_elements_text(series.buckets)
        WITH ORDINALITY AS bucket(bucket_count, ordinal)
    GROUP BY operation, ordinal
), cumulative AS (
    SELECT operation, ordinal, requests,
           sum(requests) OVER (PARTITION BY operation ORDER BY ordinal) AS requests_at_or_below
    FROM histograms
)
SELECT requests.operation, total, client_errors, server_errors,
       round(100 * server_errors / total, 2) AS server_error_pct,
       (ARRAY[5,10,25,50,100,200,300,500,1000,2500,5000,10000])[p95.ordinal::integer]
           AS p95_upper_bound_ms,
       bucket_200.requests_at_or_below AS requests_at_or_below_200_ms,
       bucket_300.requests_at_or_below AS requests_at_or_below_300_ms,
       overflow.requests AS requests_above_10000_ms
FROM requests
LEFT JOIN LATERAL (
    SELECT ordinal FROM cumulative
    WHERE operation = requests.operation AND requests_at_or_below * 100 >= requests.total * 95
    ORDER BY ordinal LIMIT 1
) AS p95 ON true
JOIN cumulative AS bucket_200 ON bucket_200.operation = requests.operation AND bucket_200.ordinal = 6
JOIN cumulative AS bucket_300 ON bucket_300.operation = requests.operation AND bucket_300.ordinal = 7
JOIN cumulative AS overflow ON overflow.operation = requests.operation AND overflow.ordinal = 13
ORDER BY total DESC, requests.operation;
