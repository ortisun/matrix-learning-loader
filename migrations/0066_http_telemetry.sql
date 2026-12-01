BEGIN;

CREATE SCHEMA telemetry;
REVOKE ALL ON SCHEMA telemetry FROM PUBLIC;

CREATE TABLE telemetry.http_window (
    window_id uuid PRIMARY KEY,
    started_at_ms bigint NOT NULL,
    ended_at_ms bigint NOT NULL,
    series jsonb NOT NULL,
    CONSTRAINT http_window_supported_time CHECK (
        started_at_ms >= 0
        AND ended_at_ms >= started_at_ms
        AND ended_at_ms <= 253402300799999
        AND ended_at_ms - started_at_ms <= 86400000
    )
);
CREATE INDEX http_window_ended_at_idx
    ON telemetry.http_window(ended_at_ms,window_id);
REVOKE ALL ON TABLE telemetry.http_window FROM PUBLIC;

CREATE FUNCTION telemetry.record_http_window(
    p_window_id uuid,
    p_started_at_ms bigint,
    p_ended_at_ms bigint,
    p_series jsonb
) RETURNS text
LANGUAGE plpgsql VOLATILE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    series_item jsonb;
    bucket_item jsonb;
    operation_name text;
    method_name text;
    status_name text;
    label_key text;
    seen_labels jsonb := '{}'::jsonb;
    request_count numeric;
    elapsed_us_sum numeric;
    bucket_count numeric;
    bucket_sum numeric;
    inserted_count integer;
    existing_started_at_ms bigint;
    existing_ended_at_ms bigint;
    existing_series jsonb;
