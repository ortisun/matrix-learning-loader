\set ON_ERROR_STOP on
BEGIN;

CREATE ROLE terminal_telemetry_writer_test NOLOGIN;
CREATE ROLE terminal_telemetry_reporter_test NOLOGIN;
CREATE ROLE terminal_telemetry_maintenance_test NOLOGIN;

DO $test$
BEGIN
    ASSERT NOT has_schema_privilege('public','telemetry','USAGE');
    ASSERT NOT has_table_privilege(
        'public','telemetry.terminal_window',
        'SELECT,INSERT,UPDATE,DELETE,TRUNCATE,REFERENCES,TRIGGER'
    );
    ASSERT NOT has_function_privilege(
        'public','telemetry.record_terminal_window(uuid,bigint,bigint,jsonb)','EXECUTE'
    );
    ASSERT NOT has_function_privilege(
        'public','telemetry.purge_terminal_windows(integer)','EXECUTE'
    );
END
$test$;

GRANT USAGE ON SCHEMA telemetry TO
    terminal_telemetry_writer_test,
    terminal_telemetry_reporter_test,
    terminal_telemetry_maintenance_test;
GRANT EXECUTE ON FUNCTION telemetry.record_terminal_window(uuid,bigint,bigint,jsonb)
    TO terminal_telemetry_writer_test;
GRANT SELECT ON telemetry.terminal_window TO terminal_telemetry_reporter_test;
GRANT EXECUTE ON FUNCTION telemetry.purge_terminal_windows(integer)
    TO terminal_telemetry_maintenance_test;

DO $test$
BEGIN
    ASSERT has_function_privilege(
        'terminal_telemetry_writer_test',
        'telemetry.record_terminal_window(uuid,bigint,bigint,jsonb)','EXECUTE'
    );
    ASSERT NOT has_table_privilege(
        'terminal_telemetry_writer_test','telemetry.terminal_window','SELECT,INSERT,UPDATE,DELETE'
    );
    ASSERT NOT has_function_privilege(
        'terminal_telemetry_writer_test','telemetry.purge_terminal_windows(integer)','EXECUTE'
    );

    ASSERT has_table_privilege(
        'terminal_telemetry_reporter_test','telemetry.terminal_window','SELECT'
    );
    ASSERT NOT has_table_privilege(
        'terminal_telemetry_reporter_test','telemetry.terminal_window','INSERT,UPDATE,DELETE'
    );
    ASSERT NOT has_function_privilege(
        'terminal_telemetry_reporter_test',
        'telemetry.record_terminal_window(uuid,bigint,bigint,jsonb)','EXECUTE'
    );
    ASSERT NOT has_function_privilege(
        'terminal_telemetry_reporter_test','telemetry.purge_terminal_windows(integer)','EXECUTE'
    );

    ASSERT has_function_privilege(
        'terminal_telemetry_maintenance_test','telemetry.purge_terminal_windows(integer)','EXECUTE'
    );
    ASSERT NOT has_table_privilege(
        'terminal_telemetry_maintenance_test','telemetry.terminal_window','SELECT,INSERT,UPDATE,DELETE'
    );
    ASSERT NOT has_function_privilege(
        'terminal_telemetry_maintenance_test',
        'telemetry.record_terminal_window(uuid,bigint,bigint,jsonb)','EXECUTE'
    );
END
$test$;

SET LOCAL ROLE terminal_telemetry_writer_test;
DO $test$
<<fixture>>
DECLARE
    window_id constant uuid := '69000000-0069-4069-8069-000000000001';
    now_ms bigint := floor(extract(epoch FROM clock_timestamp())*1000)::bigint;
    valid_points constant jsonb := '[
      {"phase":"gateway_transport","outcome":"accepted",
       "sample_count":4,"elapsed_us_sum":200000,
       "buckets":[1,1,0,0,1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,1]},
      {"phase":"broker_attach","outcome":"unavailable",
       "sample_count":1,"elapsed_us_sum":7200001000,
       "buckets":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,1]}
    ]';
    all_points jsonb;
    stored record;
