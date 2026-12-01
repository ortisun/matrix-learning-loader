\set ON_ERROR_STOP on
BEGIN;

CREATE ROLE worker_execution_writer_test NOLOGIN;
CREATE ROLE worker_execution_reporter_test NOLOGIN;
CREATE ROLE worker_execution_maintenance_test NOLOGIN;

DO $test$
BEGIN
    ASSERT NOT has_schema_privilege('public','telemetry','USAGE');
    ASSERT NOT has_table_privilege(
        'public','telemetry.worker_execution_window',
        'SELECT,INSERT,UPDATE,DELETE,TRUNCATE,REFERENCES,TRIGGER'
    );
    ASSERT NOT has_function_privilege(
        'public','telemetry.record_worker_execution_window(uuid,bigint,bigint,jsonb)','EXECUTE'
    );
    ASSERT NOT has_function_privilege(
        'public','telemetry.purge_worker_execution_windows(integer)','EXECUTE'
    );
END
$test$;

GRANT USAGE ON SCHEMA telemetry TO
    worker_execution_writer_test,
    worker_execution_reporter_test,
    worker_execution_maintenance_test;
GRANT EXECUTE ON FUNCTION telemetry.record_worker_execution_window(uuid,bigint,bigint,jsonb)
    TO worker_execution_writer_test;
GRANT SELECT ON telemetry.worker_execution_window
    TO worker_execution_reporter_test;
GRANT EXECUTE ON FUNCTION telemetry.purge_worker_execution_windows(integer)
    TO worker_execution_maintenance_test;

DO $test$
BEGIN
    ASSERT has_function_privilege(
        'worker_execution_writer_test',
        'telemetry.record_worker_execution_window(uuid,bigint,bigint,jsonb)','EXECUTE'
    );
    ASSERT NOT has_table_privilege(
        'worker_execution_writer_test','telemetry.worker_execution_window','SELECT,INSERT,UPDATE,DELETE'
    );
    ASSERT NOT has_function_privilege(
        'worker_execution_writer_test','telemetry.purge_worker_execution_windows(integer)','EXECUTE'
    );

    ASSERT has_table_privilege(
        'worker_execution_reporter_test','telemetry.worker_execution_window','SELECT'
    );
    ASSERT NOT has_table_privilege(
        'worker_execution_reporter_test','telemetry.worker_execution_window','INSERT,UPDATE,DELETE'
    );
    ASSERT NOT has_function_privilege(
        'worker_execution_reporter_test',
        'telemetry.record_worker_execution_window(uuid,bigint,bigint,jsonb)','EXECUTE'
    );
    ASSERT NOT has_function_privilege(
        'worker_execution_reporter_test','telemetry.purge_worker_execution_windows(integer)','EXECUTE'
    );

    ASSERT has_function_privilege(
        'worker_execution_maintenance_test','telemetry.purge_worker_execution_windows(integer)','EXECUTE'
    );
    ASSERT NOT has_table_privilege(
        'worker_execution_maintenance_test','telemetry.worker_execution_window','SELECT,INSERT,UPDATE,DELETE'
    );
    ASSERT NOT has_function_privilege(
        'worker_execution_maintenance_test',
        'telemetry.record_worker_execution_window(uuid,bigint,bigint,jsonb)','EXECUTE'
    );
END
$test$;

SET LOCAL ROLE worker_execution_writer_test;
DO $test$
<<fixture>>
DECLARE
    window_id constant uuid := '68000000-0068-4068-8068-000000000001';
    now_ms bigint := floor(extract(epoch FROM clock_timestamp())*1000)::bigint;
    valid_points constant jsonb := '[
      {"workload":"source_verification","outcome":"succeeded",
       "run_count":3,"elapsed_us_sum":47000,
       "buckets":[1,1,1,0,0,0,0,0,0,0,0,0,0,0,0,0,0]},
      {"workload":"laboratory_work","outcome":"failed",
       "run_count":1,"elapsed_us_sum":121000000,
       "buckets":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,1]}
    ]';
    all_points jsonb;
    stored record;
