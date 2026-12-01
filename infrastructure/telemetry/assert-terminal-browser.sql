SET ROLE terminal_metrics_drill_reporter;

DO $check$
BEGIN
    ASSERT NOT EXISTS (
        WITH expected(phase,outcome,minimum) AS (VALUES
            ('gateway_upgrade','accepted',2), ('gateway_upgrade','denied',1),
            ('gateway_attach','attached',2), ('gateway_transport','disconnected',1),
            ('gateway_input','forwarded',1), ('gateway_output','forwarded',1),
            ('broker_attach','attached',1), ('broker_attach','resumed',1),
            ('broker_transport','disconnected',1)
        ),
        observed AS (
            SELECT point.phase,point.outcome,sum(point.sample_count) AS samples
            FROM telemetry.terminal_window AS batch
            CROSS JOIN LATERAL jsonb_to_recordset(batch.points)
                AS point(phase text,outcome text,sample_count bigint)
            GROUP BY point.phase,point.outcome
        )
        SELECT 1
        FROM expected
        LEFT JOIN observed USING (phase,outcome)
        WHERE coalesce(observed.samples,0) < expected.minimum
    ), 'terminal browser telemetry is missing a forwarding, attach, resume, denial or transport observation';
    ASSERT NOT EXISTS (
        SELECT 1 FROM telemetry.terminal_window
        WHERE points::text LIKE '%terminal-browser-ready%'
           OR points::text LIKE '%delayed-while-terminal-disconnected%'
           OR points::text LIKE '%terminal-metrics-fixture.invalid%'
    ), 'terminal fixture content appeared in aggregate telemetry';
END
$check$;

RESET ROLE;