BEGIN
    SELECT jsonb_agg(
        jsonb_build_object(
            'phase',phase,
            'outcome',outcome,
            'sample_count',1,
            'elapsed_us_sum',0,
            'buckets','[1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]'::jsonb
        ) ORDER BY phase,outcome
    )
    INTO STRICT all_points
    FROM unnest(ARRAY[
        'gateway_upgrade','gateway_attach','gateway_transport','gateway_input',
        'gateway_output','broker_attach','broker_transport'
    ]) AS phases(phase)
    CROSS JOIN unnest(ARRAY[
        'accepted','attached','resumed','resumed_with_reset','restarted','denied',
        'invalid','capacity','unavailable','expired','service_error','disconnected',
        'shell_exited','shutdown','forwarded','detached'
    ]) AS outcomes(outcome);

    ASSERT jsonb_array_length(all_points)=112;
    ASSERT telemetry.record_terminal_window(NULL,now_ms-1000,now_ms,valid_points)='invalid';
    ASSERT telemetry.record_terminal_window(window_id,NULL,now_ms,valid_points)='invalid';
    ASSERT telemetry.record_terminal_window(window_id,now_ms-1000,NULL,valid_points)='invalid';
    ASSERT telemetry.record_terminal_window(window_id,-1,now_ms,valid_points)='invalid';
    ASSERT telemetry.record_terminal_window(window_id,now_ms,now_ms-1,valid_points)='invalid';
    ASSERT telemetry.record_terminal_window(
        window_id,-9223372036854775808,9223372036854775807,valid_points
    )='invalid';
    ASSERT telemetry.record_terminal_window(window_id,0,86400001,valid_points)='invalid';
    ASSERT telemetry.record_terminal_window(window_id,0,253402300800000,valid_points)='invalid';

    ASSERT telemetry.record_terminal_window(window_id,now_ms-1000,now_ms,NULL)='invalid';
    ASSERT telemetry.record_terminal_window(window_id,now_ms-1000,now_ms,'null')='invalid';
    ASSERT telemetry.record_terminal_window(window_id,now_ms-1000,now_ms,'{}')='invalid';
    ASSERT telemetry.record_terminal_window(window_id,now_ms-1000,now_ms,'[]')='invalid';
    ASSERT telemetry.record_terminal_window(
        window_id,now_ms-1000,now_ms,all_points||(all_points->0)
    )='invalid';
    ASSERT telemetry.record_terminal_window(
        window_id,now_ms-1000,now_ms,
        jsonb_build_array(jsonb_build_object(
          'phase',repeat('x',1048577),'outcome','accepted',
          'sample_count',1,'elapsed_us_sum',1,
          'buckets','[1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]'::jsonb
        ))
    )='invalid';

    ASSERT telemetry.record_terminal_window(window_id,now_ms-1000,now_ms,'[null]')='invalid';
    ASSERT telemetry.record_terminal_window(window_id,now_ms-1000,now_ms,'[1]')='invalid';
    ASSERT telemetry.record_terminal_window(
        window_id,now_ms-1000,now_ms,'[{"phase":"gateway_upgrade"}]'
    )='invalid';
    ASSERT telemetry.record_terminal_window(
        window_id,now_ms-1000,now_ms,
        '[{"phase":"gateway_upgrade","outcome":"accepted","sample_count":1,
           "elapsed_us_sum":1,"buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0],
           "attempt_id":"69000000-0069-4069-8069-000000000099"}]'
    )='invalid';
    ASSERT telemetry.record_terminal_window(
        window_id,now_ms-1000,now_ms,
        '[{"phase":1,"outcome":"accepted","sample_count":1,"elapsed_us_sum":1,
           "buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]'
    )='invalid';
    ASSERT telemetry.record_terminal_window(
        window_id,now_ms-1000,now_ms,
        '[{"phase":"worker","outcome":"accepted","sample_count":1,"elapsed_us_sum":1,
           "buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]'
    )='invalid';
    ASSERT telemetry.record_terminal_window(
        window_id,now_ms-1000,now_ms,
        '[{"phase":"gateway_upgrade","outcome":"cancelled","sample_count":1,
           "elapsed_us_sum":1,"buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]'
    )='invalid';

    ASSERT telemetry.record_terminal_window(
        window_id,now_ms-1000,now_ms,
        '[{"phase":"gateway_upgrade","outcome":"accepted","sample_count":0,
           "elapsed_us_sum":1,"buckets":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]'
    )='invalid';
    ASSERT telemetry.record_terminal_window(
        window_id,now_ms-1000,now_ms,
        '[{"phase":"gateway_upgrade","outcome":"accepted","sample_count":1.0,
           "elapsed_us_sum":1,"buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]'
    )='invalid';
    ASSERT telemetry.record_terminal_window(
        window_id,now_ms-1000,now_ms,
        '[{"phase":"gateway_upgrade","outcome":"accepted","sample_count":9223372036854775808,
           "elapsed_us_sum":1,"buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]'
    )='invalid';
    ASSERT telemetry.record_terminal_window(
        window_id,now_ms-1000,now_ms,
        '[{"phase":"gateway_upgrade","outcome":"accepted","sample_count":1,
           "elapsed_us_sum":-1,"buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]'
    )='invalid';
    ASSERT telemetry.record_terminal_window(
        window_id,now_ms-1000,now_ms,
        '[{"phase":"gateway_upgrade","outcome":"accepted","sample_count":1,
           "elapsed_us_sum":9223372036854775808,
           "buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]'
    )='invalid';

    ASSERT telemetry.record_terminal_window(
        window_id,now_ms-1000,now_ms,
        '[{"phase":"gateway_upgrade","outcome":"accepted","sample_count":1,
           "elapsed_us_sum":1,"buckets":{}}]'
    )='invalid';
    ASSERT telemetry.record_terminal_window(
        window_id,now_ms-1000,now_ms,
        '[{"phase":"gateway_upgrade","outcome":"accepted","sample_count":1,
           "elapsed_us_sum":1,"buckets":[1]}]'
    )='invalid';
    ASSERT telemetry.record_terminal_window(
        window_id,now_ms-1000,now_ms,
        '[{"phase":"gateway_upgrade","outcome":"accepted","sample_count":1,
           "elapsed_us_sum":1,"buckets":[-1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,2]}]'
    )='invalid';
    ASSERT telemetry.record_terminal_window(
        window_id,now_ms-1000,now_ms,
        '[{"phase":"gateway_upgrade","outcome":"accepted","sample_count":1,
           "elapsed_us_sum":1,"buckets":[1.0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]'
    )='invalid';
    ASSERT telemetry.record_terminal_window(
        window_id,now_ms-1000,now_ms,
        '[{"phase":"gateway_upgrade","outcome":"accepted","sample_count":2,
           "elapsed_us_sum":1,"buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]'
    )='invalid';
    ASSERT telemetry.record_terminal_window(
        window_id,now_ms-1000,now_ms,valid_points||(valid_points->0)
    )='invalid';

    ASSERT telemetry.record_terminal_window(
        '69000000-0069-4069-8069-000000000112',now_ms-1000,now_ms,all_points
    )='created';
    ASSERT telemetry.record_terminal_window(window_id,now_ms-1000,now_ms,valid_points)='created';
    ASSERT telemetry.record_terminal_window(window_id,now_ms-1000,now_ms,valid_points)='replayed';
    ASSERT telemetry.record_terminal_window(window_id,now_ms-1000,now_ms+1,valid_points)='conflict';
    ASSERT telemetry.record_terminal_window(
        window_id,now_ms-1000,now_ms,
        jsonb_set(valid_points,'{0,elapsed_us_sum}','200001')
    )='conflict';

    RESET ROLE;
    SELECT * INTO STRICT stored
    FROM telemetry.terminal_window
    WHERE terminal_window.window_id=fixture.window_id;
    ASSERT stored.started_at_ms=now_ms-1000
       AND stored.ended_at_ms=now_ms
       AND stored.points=valid_points;
    ASSERT (SELECT count(*)=1 FROM telemetry.terminal_window
            WHERE terminal_window.window_id=fixture.window_id);
    SET LOCAL ROLE terminal_telemetry_writer_test;

    BEGIN
        INSERT INTO telemetry.terminal_window
        VALUES(gen_random_uuid(),now_ms-1,now_ms,valid_points);
        RAISE EXCEPTION 'restricted writer inserted directly';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    BEGIN
        PERFORM telemetry.purge_terminal_windows(1);
        RAISE EXCEPTION 'restricted writer purged telemetry';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
