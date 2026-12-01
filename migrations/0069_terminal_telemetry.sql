BEGIN;

CREATE TABLE telemetry.terminal_window (
    window_id uuid PRIMARY KEY,
    started_at_ms bigint NOT NULL,
    ended_at_ms bigint NOT NULL,
    points jsonb NOT NULL,
    CONSTRAINT terminal_window_supported_time CHECK (
        started_at_ms >= 0
        AND ended_at_ms >= started_at_ms
        AND ended_at_ms <= 253402300799999
        AND ended_at_ms - started_at_ms <= 86400000
    )
);
CREATE INDEX terminal_window_ended_at_idx
    ON telemetry.terminal_window(ended_at_ms,window_id);
REVOKE ALL ON TABLE telemetry.terminal_window FROM PUBLIC;

CREATE FUNCTION telemetry.record_terminal_window(
    p_window_id uuid,
    p_started_at_ms bigint,
    p_ended_at_ms bigint,
    p_points jsonb
) RETURNS text
LANGUAGE plpgsql VOLATILE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    point_item jsonb;
    bucket_item jsonb;
    phase_name text;
    outcome_name text;
    label_key text;
    seen_labels jsonb := '{}'::jsonb;
    sample_count numeric;
    elapsed_us_sum numeric;
    bucket_count numeric;
    bucket_sum numeric;
    inserted_count integer;
    existing_started_at_ms bigint;
    existing_ended_at_ms bigint;
    existing_points jsonb;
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

    IF p_points IS NULL OR jsonb_typeof(p_points) IS DISTINCT FROM 'array' THEN
        RETURN 'invalid';
    END IF;
    IF octet_length(p_points::text) > 1048576
       OR jsonb_array_length(p_points) NOT BETWEEN 1 AND 112 THEN
        RETURN 'invalid';
    END IF;

    FOR point_item IN SELECT value FROM jsonb_array_elements(p_points) AS point(value)
    LOOP
        -- Keep the object gate separate so later key and numeric operations
        -- never receive a JSON scalar or null.
        IF jsonb_typeof(point_item) IS DISTINCT FROM 'object' THEN
            RETURN 'invalid';
        END IF;
        IF (SELECT count(*) FROM jsonb_object_keys(point_item)) <> 5
           OR NOT point_item ?& ARRAY[
               'phase','outcome','sample_count','elapsed_us_sum','buckets'
           ] THEN
            RETURN 'invalid';
        END IF;
        IF jsonb_typeof(point_item->'phase') IS DISTINCT FROM 'string'
           OR jsonb_typeof(point_item->'outcome') IS DISTINCT FROM 'string'
           OR jsonb_typeof(point_item->'sample_count') IS DISTINCT FROM 'number'
           OR jsonb_typeof(point_item->'elapsed_us_sum') IS DISTINCT FROM 'number'
           OR jsonb_typeof(point_item->'buckets') IS DISTINCT FROM 'array' THEN
            RETURN 'invalid';
        END IF;

        phase_name := point_item->>'phase';
        outcome_name := point_item->>'outcome';
        IF phase_name <> ALL(ARRAY[
               'gateway_upgrade','gateway_attach','gateway_transport','gateway_input',
               'gateway_output','broker_attach','broker_transport'
           ])
           OR outcome_name <> ALL(ARRAY[
               'accepted','attached','resumed','resumed_with_reset','restarted','denied',
               'invalid','capacity','unavailable','expired','service_error','disconnected',
               'shell_exited','shutdown','forwarded','detached'
           ]) THEN
            RETURN 'invalid';
        END IF;

        IF (point_item->>'sample_count') !~ '^[0-9]{1,19}$'
           OR (point_item->>'elapsed_us_sum') !~ '^[0-9]{1,19}$' THEN
            RETURN 'invalid';
        END IF;
        sample_count := (point_item->>'sample_count')::numeric;
        elapsed_us_sum := (point_item->>'elapsed_us_sum')::numeric;
        IF sample_count < 1
           OR sample_count > 9223372036854775807
           OR elapsed_us_sum < 0
           OR elapsed_us_sum > 9223372036854775807 THEN
            RETURN 'invalid';
        END IF;
        -- Twenty-one finite millisecond bounds plus the overflow bucket.
        IF jsonb_array_length(point_item->'buckets') <> 22 THEN
            RETURN 'invalid';
        END IF;

        bucket_sum := 0;
        FOR bucket_item IN
            SELECT value FROM jsonb_array_elements(point_item->'buckets') AS bucket(value)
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
        IF bucket_sum <> sample_count THEN
            RETURN 'invalid';
        END IF;

        label_key := phase_name||chr(31)||outcome_name;
        IF seen_labels ? label_key THEN
            RETURN 'invalid';
        END IF;
        seen_labels := seen_labels||jsonb_build_object(label_key,true);
    END LOOP;

    INSERT INTO telemetry.terminal_window(
        window_id,started_at_ms,ended_at_ms,points
    ) VALUES(p_window_id,p_started_at_ms,p_ended_at_ms,p_points)
    ON CONFLICT(window_id) DO NOTHING;
    GET DIAGNOSTICS inserted_count = ROW_COUNT;
    IF inserted_count = 1 THEN
        RETURN 'created';
    END IF;

    -- ON CONFLICT waits for a concurrent winner before continuing. A new
    -- statement snapshot then observes that committed historical payload.
    SELECT started_at_ms,ended_at_ms,points
    INTO existing_started_at_ms,existing_ended_at_ms,existing_points
    FROM telemetry.terminal_window
    WHERE window_id=p_window_id;
    IF NOT FOUND THEN
        RETURN 'conflict';
    END IF;
    IF existing_started_at_ms=p_started_at_ms
       AND existing_ended_at_ms=p_ended_at_ms
       AND existing_points=p_points THEN
        RETURN 'replayed';
    END IF;
    RETURN 'conflict';
END
$function$;

CREATE FUNCTION telemetry.purge_terminal_windows(p_limit integer)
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
        FROM telemetry.terminal_window
        WHERE ended_at_ms < cutoff_ms
        ORDER BY ended_at_ms,window_id
        FOR UPDATE SKIP LOCKED
        LIMIT bounded_limit
    )
    DELETE FROM telemetry.terminal_window AS stored
    USING candidates
    WHERE stored.window_id=candidates.window_id;
    GET DIAGNOSTICS deleted_count = ROW_COUNT;
    RETURN deleted_count;
END
$function$;

REVOKE ALL ON FUNCTION telemetry.record_terminal_window(uuid,bigint,bigint,jsonb)
    FROM PUBLIC;
REVOKE ALL ON FUNCTION telemetry.purge_terminal_windows(integer)
    FROM PUBLIC;

COMMIT;
