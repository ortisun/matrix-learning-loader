BEGIN;

-- Summarize committed workload state without acquiring worker leases or returning payloads.
CREATE FUNCTION telemetry.worker_queue_backlog()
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
               ('laboratory_work'), ('laboratory_cleanup'), ('embedding_retry')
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

CREATE TABLE telemetry.worker_queue_sample (
    bucket_at timestamptz NOT NULL,
    observed_at timestamptz NOT NULL,
    workload text NOT NULL CHECK (workload IN (
        'source_verification', 'grounded_generation', 'examination_deadline',
        'laboratory_work', 'laboratory_cleanup', 'embedding_retry'
    )),
    ready_count bigint NOT NULL CHECK (ready_count >= 0),
    waiting_count bigint NOT NULL CHECK (waiting_count >= 0),
    in_flight_count bigint NOT NULL CHECK (in_flight_count >= 0),
    blocked_count bigint NOT NULL CHECK (blocked_count >= 0),
    oldest_ready_seconds bigint CHECK (
        oldest_ready_seconds IS NULL OR (ready_count > 0 AND oldest_ready_seconds >= 0)
    ),
    PRIMARY KEY (bucket_at, workload),
    CHECK (bucket_at = date_bin(interval '1 minute', observed_at, timestamptz '2000-01-01 00:00:00+00'))
);

-- One statement sees a single committed snapshot across all workload tables.
-- An overlapping collector can replay the same minute without overwriting the observation.
CREATE FUNCTION telemetry.capture_worker_queue_sample()
RETURNS integer
LANGUAGE sql VOLATILE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
    WITH stored AS (
        INSERT INTO telemetry.worker_queue_sample (
            bucket_at, observed_at, workload, ready_count, waiting_count,
            in_flight_count, blocked_count, oldest_ready_seconds
        )
        SELECT date_bin(interval '1 minute', live.observed_at, timestamptz '2000-01-01 00:00:00+00'),
               live.observed_at, live.workload, live.ready_count, live.waiting_count,
               live.in_flight_count, live.blocked_count, live.oldest_ready_seconds
        FROM telemetry.worker_queue_backlog() AS live
        ORDER BY live.workload
        ON CONFLICT (bucket_at, workload) DO NOTHING
        RETURNING 1
    )
    SELECT count(*)::integer FROM stored
$function$;

CREATE FUNCTION telemetry.purge_worker_queue_samples(p_limit integer)
RETURNS integer
LANGUAGE sql VOLATILE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
    WITH candidates AS (
        SELECT bucket_at, workload FROM telemetry.worker_queue_sample
        WHERE bucket_at < statement_timestamp() - interval '168 hours'
        ORDER BY bucket_at, workload
        FOR UPDATE SKIP LOCKED
        LIMIT greatest(0, least(coalesce(p_limit, 0), 1000))
    ), removed AS (
        DELETE FROM telemetry.worker_queue_sample AS stored
        USING candidates
        WHERE (stored.bucket_at, stored.workload) = (candidates.bucket_at, candidates.workload)
        RETURNING 1
    )
    SELECT count(*)::integer FROM removed
$function$;

REVOKE ALL ON telemetry.worker_queue_sample FROM PUBLIC;
REVOKE ALL ON FUNCTION telemetry.worker_queue_backlog() FROM PUBLIC;
REVOKE ALL ON FUNCTION telemetry.capture_worker_queue_sample() FROM PUBLIC;
REVOKE ALL ON FUNCTION telemetry.purge_worker_queue_samples(integer) FROM PUBLIC;

COMMIT;