BEGIN
    SELECT jsonb_agg(
        jsonb_build_object(
            'workload',workload,
            'outcome',outcome,
            'run_count',1,
            'elapsed_us_sum',0,
            'buckets','[1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]'::jsonb
        ) ORDER BY workload,outcome
    )
    INTO STRICT all_points
    FROM unnest(ARRAY[
        'source_verification','grounded_generation','examination_deadline',
        'laboratory_work','laboratory_cleanup','embedding_projection',
        'scenario_qualification','laboratory_generation'
    ]) AS workloads(workload)
    CROSS JOIN unnest(ARRAY[
        'succeeded','deferred','failed','lost','error'
    ]) AS outcomes(outcome);

    ASSERT telemetry.record_worker_execution_window(NULL,now_ms-1000,now_ms,valid_points)='invalid';
    ASSERT telemetry.record_worker_execution_window(window_id,NULL,now_ms,valid_points)='invalid';
    ASSERT telemetry.record_worker_execution_window(window_id,now_ms-1000,NULL,valid_points)='invalid';
    ASSERT telemetry.record_worker_execution_window(window_id,-1,now_ms,valid_points)='invalid';
    ASSERT telemetry.record_worker_execution_window(window_id,now_ms,now_ms-1,valid_points)='invalid';
    ASSERT telemetry.record_worker_execution_window(
        window_id,-9223372036854775808,9223372036854775807,valid_points
    )='invalid';
    ASSERT telemetry.record_worker_execution_window(
        window_id,9223372036854775807,-9223372036854775808,valid_points
    )='invalid';
    ASSERT telemetry.record_worker_execution_window(window_id,0,9223372036854775807,valid_points)='invalid';
    ASSERT telemetry.record_worker_execution_window(window_id,0,86400001,valid_points)='invalid';
    ASSERT telemetry.record_worker_execution_window(window_id,0,253402300800000,valid_points)='invalid';

    ASSERT telemetry.record_worker_execution_window(window_id,now_ms-1000,now_ms,NULL)='invalid';
    ASSERT telemetry.record_worker_execution_window(window_id,now_ms-1000,now_ms,'null')='invalid';
    ASSERT telemetry.record_worker_execution_window(window_id,now_ms-1000,now_ms,'{}')='invalid';
    ASSERT telemetry.record_worker_execution_window(window_id,now_ms-1000,now_ms,'[]')='invalid';
    ASSERT telemetry.record_worker_execution_window(
        window_id,now_ms-1000,now_ms,all_points||(all_points->0)
    )='invalid';
    ASSERT telemetry.record_worker_execution_window(
        window_id,now_ms-1000,now_ms,
        jsonb_build_array(jsonb_build_object(
          'workload',repeat('x',1048577),'outcome','succeeded',
          'run_count',1,'elapsed_us_sum',1,
          'buckets','[1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]'::jsonb
        ))
    )='invalid';

    -- Object shape and types are checked before key extraction and numeric casts.
    ASSERT telemetry.record_worker_execution_window(window_id,now_ms-1000,now_ms,'[null]')='invalid';
    ASSERT telemetry.record_worker_execution_window(window_id,now_ms-1000,now_ms,'[1]')='invalid';
    ASSERT telemetry.record_worker_execution_window(
        window_id,now_ms-1000,now_ms,'[{"workload":"source_verification"}]'
    )='invalid';
    ASSERT telemetry.record_worker_execution_window(
        window_id,now_ms-1000,now_ms,
        '[{"workload":"source_verification","outcome":"succeeded","run_count":1,
           "elapsed_us_sum":1,"buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0],
           "job_id":"68000000-0068-4068-8068-000000000099"}]'
    )='invalid';
    ASSERT telemetry.record_worker_execution_window(
        window_id,now_ms-1000,now_ms,
        '[{"workload":1,"outcome":"succeeded","run_count":1,"elapsed_us_sum":1,
           "buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]'
    )='invalid';
    ASSERT telemetry.record_worker_execution_window(
        window_id,now_ms-1000,now_ms,
        '[{"workload":"embedding_retry","outcome":"succeeded","run_count":1,"elapsed_us_sum":1,
           "buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]'
    )='invalid';
    ASSERT telemetry.record_worker_execution_window(
        window_id,now_ms-1000,now_ms,
        '[{"workload":"source_verification","outcome":"cancelled","run_count":1,"elapsed_us_sum":1,
           "buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]'
    )='invalid';

    ASSERT telemetry.record_worker_execution_window(
        window_id,now_ms-1000,now_ms,
        '[{"workload":"source_verification","outcome":"succeeded","run_count":0,"elapsed_us_sum":1,
           "buckets":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]'
    )='invalid';
    ASSERT telemetry.record_worker_execution_window(
        window_id,now_ms-1000,now_ms,
        '[{"workload":"source_verification","outcome":"succeeded","run_count":1.0,"elapsed_us_sum":1,
           "buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]'
    )='invalid';
    ASSERT telemetry.record_worker_execution_window(
        window_id,now_ms-1000,now_ms,
        '[{"workload":"source_verification","outcome":"succeeded","run_count":9223372036854775808,
           "elapsed_us_sum":1,"buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]'
    )='invalid';
    ASSERT telemetry.record_worker_execution_window(
        window_id,now_ms-1000,now_ms,
        '[{"workload":"source_verification","outcome":"succeeded","run_count":1,"elapsed_us_sum":-1,
           "buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]'
    )='invalid';
    ASSERT telemetry.record_worker_execution_window(
        window_id,now_ms-1000,now_ms,
        '[{"workload":"source_verification","outcome":"succeeded","run_count":1,
           "elapsed_us_sum":9223372036854775808,
           "buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]'
    )='invalid';

    ASSERT telemetry.record_worker_execution_window(
        window_id,now_ms-1000,now_ms,
        '[{"workload":"source_verification","outcome":"succeeded","run_count":1,"elapsed_us_sum":1,
           "buckets":{}}]'
    )='invalid';
    ASSERT telemetry.record_worker_execution_window(
        window_id,now_ms-1000,now_ms,
        '[{"workload":"source_verification","outcome":"succeeded","run_count":1,"elapsed_us_sum":1,
           "buckets":[1]}]'
    )='invalid';
    ASSERT telemetry.record_worker_execution_window(
        window_id,now_ms-1000,now_ms,
        '[{"workload":"source_verification","outcome":"succeeded","run_count":1,"elapsed_us_sum":1,
           "buckets":[-1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,2]}]'
    )='invalid';
    ASSERT telemetry.record_worker_execution_window(
        window_id,now_ms-1000,now_ms,
        '[{"workload":"source_verification","outcome":"succeeded","run_count":1,"elapsed_us_sum":1,
           "buckets":[1.0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]'
    )='invalid';
    ASSERT telemetry.record_worker_execution_window(
        window_id,now_ms-1000,now_ms,
        '[{"workload":"source_verification","outcome":"succeeded","run_count":1,"elapsed_us_sum":1,
           "buckets":[9223372036854775808,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]'
    )='invalid';
    ASSERT telemetry.record_worker_execution_window(
        window_id,now_ms-1000,now_ms,
        '[{"workload":"source_verification","outcome":"succeeded","run_count":2,"elapsed_us_sum":1,
           "buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]'
    )='invalid';
    ASSERT telemetry.record_worker_execution_window(
        window_id,now_ms-1000,now_ms,valid_points||(valid_points->0)
    )='invalid';

    ASSERT telemetry.record_worker_execution_window(
        '68000000-0068-4068-8068-000000000030',now_ms-1000,now_ms,all_points
    )='created';
    ASSERT telemetry.record_worker_execution_window(window_id,now_ms-1000,now_ms,valid_points)='created';
    ASSERT telemetry.record_worker_execution_window(window_id,now_ms-1000,now_ms,valid_points)='replayed';
    ASSERT telemetry.record_worker_execution_window(window_id,now_ms-1000,now_ms+1,valid_points)='conflict';
    ASSERT telemetry.record_worker_execution_window(
        window_id,now_ms-1000,now_ms,
        jsonb_set(valid_points,'{0,elapsed_us_sum}','47001')
    )='conflict';

    RESET ROLE;
    SELECT * INTO STRICT stored
    FROM telemetry.worker_execution_window
    WHERE worker_execution_window.window_id=fixture.window_id;
    ASSERT stored.started_at_ms=now_ms-1000
       AND stored.ended_at_ms=now_ms
       AND stored.points=valid_points;
    ASSERT (SELECT count(*)=1 FROM telemetry.worker_execution_window
            WHERE worker_execution_window.window_id=fixture.window_id);
    SET LOCAL ROLE worker_execution_writer_test;

    BEGIN
        INSERT INTO telemetry.worker_execution_window
        VALUES(gen_random_uuid(),now_ms-1,now_ms,valid_points);
        RAISE EXCEPTION 'restricted writer inserted directly';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    BEGIN
        PERFORM telemetry.purge_worker_execution_windows(1);
        RAISE EXCEPTION 'restricted writer purged telemetry';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
