BEGIN;

-- Cover the two queues added after the first telemetry release: runtime
-- qualification of studio drafts and model-proposed laboratory drafts.
-- CREATE OR REPLACE keeps the reader, sampler and worker grants. A window can
-- now carry one point per workload and outcome: 8 x 5 = 40.

ALTER TABLE telemetry.worker_queue_sample
 DROP CONSTRAINT worker_queue_sample_workload_check,
 ADD CONSTRAINT worker_queue_sample_workload_check CHECK (workload IN (
  'source_verification', 'grounded_generation', 'examination_deadline',
  'laboratory_work', 'laboratory_cleanup', 'embedding_retry',
  'scenario_qualification', 'laboratory_generation'
 ));

CREATE OR REPLACE FUNCTION telemetry.worker_queue_backlog()
RETURNS TABLE (
    observed_at timestamptz,
    workload text,
    ready_count bigint,
    waiting_count bigint,
    in_flight_count bigint,
    blocked_count bigint,
    oldest_ready_seconds bigint
)
LANGUAGE sql STABLE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
    WITH observation AS (
        SELECT statement_timestamp() AS sampled_at
    ), workloads(workload) AS (
        VALUES ('source_verification'), ('grounded_generation'), ('examination_deadline'),
               ('laboratory_work'), ('laboratory_cleanup'), ('embedding_retry'),
               ('scenario_qualification'), ('laboratory_generation')
    ), candidates(workload, eligible_at, state) AS (
        SELECT 'source_verification', job.due_at,
               CASE
                   WHEN job.lease IS NOT NULL AND job.due_at > sample.sampled_at THEN 'in_flight'
                   WHEN job.attempts >= 5 THEN 'blocked'
                   WHEN job.due_at > sample.sampled_at THEN 'waiting'
                   ELSE 'ready'
               END
        FROM sources.verification AS job
        CROSS JOIN observation AS sample

        UNION ALL

        SELECT 'grounded_generation', coalesce(job.lease_expires_at, job.created_at),
               CASE
                   WHEN job.expires_at <= sample.sampled_at THEN 'blocked'
                   WHEN job.state = 'leased' AND job.lease_expires_at > sample.sampled_at THEN 'in_flight'
                   WHEN job.attempts >= 2 OR job.expires_at <= sample.sampled_at + interval '35 seconds'
                       THEN 'blocked'
                   ELSE 'ready'
               END
        FROM retrieval.generation_job AS job
        CROSS JOIN observation AS sample
        WHERE job.state IN ('queued', 'leased')

        UNION ALL

        SELECT 'examination_deadline', greatest(attempt.deadline_at, attempt.deadline_finalization_next_try),
               CASE
                   WHEN attempt.deadline_finalization_status = 'quarantined' THEN 'blocked'
                   WHEN attempt.deadline_finalization_next_try > sample.sampled_at THEN 'waiting'
                   ELSE 'ready'
               END
        FROM examination.attempt AS attempt
        CROSS JOIN observation AS sample
        WHERE attempt.state = 'active' AND attempt.deadline_at <= sample.sampled_at

        UNION ALL

        SELECT CASE
                   WHEN attempt.state IN ('completed', 'failed', 'expired')
                     OR (attempt.state <> 'assessing' AND attempt.expires_at <= sample.sampled_at)
                       THEN 'laboratory_cleanup'
                   ELSE 'laboratory_work'
               END,
               eligible.at,
               CASE WHEN eligible.at > sample.sampled_at THEN 'waiting' ELSE 'ready' END
        FROM simulation.attempt AS attempt
        CROSS JOIN observation AS sample
        CROSS JOIN LATERAL (
            SELECT greatest(attempt.next_try, CASE attempt.state
                WHEN 'ready' THEN attempt.expires_at
                WHEN 'capturing' THEN least(coalesce(attempt.terminal_io_until, '-infinity'), attempt.expires_at)
                ELSE '-infinity'::timestamptz
            END) AS at
        ) AS eligible
        WHERE (attempt.cleaned_at IS NULL OR attempt.state = 'assessing')
          AND (attempt.state <> 'ready' OR attempt.expires_at <= sample.sampled_at)

        UNION ALL

        SELECT 'embedding_retry', retry.next_attempt_at,
               CASE WHEN retry.next_attempt_at > sample.sampled_at THEN 'waiting' ELSE 'ready' END
        FROM retrieval.lesson_embedding_retry AS retry
        JOIN content.published_lesson AS lesson USING (edition_id, revision)
        CROSS JOIN observation AS sample
        WHERE retry.input_hash = retrieval.lesson_embedding_input_hash(lesson.title, lesson.body)
          AND NOT EXISTS (
              SELECT FROM retrieval.lesson_embedding AS stored
              WHERE (stored.model_id, stored.edition_id, stored.revision, stored.input_hash) =
                    (retry.model_id, retry.edition_id, retry.revision, retry.input_hash)
          )

        UNION ALL

        -- Studio drafts waiting for the trusted container test.
        SELECT 'scenario_qualification',
               CASE WHEN job.state = 'running' THEN job.lease_expires_at ELSE job.next_try_at END,
               CASE
                   WHEN job.state = 'running' AND job.lease_expires_at > sample.sampled_at THEN 'in_flight'
                   WHEN job.next_try_at > sample.sampled_at THEN 'waiting'
                   ELSE 'ready'
               END
        FROM simulation.browser_scenario_qualification_job AS job
        CROSS JOIN observation AS sample
        WHERE job.state IN ('queued', 'retry', 'running')

        UNION ALL

        -- Model-proposed laboratory drafts. Expired requests are blocked until
        -- the next claim records their failure.
        SELECT 'laboratory_generation', coalesce(job.lease_expires_at, job.created_at),
               CASE
                   WHEN job.expires_at <= sample.sampled_at OR job.attempts >= 2 THEN 'blocked'
                   WHEN job.state = 'leased' AND job.lease_expires_at > sample.sampled_at THEN 'in_flight'
                   ELSE 'ready'
               END
        FROM simulation.scenario_generation_job AS job
        CROSS JOIN observation AS sample
        WHERE job.state IN ('queued', 'leased')
    )
    SELECT sample.sampled_at, known.workload,
           count(*) FILTER (WHERE item.state = 'ready'),
           count(*) FILTER (WHERE item.state = 'waiting'),
           count(*) FILTER (WHERE item.state = 'in_flight'),
           count(*) FILTER (WHERE item.state = 'blocked'),
           floor(extract(epoch FROM sample.sampled_at - min(item.eligible_at)
               FILTER (WHERE item.state = 'ready' AND isfinite(item.eligible_at))))::bigint
    FROM workloads AS known
    CROSS JOIN observation AS sample
    LEFT JOIN candidates AS item ON item.workload = known.workload
    GROUP BY sample.sampled_at, known.workload