BEGIN
    IF p_window_id IS NULL
       OR p_started_at_ms IS NULL
       OR p_ended_at_ms IS NULL THEN
        RETURN 'invalid';
    END IF;
    IF p_started_at_ms < 0
       OR p_ended_at_ms < p_started_at_ms
       OR p_ended_at_ms > 253402300799999 THEN
        RETURN 'invalid';
    END IF;
    IF p_ended_at_ms - p_started_at_ms > 86400000 THEN
        RETURN 'invalid';
    END IF;

    IF p_series IS NULL OR jsonb_typeof(p_series) IS DISTINCT FROM 'array' THEN
        RETURN 'invalid';
    END IF;
    IF octet_length(p_series::text) > 1048576
       OR jsonb_array_length(p_series) NOT BETWEEN 1 AND 576 THEN
        RETURN 'invalid';
    END IF;

    FOR series_item IN SELECT value FROM jsonb_array_elements(p_series) AS item(value)
    LOOP
        -- Keep the object gate separate: later key and numeric operations must
        -- never see a JSON scalar or null.
        IF jsonb_typeof(series_item) IS DISTINCT FROM 'object' THEN
            RETURN 'invalid';
        END IF;
        IF (SELECT count(*) FROM jsonb_object_keys(series_item)) <> 6
           OR NOT series_item ?& ARRAY[
             'operation','method','status_class','request_count','elapsed_us_sum','buckets'
           ] THEN
            RETURN 'invalid';
        END IF;
        IF jsonb_typeof(series_item->'operation') IS DISTINCT FROM 'string'
           OR jsonb_typeof(series_item->'method') IS DISTINCT FROM 'string'
           OR jsonb_typeof(series_item->'status_class') IS DISTINCT FROM 'string'
           OR jsonb_typeof(series_item->'request_count') IS DISTINCT FROM 'number'
           OR jsonb_typeof(series_item->'elapsed_us_sum') IS DISTINCT FROM 'number'
           OR jsonb_typeof(series_item->'buckets') IS DISTINCT FROM 'array' THEN
            RETURN 'invalid';
        END IF;

        operation_name := series_item->>'operation';
        method_name := series_item->>'method';
        status_name := series_item->>'status_class';
        IF operation_name <> ALL(ARRAY[
             'catalog','lesson','assessment','examination','laboratory','library',
             'study','workspace','authoring','account','other','unmatched'
           ])
           OR method_name <> ALL(ARRAY[
             'GET','HEAD','POST','PUT','PATCH','DELETE','OPTIONS','OTHER'
           ])
           OR status_name <> ALL(ARRAY['1xx','2xx','3xx','4xx','5xx','other']) THEN
            RETURN 'invalid';
        END IF;

        IF (series_item->>'request_count') !~ '^[0-9]{1,19}$'
           OR (series_item->>'elapsed_us_sum') !~ '^[0-9]{1,19}$' THEN
            RETURN 'invalid';
        END IF;
        request_count := (series_item->>'request_count')::numeric;
        elapsed_us_sum := (series_item->>'elapsed_us_sum')::numeric;
        IF request_count < 1
           OR request_count > 9223372036854775807
           OR elapsed_us_sum < 0
           OR elapsed_us_sum > 9223372036854775807 THEN
            RETURN 'invalid';
        END IF;
        IF jsonb_array_length(series_item->'buckets') <> 13 THEN
            RETURN 'invalid';
        END IF;

        bucket_sum := 0;
        FOR bucket_item IN
            SELECT value FROM jsonb_array_elements(series_item->'buckets') AS bucket(value)
        LOOP
            IF jsonb_typeof(bucket_item) IS DISTINCT FROM 'number' THEN
                RETURN 'invalid';
            END IF;
            IF (bucket_item #>> '{}') !~ '^[0-9]{1,19}$' THEN
                RETURN 'invalid';
            END IF;
            bucket_count := (bucket_item #>> '{}')::numeric;
            IF bucket_count < 0
               OR bucket_count > 9223372036854775807 THEN
                RETURN 'invalid';
            END IF;
            bucket_sum := bucket_sum + bucket_count;
        END LOOP;
        IF bucket_sum <> request_count THEN
            RETURN 'invalid';
        END IF;

        label_key := operation_name||chr(31)||method_name||chr(31)||status_name;
        IF seen_labels ? label_key THEN
            RETURN 'invalid';
        END IF;
        seen_labels := seen_labels||jsonb_build_object(label_key,true);
    END LOOP;

    INSERT INTO telemetry.http_window(window_id,started_at_ms,ended_at_ms,series)
    VALUES(p_window_id,p_started_at_ms,p_ended_at_ms,p_series)
    ON CONFLICT(window_id) DO NOTHING;
    GET DIAGNOSTICS inserted_count = ROW_COUNT;
    IF inserted_count = 1 THEN
        RETURN 'created';
    END IF;

    -- ON CONFLICT waits for a concurrent winner before continuing. A new
    -- statement snapshot then observes that committed historical payload.
    SELECT started_at_ms,ended_at_ms,series
    INTO existing_started_at_ms,existing_ended_at_ms,existing_series
    FROM telemetry.http_window
    WHERE window_id=p_window_id;
    IF NOT FOUND THEN
        RETURN 'conflict';
    END IF;
    IF existing_started_at_ms=p_started_at_ms
       AND existing_ended_at_ms=p_ended_at_ms
       AND existing_series=p_series THEN
        RETURN 'replayed';
    END IF;
    RETURN 'conflict';
END
$function$;

CREATE FUNCTION telemetry.purge_http_windows(p_limit integer)
RETURNS integer
LANGUAGE plpgsql VOLATILE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    bounded_limit integer;
    cutoff_ms bigint;
    deleted_count integer;
BEGIN
    IF p_limit IS NULL OR p_limit <= 0 THEN
        RETURN 0;
    END IF;
    bounded_limit := least(p_limit,1000);
    cutoff_ms := floor(extract(epoch FROM clock_timestamp()-interval '7 days')*1000)::bigint;

    WITH candidates AS (
        SELECT window_id
        FROM telemetry.http_window
        WHERE ended_at_ms < cutoff_ms
        ORDER BY ended_at_ms,window_id
        FOR UPDATE SKIP LOCKED
        LIMIT bounded_limit
    )
    DELETE FROM telemetry.http_window AS stored
    USING candidates
    WHERE stored.window_id=candidates.window_id;
    GET DIAGNOSTICS deleted_count = ROW_COUNT;
    RETURN deleted_count;
END
$function$;

REVOKE ALL ON FUNCTION telemetry.record_http_window(uuid,bigint,bigint,jsonb) FROM PUBLIC;
REVOKE ALL ON FUNCTION telemetry.purge_http_windows(integer) FROM PUBLIC;

COMMIT;