END
$test$;
RESET ROLE;

SET LOCAL ROLE terminal_telemetry_reporter_test;
DO $test$
BEGIN
    ASSERT (SELECT count(*)=2 FROM telemetry.terminal_window);
    BEGIN
        PERFORM telemetry.record_terminal_window(
            gen_random_uuid(),1,2,
            '[{"phase":"gateway_upgrade","outcome":"accepted","sample_count":1,
               "elapsed_us_sum":1,"buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]'
        );
        RAISE EXCEPTION 'reporter recorded telemetry';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
END
$test$;
RESET ROLE;

DO $test$
DECLARE
    now_ms bigint := floor(extract(epoch FROM clock_timestamp())*1000)::bigint;
    valid_points constant jsonb := '[{"phase":"broker_transport","outcome":"detached",
      "sample_count":1,"elapsed_us_sum":0,
      "buckets":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,1]}]';
BEGIN
    INSERT INTO telemetry.terminal_window(window_id,started_at_ms,ended_at_ms,points)
    SELECT md5('terminal-telemetry-retention-'||n::text)::uuid,
           now_ms-interval_ms-1000,now_ms-interval_ms,valid_points
    FROM generate_series(1,1002) AS n
    CROSS JOIN (VALUES (8::bigint*24*60*60*1000)) AS age(interval_ms);

    ASSERT telemetry.record_terminal_window(
        '69000000-0069-4069-8069-000000000002',
        now_ms-6*24*60*60*1000,now_ms-6*24*60*60*1000+1000,valid_points
    )='created';
END
$test$;

SET LOCAL ROLE terminal_telemetry_maintenance_test;
DO $test$
BEGIN
    ASSERT telemetry.purge_terminal_windows(NULL)=0;
    ASSERT telemetry.purge_terminal_windows(0)=0;
    ASSERT telemetry.purge_terminal_windows(5000)=1000;
    ASSERT telemetry.purge_terminal_windows(5000)=2;
    ASSERT telemetry.purge_terminal_windows(5000)=0;
END
$test$;
RESET ROLE;

DO $test$
BEGIN
    ASSERT (SELECT count(*)=3 FROM telemetry.terminal_window);
    ASSERT EXISTS(
        SELECT FROM telemetry.terminal_window
        WHERE window_id='69000000-0069-4069-8069-000000000002'
    );
END
$test$;

ROLLBACK;