$function$;

CREATE OR REPLACE FUNCTION telemetry.record_worker_execution_window(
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
    workload_name text;
    outcome_name text;
    label_key text;
    seen_labels jsonb := '{}'::jsonb;
    run_count numeric;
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
       OR jsonb_array_length(p_points) NOT BETWEEN 1 AND 40 THEN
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
               'workload','outcome','run_count','elapsed_us_sum','buckets'
           ] THEN
            RETURN 'invalid';
        END IF;
        IF jsonb_typeof(point_item->'workload') IS DISTINCT FROM 'string'
           OR jsonb_typeof(point_item->'outcome') IS DISTINCT FROM 'string'
           OR jsonb_typeof(point_item->'run_count') IS DISTINCT FROM 'number'
           OR jsonb_typeof(point_item->'elapsed_us_sum') IS DISTINCT FROM 'number'
           OR jsonb_typeof(point_item->'buckets') IS DISTINCT FROM 'array' THEN
            RETURN 'invalid';
        END IF;

        workload_name := point_item->>'workload';
        outcome_name := point_item->>'outcome';
        IF workload_name <> ALL(ARRAY[
               'source_verification','grounded_generation','examination_deadline',
               'laboratory_work','laboratory_cleanup','embedding_projection',
               'scenario_qualification','laboratory_generation'
           ])
           OR outcome_name <> ALL(ARRAY[
               'succeeded','deferred','failed','lost','error'
           ]) THEN
            RETURN 'invalid';
        END IF;

        IF (point_item->>'run_count') !~ '^[0-9]{1,19}$'
           OR (point_item->>'elapsed_us_sum') !~ '^[0-9]{1,19}$' THEN
            RETURN 'invalid';
        END IF;
        run_count := (point_item->>'run_count')::numeric;
        elapsed_us_sum := (point_item->>'elapsed_us_sum')::numeric;
        IF run_count < 1
           OR run_count > 9223372036854775807
           OR elapsed_us_sum < 0
           OR elapsed_us_sum > 9223372036854775807 THEN
            RETURN 'invalid';
        END IF;
        -- Sixteen finite millisecond bounds plus the overflow bucket.
        IF jsonb_array_length(point_item->'buckets') <> 17 THEN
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
        IF bucket_sum <> run_count THEN
            RETURN 'invalid';
        END IF;

        label_key := workload_name||chr(31)||outcome_name;
        IF seen_labels ? label_key THEN
            RETURN 'invalid';
        END IF;
        seen_labels := seen_labels||jsonb_build_object(label_key,true);
    END LOOP;

    INSERT INTO telemetry.worker_execution_window(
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
    FROM telemetry.worker_execution_window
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

COMMIT;
