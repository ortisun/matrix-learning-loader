\set ON_ERROR_STOP on
BEGIN;

CREATE ROLE http_telemetry_writer_test;

DO $test$
BEGIN
    ASSERT NOT has_schema_privilege('public','telemetry','USAGE');
    ASSERT NOT has_table_privilege('public','telemetry.http_window','SELECT,INSERT,UPDATE,DELETE,TRUNCATE,REFERENCES,TRIGGER');
    ASSERT NOT has_function_privilege('public','telemetry.record_http_window(uuid,bigint,bigint,jsonb)','EXECUTE');
    ASSERT NOT has_function_privilege('public','telemetry.purge_http_windows(integer)','EXECUTE');
END
$test$;

GRANT USAGE ON SCHEMA telemetry TO http_telemetry_writer_test;
GRANT EXECUTE ON FUNCTION telemetry.record_http_window(uuid,bigint,bigint,jsonb)
    TO http_telemetry_writer_test;

SET LOCAL ROLE http_telemetry_writer_test;
DO $test$
<<fixture>>
DECLARE
    window_id constant uuid := '66000000-0066-4066-8066-000000000001';
    valid_series constant jsonb := '[
      {"operation":"lesson","method":"GET","status_class":"2xx",
       "request_count":3,"elapsed_us_sum":47000,
       "buckets":[1,1,1,0,0,0,0,0,0,0,0,0,0]},
      {"operation":"laboratory","method":"POST","status_class":"5xx",
       "request_count":1,"elapsed_us_sum":12000000,
       "buckets":[0,0,0,0,0,0,0,0,0,0,0,1,0]}
    ]';
    stored record;
BEGIN
    ASSERT telemetry.record_http_window(NULL,1000,2000,valid_series)='invalid';
    ASSERT telemetry.record_http_window(window_id,NULL,2000,valid_series)='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,NULL,valid_series)='invalid';
    ASSERT telemetry.record_http_window(window_id,-1,2000,valid_series)='invalid';
    ASSERT telemetry.record_http_window(window_id,2001,2000,valid_series)='invalid';
    ASSERT telemetry.record_http_window(window_id,-9223372036854775808,
        9223372036854775807,valid_series)='invalid';
    ASSERT telemetry.record_http_window(window_id,9223372036854775807,
        -9223372036854775808,valid_series)='invalid';
    ASSERT telemetry.record_http_window(window_id,0,9223372036854775807,valid_series)='invalid';
    ASSERT telemetry.record_http_window(window_id,0,86400001,valid_series)='invalid';
    ASSERT telemetry.record_http_window(window_id,0,253402300800000,valid_series)='invalid';

    ASSERT telemetry.record_http_window(window_id,1000,2000,NULL)='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,'null')='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,'{}')='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,'[]')='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,
        (SELECT jsonb_agg(valid_series->0) FROM generate_series(1,577)))='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,
        jsonb_build_array(jsonb_build_object(
          'operation',repeat('x',1048577),'method','GET','status_class','2xx',
          'request_count',1,'elapsed_us_sum',1,
          'buckets','[1,0,0,0,0,0,0,0,0,0,0,0,0]'::jsonb)))='invalid';

    -- Object shape and types are checked before any key extraction or cast.
    ASSERT telemetry.record_http_window(window_id,1000,2000,'[null]')='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,'[1]')='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,
        '[{"operation":"lesson"}]')='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,
        '[{"operation":"lesson","method":"GET","status_class":"2xx","request_count":1,
           "elapsed_us_sum":1,"buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0],"extra":true}]')='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,
        '[{"operation":1,"method":"GET","status_class":"2xx","request_count":1,
           "elapsed_us_sum":1,"buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0]}]')='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,
        '[{"operation":"unknown","method":"GET","status_class":"2xx","request_count":1,
           "elapsed_us_sum":1,"buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0]}]')='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,
        '[{"operation":"lesson","method":"TRACE","status_class":"2xx","request_count":1,
           "elapsed_us_sum":1,"buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0]}]')='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,
        '[{"operation":"lesson","method":"GET","status_class":"200","request_count":1,
           "elapsed_us_sum":1,"buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0]}]')='invalid';

    ASSERT telemetry.record_http_window(window_id,1000,2000,
        '[{"operation":"lesson","method":"GET","status_class":"2xx","request_count":0,
           "elapsed_us_sum":1,"buckets":[0,0,0,0,0,0,0,0,0,0,0,0,0]}]')='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,
        '[{"operation":"lesson","method":"GET","status_class":"2xx","request_count":1.5,
           "elapsed_us_sum":1,"buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0]}]')='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,
        '[{"operation":"lesson","method":"GET","status_class":"2xx","request_count":1.0,
           "elapsed_us_sum":1,"buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0]}]')='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,
        '[{"operation":"lesson","method":"GET","status_class":"2xx","request_count":9223372036854775808,
           "elapsed_us_sum":1,"buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0]}]')='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,
        '[{"operation":"lesson","method":"GET","status_class":"2xx","request_count":1,
           "elapsed_us_sum":-1,"buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0]}]')='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,
        '[{"operation":"lesson","method":"GET","status_class":"2xx","request_count":1,
           "elapsed_us_sum":1.5,"buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0]}]')='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,
        '[{"operation":"lesson","method":"GET","status_class":"2xx","request_count":1,
           "elapsed_us_sum":1.0,"buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0]}]')='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,
        '[{"operation":"lesson","method":"GET","status_class":"2xx","request_count":1,
           "elapsed_us_sum":9223372036854775808,"buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0]}]')='invalid';

    ASSERT telemetry.record_http_window(window_id,1000,2000,
        '[{"operation":"lesson","method":"GET","status_class":"2xx","request_count":1,
           "elapsed_us_sum":1,"buckets":{}}]')='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,
        '[{"operation":"lesson","method":"GET","status_class":"2xx","request_count":1,
           "elapsed_us_sum":1,"buckets":[1]}]')='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,
        '[{"operation":"lesson","method":"GET","status_class":"2xx","request_count":1,
           "elapsed_us_sum":1,"buckets":[-1,0,0,0,0,0,0,0,0,0,0,0,2]}]')='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,
        '[{"operation":"lesson","method":"GET","status_class":"2xx","request_count":1,
           "elapsed_us_sum":1,"buckets":[0.5,0,0,0,0,0,0,0,0,0,0,0,0.5]}]')='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,
        '[{"operation":"lesson","method":"GET","status_class":"2xx","request_count":1,
           "elapsed_us_sum":1,"buckets":[1.0,0,0,0,0,0,0,0,0,0,0,0,0]}]')='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,
        '[{"operation":"lesson","method":"GET","status_class":"2xx","request_count":1,
           "elapsed_us_sum":1,"buckets":[9223372036854775808,0,0,0,0,0,0,0,0,0,0,0,0]}]')='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,
        '[{"operation":"lesson","method":"GET","status_class":"2xx","request_count":2,
           "elapsed_us_sum":1,"buckets":[1,0,0,0,0,0,0,0,0,0,0,0,0]}]')='invalid';
    ASSERT telemetry.record_http_window(window_id,1000,2000,valid_series||(valid_series->0))='invalid';

    ASSERT telemetry.record_http_window(window_id,1000,2000,valid_series)='created';
    ASSERT telemetry.record_http_window(window_id,1000,2000,valid_series)='replayed';
    ASSERT telemetry.record_http_window(window_id,1000,2001,valid_series)='conflict';
    ASSERT telemetry.record_http_window(window_id,1000,2000,
        jsonb_set(valid_series,'{0,elapsed_us_sum}','47001'))='conflict';

    RESET ROLE;
    SELECT * INTO STRICT stored FROM telemetry.http_window WHERE http_window.window_id=fixture.window_id;
    ASSERT stored.started_at_ms=1000 AND stored.ended_at_ms=2000 AND stored.series=valid_series;
    ASSERT (SELECT count(*)=1 FROM telemetry.http_window WHERE http_window.window_id=fixture.window_id);
    SET LOCAL ROLE http_telemetry_writer_test;

    ASSERT NOT has_table_privilege('http_telemetry_writer_test','telemetry.http_window','SELECT,INSERT,UPDATE,DELETE');
    ASSERT NOT has_function_privilege('http_telemetry_writer_test','telemetry.purge_http_windows(integer)','EXECUTE');
    BEGIN
        INSERT INTO telemetry.http_window VALUES(gen_random_uuid(),1,2,valid_series);
        RAISE EXCEPTION 'restricted writer inserted directly';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    BEGIN
        PERFORM telemetry.purge_http_windows(1);
        RAISE EXCEPTION 'restricted writer purged telemetry';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