END
$test$;
RESET ROLE;

SET LOCAL ROLE worker_execution_reporter_test;
DO $test$
BEGIN
    ASSERT (SELECT count(*)=2 FROM telemetry.worker_execution_window);
    BEGIN
        PERFORM telemetry.record_worker_execution_window(
            gen_random_uuid(),1,2,
            '[{"workload":"source_verification","outcome":"succeeded","run_count":1,
               "elapsed_us_sum":1,"buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]'
        );
        RAISE EXCEPTION 'reporter recorded telemetry';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
END
$test$;
RESET ROLE;

-- Retention is strict and large requested batches remain capped at 1,000.
DO $test$
DECLARE
    now_ms bigint := floor(extract(epoch FROM clock_timestamp())*1000)::bigint;
    valid_points constant jsonb := '[{"workload":"embedding_projection","outcome":"deferred",
      "run_count":1,"elapsed_us_sum":0,"buckets":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,1]}]';
BEGIN
    INSERT INTO telemetry.worker_execution_window(window_id,started_at_ms,ended_at_ms,points)
    SELECT md5('worker-execution-retention-'||n::text)::uuid,
           now_ms-interval_ms-1000,now_ms-interval_ms,valid_points
    FROM generate_series(1,1002) AS n
    CROSS JOIN (VALUES (8::bigint*24*60*60*1000)) AS age(interval_ms);

    ASSERT telemetry.record_worker_execution_window(
        '68000000-0068-4068-8068-000000000002',
        now_ms-6*24*60*60*1000,now_ms-6*24*60*60*1000+1000,valid_points
    )='created';
END
$test$;

SET LOCAL ROLE worker_execution_maintenance_test;
DO $test$
BEGIN
    ASSERT telemetry.purge_worker_execution_windows(NULL)=0;
    ASSERT telemetry.purge_worker_execution_windows(0)=0;
    ASSERT telemetry.purge_worker_execution_windows(5000)=1000;
    ASSERT telemetry.purge_worker_execution_windows(5000)=2;
    ASSERT telemetry.purge_worker_execution_windows(5000)=0;
END
$test$;
RESET ROLE;

DO $test$
BEGIN
    ASSERT (SELECT count(*)=3 FROM telemetry.worker_execution_window);
    ASSERT EXISTS(
        SELECT FROM telemetry.worker_execution_window
        WHERE window_id='68000000-0068-4068-8068-000000000002'
    );
END
$test$;

ROLLBACK;
