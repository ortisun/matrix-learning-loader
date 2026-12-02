BEGIN;

-- Active study time per learner, lesson and UTC day. The lesson identity spans
-- revisions and languages so the total follows the topic, not one edition.
CREATE TABLE workspace.study_time (
    tenant_id uuid NOT NULL,
    learner_id uuid NOT NULL,
    program_id text NOT NULL,
    curriculum_version text NOT NULL,
    lesson_id text NOT NULL,
    objective_id text NOT NULL,
    study_day date NOT NULL,
    seconds integer NOT NULL DEFAULT 0 CHECK (seconds BETWEEN 0 AND 86400),
    last_beat_at timestamptz NOT NULL,
    PRIMARY KEY (tenant_id, learner_id, program_id, curriculum_version, lesson_id, study_day),
    FOREIGN KEY (tenant_id, learner_id) REFERENCES identity.membership(tenant_id, user_id) ON DELETE CASCADE
);
CREATE INDEX study_time_objective
    ON workspace.study_time(tenant_id, learner_id, program_id, curriculum_version, objective_id);

CREATE FUNCTION workspace.study_time_summary(
    tenant uuid, learner uuid, program text, curriculum text, lesson text, objective text
)
RETURNS jsonb LANGUAGE sql STABLE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
    SELECT jsonb_build_object(
        'lesson_seconds', coalesce(sum(spent.seconds) FILTER (WHERE spent.lesson_id=lesson), 0),
        'topic_seconds', coalesce(sum(spent.seconds) FILTER (WHERE spent.objective_id=objective), 0),
        'today_seconds', coalesce((SELECT sum(today.seconds) FROM workspace.study_time AS today
            WHERE (today.tenant_id, today.learner_id)=(tenant, learner)
              AND today.study_day=(clock_timestamp() AT TIME ZONE 'UTC')::date), 0)
    )
    FROM workspace.study_time AS spent
    WHERE (spent.tenant_id, spent.learner_id)=(tenant, learner)
      AND spent.program_id=program AND spent.curriculum_version=curriculum
$function$;

-- Record one heartbeat and return the totals. A beat adds at most 30 seconds
-- and never more than the real time elapsed since the previous beat, so a
-- client cannot inflate the counter by sending faster or larger beats.
CREATE FUNCTION workspace.record_study_time(session_token text, requested_edition uuid, reported integer)
RETURNS jsonb LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; lesson record; previous timestamptz; increment integer;
    now_at timestamptz:=clock_timestamp(); today date:=(clock_timestamp() AT TIME ZONE 'UTC')::date;
BEGIN
    SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token, true);
    IF authority.status<>'authorized' THEN
        RETURN jsonb_build_object('status', authority.status);
    END IF;
    IF reported IS NULL OR reported<0 THEN RETURN jsonb_build_object('status','invalid'); END IF;
    SELECT edition.program_id, edition.curriculum_version, edition.lesson_id, edition.objective_id INTO lesson
    FROM content.approved_edition AS edition WHERE edition.edition_id=requested_edition;
    IF NOT FOUND THEN RETURN jsonb_build_object('status','not_found'); END IF;
    -- Two tabs must not both claim the same elapsed time.
    PERFORM pg_advisory_xact_lock(hashtextextended(authority.tenant_id::text||authority.learner_id::text,93));
    now_at:=clock_timestamp();
    SELECT max(spent.last_beat_at) INTO previous FROM workspace.study_time AS spent
    WHERE (spent.tenant_id, spent.learner_id)=(authority.tenant_id, authority.learner_id);
    increment:=least(reported, 30);
    IF previous IS NOT NULL THEN
        increment:=least(increment, greatest(0, floor(extract(epoch FROM now_at-previous)))::integer);
    END IF;
    INSERT INTO workspace.study_time AS spent(tenant_id,learner_id,program_id,curriculum_version,lesson_id,
        objective_id,study_day,seconds,last_beat_at)
    VALUES(authority.tenant_id,authority.learner_id,lesson.program_id,lesson.curriculum_version,lesson.lesson_id,
        lesson.objective_id,today,increment,now_at)
    ON CONFLICT (tenant_id,learner_id,program_id,curriculum_version,lesson_id,study_day) DO UPDATE
    SET seconds=least(86400, spent.seconds+excluded.seconds), last_beat_at=excluded.last_beat_at;
    RETURN jsonb_build_object('status','recorded','added',increment)
        || workspace.study_time_summary(authority.tenant_id,authority.learner_id,lesson.program_id,
            lesson.curriculum_version,lesson.lesson_id,lesson.objective_id);
END
$function$;

CREATE FUNCTION workspace.read_study_time(session_token text, requested_edition uuid)
RETURNS jsonb LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE principal record; lesson record;
BEGIN
    SELECT session.tenant_id, session.user_id INTO principal FROM identity.session AS session
    WHERE session_token ~ '^[0-9a-f]{64}$' AND session.token_hash=public.digest(session_token,'sha256')
      AND session.revoked_at IS NULL AND session.expires_at>clock_timestamp();
    IF NOT FOUND THEN RETURN NULL; END IF;
    SELECT edition.program_id, edition.curriculum_version, edition.lesson_id, edition.objective_id INTO lesson
    FROM content.approved_edition AS edition WHERE edition.edition_id=requested_edition;
    IF NOT FOUND THEN RETURN NULL; END IF;
    RETURN workspace.study_time_summary(principal.tenant_id,principal.user_id,lesson.program_id,
        lesson.curriculum_version,lesson.lesson_id,lesson.objective_id);
END
$function$;

REVOKE ALL ON workspace.study_time FROM PUBLIC;
REVOKE ALL ON FUNCTION workspace.study_time_summary(uuid,uuid,text,text,text,text),
    workspace.record_study_time(text,uuid,integer),
    workspace.read_study_time(text,uuid) FROM PUBLIC;

COMMIT;