END
$test$;
RESET ROLE;

DO $test$
DECLARE
    now_ms bigint := floor(extract(epoch FROM clock_timestamp())*1000)::bigint;
    valid_series constant jsonb := '[{"operation":"other","method":"OTHER","status_class":"other",
      "request_count":1,"elapsed_us_sum":0,"buckets":[0,0,0,0,0,0,0,0,0,0,0,0,1]}]';
BEGIN
    INSERT INTO telemetry.http_window(window_id,started_at_ms,ended_at_ms,series)
    SELECT md5('http-retention-'||n::text)::uuid,
           now_ms-interval_ms-1000,now_ms-interval_ms,valid_series
    FROM generate_series(1,1002) AS n
    CROSS JOIN (VALUES (8::bigint*24*60*60*1000)) AS age(interval_ms);

    ASSERT telemetry.record_http_window('66000000-0066-4066-8066-000000000002',
        now_ms-6*24*60*60*1000,now_ms-6*24*60*60*1000+1000,valid_series)='created';
    ASSERT telemetry.purge_http_windows(NULL)=0;
    ASSERT telemetry.purge_http_windows(0)=0;
    ASSERT telemetry.purge_http_windows(5000)=1000;
    ASSERT telemetry.purge_http_windows(5000)=3;
    ASSERT telemetry.purge_http_windows(5000)=0;
    ASSERT NOT EXISTS(SELECT FROM telemetry.http_window
        WHERE window_id='66000000-0066-4066-8066-000000000001');
    ASSERT EXISTS(SELECT FROM telemetry.http_window
        WHERE window_id='66000000-0066-4066-8066-000000000002');
END
$test$;

ROLLBACK;
