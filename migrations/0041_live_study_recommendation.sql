BEGIN;

-- Read and generation use one ranking rule. The caller has already bound
-- the exact session membership, including the scope of practical evidence.
CREATE FUNCTION study_planner.recommend_activity(
    owner_tenant uuid, owner_learner uuid, study_program text, study_version text, study_locale text
)
RETURNS TABLE(edition_id uuid,title text,locale text,objective_id text,
              reason text,source_id uuid,source_locale text)
LANGUAGE sql STABLE SET search_path=pg_catalog,pg_temp AS $function$
    WITH lessons AS MATERIALIZED (
        SELECT lesson.edition_id,lesson.title,lesson.locale,lesson.objective_id,
               lesson.lesson_id,lesson.revision
        FROM content.published_lesson lesson
        WHERE lesson.program_id=study_program AND lesson.curriculum_version=study_version
    ),theory_outcome AS (
        SELECT attempt.id,attempt.objective_id,attempt.locale,response.responded_at AS happened,
               response.result,
               row_number() OVER (
                   PARTITION BY attempt.objective_id,attempt.item_id,attempt.revision,attempt.locale
                   ORDER BY response.responded_at DESC,attempt.id DESC
               ) AS outcome_rank
        FROM assessment.attempt attempt
        JOIN assessment.response response ON response.attempt_id=attempt.id
        WHERE attempt.tenant_id=owner_tenant AND attempt.learner_id=owner_learner
          AND attempt.program_id=study_program AND attempt.curriculum_version=study_version
    ),lab_outcome AS (
        SELECT evidence.attempt_id AS id,evidence.objective_id,source_lesson.locale,
               evidence.sealed_at AS happened,evidence.result,
               row_number() OVER (
                   PARTITION BY evidence.scenario_id,evidence.scenario_fingerprint,evidence.evaluator
                   ORDER BY evidence.sealed_at DESC,evidence.attempt_id DESC
               ) AS outcome_rank
        FROM simulation.my_practical_evidence evidence
        JOIN content.lesson source_lesson ON source_lesson.edition_id=evidence.edition_id
        WHERE evidence.program_id=study_program AND evidence.curriculum_version=study_version
          AND evidence.scenario_fingerprint IS NOT NULL AND evidence.evaluator IS NOT NULL
          AND owner_tenant=nullif(current_setting('learning.tenant',true),'')::uuid
          AND owner_learner=nullif(current_setting('learning.user',true),'')::uuid
    ),outcome AS (
        SELECT theory.*,'practice'::text AS reason,0 AS kind_order FROM theory_outcome theory
        UNION ALL
        SELECT lab.*,'lab'::text AS reason,1 AS kind_order FROM lab_outcome lab
    ),miss AS (
        SELECT candidate.id,candidate.locale,candidate.happened,candidate.reason,candidate.kind_order,
               lesson.edition_id,lesson.title,lesson.locale AS lesson_locale,lesson.objective_id
        FROM outcome candidate
        CROSS JOIN LATERAL (
            SELECT *
            FROM lessons lesson
            WHERE lesson.objective_id=candidate.objective_id
            ORDER BY (lesson.locale=study_locale) DESC,lesson.lesson_id COLLATE "C",lesson.revision DESC
            LIMIT 1
        ) lesson
        WHERE candidate.outcome_rank=1
          AND analytics.safe_u32(candidate.result->'score') IS NOT NULL
          AND analytics.safe_u32(candidate.result->'maximum')>0
          AND analytics.safe_u32(candidate.result->'score')<analytics.safe_u32(candidate.result->'maximum')
        ORDER BY candidate.happened DESC,candidate.kind_order,candidate.id
        LIMIT 1
    ),fallback AS (
        SELECT * FROM lessons lesson
        WHERE NOT EXISTS(SELECT FROM miss)
        ORDER BY (lesson.locale=study_locale) DESC,lesson.objective_id COLLATE "C",
                 lesson.lesson_id COLLATE "C",lesson.revision DESC
        LIMIT 1
    )
    SELECT miss.edition_id,miss.title,miss.lesson_locale,miss.objective_id,miss.reason,miss.id,miss.locale
    FROM miss
    UNION ALL
    SELECT fallback.edition_id,fallback.title,fallback.locale,fallback.objective_id,'continue',NULL,NULL
    FROM fallback
$function$;

REVOKE ALL ON FUNCTION study_planner.recommend_activity(uuid,uuid,text,text,text) FROM PUBLIC;

CREATE OR REPLACE FUNCTION study_planner.read_daily_plan(session_token text,requested_locale text)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
    authority record;calendar record;as_of timestamptz;options jsonb;week_json jsonb;
    preference_json jsonb;plan_json jsonb;selected_preference record;selected_plan record;
    assigned bigint;completed bigint;current_activity record;
    activity_available boolean;activity_refreshed boolean;
BEGIN
    SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,false);
    IF authority.status<>'authorized' THEN
        RAISE EXCEPTION 'study plan access is not authorized' USING ERRCODE='42501';
    END IF;
    IF requested_locale IS NULL OR requested_locale NOT IN ('en-US','pt-BR') THEN
        RAISE EXCEPTION 'invalid study plan locale' USING ERRCODE='22023';
    END IF;
    PERFORM pg_advisory_xact_lock_shared(hashtextextended(
        authority.tenant_id::text||':'||authority.learner_id::text,36));
    IF authority.expires_at<=clock_timestamp() THEN
        RAISE EXCEPTION 'study plan access is not authorized' USING ERRCODE='42501';
    END IF;
    as_of:=clock_timestamp();
    SELECT * INTO STRICT calendar
    FROM study_planner.calendar_snapshot(authority.tenant_id,authority.learner_id,as_of);

    SELECT coalesce(jsonb_agg(jsonb_build_object(
        'program_id',scope.public_id,'version',scope.curriculum_version,'title',scope.name)
        ORDER BY scope.name COLLATE "C",scope.curriculum_version COLLATE "C",scope.public_id),'[]'::jsonb)
    INTO options
    FROM (
        SELECT DISTINCT program.public_id,lesson.curriculum_version,program.name
        FROM content.published_lesson lesson
        JOIN catalog.program program ON program.program_id=lesson.program_id
        WHERE program.listed
    ) scope;

    IF calendar.availability IS NULL THEN
        week_json:='[]'::jsonb;
    ELSE
        SELECT jsonb_agg(jsonb_build_object(
            'date',to_char(day_value,'YYYY-MM-DD'),
            'weekday',extract(isodow FROM day_value)::integer,
            'minutes',calendar.availability[extract(isodow FROM day_value)::integer],
            'is_today',day_value=calendar.local_date)
            ORDER BY day_offset)
        INTO week_json
        FROM generate_series(0,6) AS offset_value(day_offset)
        CROSS JOIN LATERAL (
            SELECT calendar.local_date
                   -(extract(isodow FROM calendar.local_date)::integer-1)
                   +day_offset::integer AS day_value
        ) day;
    END IF;

    SELECT preference.*,program.public_id INTO selected_preference
    FROM study_planner.preference preference
    JOIN catalog.program program ON program.program_id=preference.program_id
    WHERE preference.tenant_id=authority.tenant_id
      AND preference.learner_id=authority.learner_id;
    IF FOUND THEN
        preference_json:=jsonb_build_object(
            'scope',selected_preference.public_id::text||':'||selected_preference.curriculum_version,
            'minutes',selected_preference.daily_minutes,
            'target_date',CASE WHEN selected_preference.target_date IS NULL THEN NULL
                ELSE to_char(selected_preference.target_date,'YYYY-MM-DD') END,
            'revision',selected_preference.revision);

        SELECT plan.*,request.requested_locale AS recommendation_locale
        INTO selected_plan
        FROM study_planner.day_plan plan
        JOIN study_planner.day_plan_request request ON request.plan_id=plan.id
        WHERE plan.tenant_id=authority.tenant_id AND plan.learner_id=authority.learner_id
          AND plan.study_date=calendar.local_date
          AND plan.revision=selected_preference.revision
          AND plan.calendar_revision=calendar.revision;
        IF FOUND THEN
            SELECT count(*),count(reviewed.card_id)
            INTO assigned,completed
            FROM study_planner.day_review planned
            LEFT JOIN memory.review reviewed
              ON reviewed.card_id=planned.card_id AND reviewed.sequence=planned.sequence
            WHERE planned.plan_id=selected_plan.id;
            SELECT * INTO current_activity
            FROM study_planner.recommend_activity(authority.tenant_id,authority.learner_id,
                selected_plan.program_id,selected_plan.curriculum_version,selected_plan.recommendation_locale);
            activity_available:=FOUND;
            activity_refreshed:=activity_available AND (
                current_activity.edition_id,current_activity.reason,current_activity.source_id
            ) IS DISTINCT FROM (
                selected_plan.activity_edition,selected_plan.activity_reason,selected_plan.activity_source
            );
            plan_json:=jsonb_build_object(
                'id',selected_plan.id,
                'date',to_char(selected_plan.study_date,'YYYY-MM-DD'),
                'minutes',selected_plan.daily_minutes,
                'review_minutes',assigned*2,
                'assigned',assigned,
                'completed',completed,
                'activity_refreshed',activity_refreshed,
                'activity',jsonb_build_object(
                    'edition',coalesce(current_activity.edition_id,selected_plan.activity_edition),
                    'locale',coalesce(current_activity.locale,selected_plan.activity_locale),
                    'title',coalesce(current_activity.title,selected_plan.activity_title),
                    'minutes',selected_plan.activity_minutes,
                    'reason',coalesce(current_activity.reason,selected_plan.activity_reason),
                    'objective',coalesce(current_activity.objective_id,selected_plan.activity_objective),
                    'source_id',CASE WHEN activity_available THEN current_activity.source_id
                        ELSE selected_plan.activity_source END,
                    'source_locale',CASE WHEN activity_available THEN current_activity.source_locale
                        ELSE selected_plan.activity_source_locale END,
                    'available',activity_available));
        END IF;
    END IF;

    IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
        SELECT FROM identity.session session
        WHERE session.token_hash=public.digest(session_token,'sha256')
          AND session.tenant_id=authority.tenant_id AND session.user_id=authority.learner_id
          AND session.expires_at>clock_timestamp() AND session.revoked_at IS NULL
    ) THEN
        RAISE EXCEPTION 'study plan access is not authorized' USING ERRCODE='42501';
    END IF;
    IF (clock_timestamp() AT TIME ZONE calendar.time_zone)::date<>calendar.local_date THEN
        RAISE EXCEPTION 'local study date changed during planner read' USING ERRCODE='40001';
    END IF;
    RETURN jsonb_build_object(
        'today',to_char(calendar.local_date,'YYYY-MM-DD'),
        'calendar',jsonb_build_object(
            'revision',calendar.revision,
            'time_zone',calendar.time_zone,
            'available_minutes',calendar.available_minutes,
            'week',week_json),
        'options',options,
        'preferences',preference_json,
        'plan',plan_json);
END
$function$;

CREATE OR REPLACE FUNCTION study_planner.save_calendar_plan(
    session_token text,public_program uuid,version text,daily_minutes integer,
    target_date text,expected_revision integer,request_id uuid,review_limit integer,
    activity_minutes integer,requested_locale text,expected_calendar_revision integer
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
    authority record;calendar record;final_calendar record;as_of timestamptz;parsed_target date;
    internal_program text;existing_preference record;existing_request record;selected_activity record;
    new_revision integer;completed_before bigint;assignment_snapshot jsonb;inserted_plan uuid;
BEGIN
    SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,true);
    IF authority.status='unauthenticated' THEN RETURN 'unauthenticated';
    ELSIF authority.status='restricted' THEN RETURN 'restricted';END IF;
    IF public_program IS NULL OR version IS NULL OR btrim(version)='' OR daily_minutes IS NULL
       OR daily_minutes NOT BETWEEN 10 AND 180 OR expected_revision IS NULL OR expected_revision<0
       OR request_id IS NULL OR review_limit IS NULL OR review_limit NOT BETWEEN 0 AND 90
       OR activity_minutes IS NULL OR activity_minutes NOT BETWEEN 1 AND 180
       OR activity_minutes+review_limit*2>daily_minutes
       OR requested_locale IS NULL OR requested_locale NOT IN ('en-US','pt-BR')
       OR expected_calendar_revision IS NULL OR expected_calendar_revision<0 THEN
        RETURN 'invalid';
    END IF;
    IF target_date IS NULL OR target_date='' THEN
        parsed_target:=NULL;
    ELSIF target_date!~'^[0-9]{4}-[0-9]{2}-[0-9]{2}$' THEN
        RETURN 'invalid';
    ELSE
        BEGIN
            parsed_target:=target_date::date;
        EXCEPTION WHEN datetime_field_overflow OR invalid_datetime_format THEN
            RETURN 'invalid';
        END;
        IF to_char(parsed_target,'YYYY-MM-DD')<>target_date THEN RETURN 'invalid';END IF;
    END IF;

    PERFORM pg_advisory_xact_lock(hashtextextended(
        authority.tenant_id::text||':'||authority.learner_id::text,36));
    IF authority.expires_at<=clock_timestamp() THEN RETURN 'unauthenticated';END IF;

    -- Resolve request replay before consulting the current calendar. The plan's
    -- pinned calendar revision keeps an old exact retry stable after a settings change.
    SELECT request.*,plan.calendar_revision AS pinned_calendar_revision INTO existing_request
    FROM study_planner.day_plan plan
    JOIN study_planner.day_plan_request request ON request.plan_id=plan.id
    WHERE plan.id=request_id AND plan.tenant_id=authority.tenant_id
      AND plan.learner_id=authority.learner_id;
    IF FOUND THEN
        IF authority.expires_at<=clock_timestamp() THEN RETURN 'unauthenticated';END IF;
        IF existing_request.public_program=public_program
           AND existing_request.curriculum_version=version
           AND existing_request.daily_minutes=daily_minutes
           AND existing_request.target_date IS NOT DISTINCT FROM parsed_target
           AND existing_request.expected_revision=expected_revision
           AND existing_request.review_limit=review_limit
           AND existing_request.activity_minutes=activity_minutes
           AND existing_request.requested_locale=requested_locale
           AND existing_request.pinned_calendar_revision=expected_calendar_revision THEN
            RETURN 'replayed';
        END IF;
        RETURN 'conflict';
    END IF;

    as_of:=clock_timestamp();
    SELECT * INTO STRICT calendar
    FROM study_planner.calendar_snapshot(authority.tenant_id,authority.learner_id,as_of);
    IF calendar.revision<>expected_calendar_revision THEN RETURN 'conflict';END IF;
    IF calendar.availability IS NOT NULL THEN
        IF calendar.available_minutes IS NULL THEN RETURN 'invalid';
        ELSIF calendar.available_minutes=0 THEN RETURN 'unavailable_day';
        ELSIF daily_minutes<>calendar.available_minutes THEN RETURN 'invalid';END IF;
    END IF;
    IF parsed_target IS NOT NULL AND parsed_target<calendar.local_date THEN RETURN 'invalid';END IF;

    SELECT program.program_id INTO internal_program FROM catalog.program program
    WHERE program.public_id=public_program AND program.listed FOR SHARE;
    IF NOT FOUND OR NOT EXISTS(
        SELECT FROM content.published_lesson lesson
        WHERE lesson.program_id=internal_program AND lesson.curriculum_version=version
    ) THEN
        IF authority.expires_at<=clock_timestamp() THEN RETURN 'unauthenticated';END IF;
        RETURN 'not_found';
    END IF;

    SELECT preference.* INTO existing_preference FROM study_planner.preference preference
    WHERE preference.tenant_id=authority.tenant_id AND preference.learner_id=authority.learner_id
    FOR UPDATE;
    IF authority.expires_at<=clock_timestamp() THEN RETURN 'unauthenticated';END IF;
    IF FOUND THEN
        IF existing_preference.revision<>expected_revision THEN RETURN 'conflict';END IF;
        new_revision:=existing_preference.revision+1;
    ELSE
        IF expected_revision<>0 THEN RETURN 'conflict';END IF;
        new_revision:=1;
    END IF;

    SELECT * INTO selected_activity
    FROM study_planner.recommend_activity(
        authority.tenant_id,authority.learner_id,internal_program,version,requested_locale);
    IF NOT FOUND THEN RETURN 'not_found';END IF;

    -- Count distinct assigned review events by their canonical event's exact
    -- civil date in the active zone. Old plan dates and zones do not create a
    -- second allowance after a settings change, including across DST days.
    WITH prior_completed AS MATERIALIZED (
        SELECT planned.card_id,planned.sequence,min(reviewed.reviewed_at) AS reviewed_at,
               bool_or(old_plan.program_id=internal_program
                       AND old_plan.curriculum_version=version) AS same_scope
        FROM study_planner.day_plan old_plan
        JOIN study_planner.day_review planned ON planned.plan_id=old_plan.id
        JOIN memory.review reviewed
          ON reviewed.card_id=planned.card_id AND reviewed.sequence=planned.sequence
         AND (reviewed.reviewed_at AT TIME ZONE calendar.time_zone)::date=calendar.local_date
        JOIN memory.card card ON card.id=planned.card_id
          AND card.tenant_id=authority.tenant_id AND card.learner_id=authority.learner_id
        WHERE old_plan.tenant_id=authority.tenant_id AND old_plan.learner_id=authority.learner_id
        GROUP BY planned.card_id,planned.sequence
    ),completed_count AS MATERIALIZED (
        SELECT count(*)::bigint AS value FROM prior_completed
    ),carried AS MATERIALIZED (
        SELECT card_id,sequence,
               row_number() OVER(ORDER BY reviewed_at,card_id,sequence)::integer AS ordinal
        FROM prior_completed WHERE same_scope
    ),due_candidates AS MATERIALIZED (
        SELECT due.id AS card_id,due.reviews+1 AS sequence,due.due_at,due.created_at,
               row_number() OVER(ORDER BY due.due_at,due.created_at,due.id)::integer AS due_ordinal
        FROM memory.schedule due
        JOIN memory.card card ON card.id=due.id
          AND card.tenant_id=authority.tenant_id AND card.learner_id=authority.learner_id
        LEFT JOIN content.lesson lesson ON lesson.edition_id=card.edition_id
        LEFT JOIN workspace.mistake_entry mistake ON mistake.entry_id=card.mistake_entry_id
        WHERE coalesce(lesson.program_id,mistake.program_id)=internal_program
          AND coalesce(lesson.curriculum_version,mistake.curriculum_version)=version
          AND due.due_at<=as_of
          AND NOT EXISTS(SELECT FROM carried
                         WHERE carried.card_id=due.id AND carried.sequence=due.reviews+1)
    ),assignments AS (
        SELECT card_id,sequence,ordinal FROM carried
        UNION ALL
        SELECT due.card_id,due.sequence,
               (SELECT count(*) FROM carried)::integer+due.due_ordinal
        FROM due_candidates due CROSS JOIN completed_count count
        WHERE due.due_ordinal<=greatest(review_limit-count.value::integer,0)
    )
    SELECT count.value,
           coalesce(jsonb_agg(jsonb_build_object('card_id',assignment.card_id,
                    'sequence',assignment.sequence,'ordinal',assignment.ordinal)
                    ORDER BY assignment.ordinal) FILTER(WHERE assignment.card_id IS NOT NULL),'[]'::jsonb)
    INTO completed_before,assignment_snapshot
    FROM completed_count count LEFT JOIN assignments assignment ON true
    GROUP BY count.value;
    IF authority.expires_at<=clock_timestamp() THEN RETURN 'unauthenticated';END IF;
    IF completed_before>review_limit OR activity_minutes+completed_before*2>daily_minutes THEN
        RETURN 'budget_spent';
    END IF;

    BEGIN
        INSERT INTO study_planner.preference(
            tenant_id,learner_id,revision,program_id,curriculum_version,daily_minutes,target_date)
        VALUES(authority.tenant_id,authority.learner_id,new_revision,internal_program,version,
               daily_minutes,parsed_target)
        ON CONFLICT(tenant_id,learner_id) DO UPDATE SET
            revision=excluded.revision,program_id=excluded.program_id,
            curriculum_version=excluded.curriculum_version,daily_minutes=excluded.daily_minutes,
            target_date=excluded.target_date;

        INSERT INTO study_planner.day_plan(
            id,tenant_id,learner_id,study_date,revision,program_id,curriculum_version,
            daily_minutes,target_date,activity_edition,activity_title,activity_locale,
            activity_reason,activity_objective,activity_source,activity_source_locale,
            activity_minutes,calendar_revision,time_zone)
        VALUES(request_id,authority.tenant_id,authority.learner_id,calendar.local_date,new_revision,
               internal_program,version,daily_minutes,parsed_target,selected_activity.edition_id,
               selected_activity.title,selected_activity.locale,selected_activity.reason,
               selected_activity.objective_id,selected_activity.source_id,
               selected_activity.source_locale,activity_minutes,calendar.revision,calendar.time_zone)
        ON CONFLICT(id) DO NOTHING RETURNING id INTO inserted_plan;
        IF inserted_plan IS NULL THEN
            RAISE EXCEPTION 'request collision' USING ERRCODE='P0039';
        END IF;

        INSERT INTO study_planner.day_plan_request(
            plan_id,public_program,curriculum_version,daily_minutes,target_date,
            expected_revision,review_limit,activity_minutes,requested_locale)
        VALUES(request_id,public_program,version,daily_minutes,parsed_target,
               expected_revision,review_limit,activity_minutes,requested_locale);

        INSERT INTO study_planner.day_review(plan_id,card_id,sequence,ordinal)
        SELECT request_id,assignment.card_id,assignment.sequence,assignment.ordinal
        FROM jsonb_to_recordset(assignment_snapshot)
             AS assignment(card_id uuid,sequence integer,ordinal integer)
        ORDER BY assignment.ordinal;

        SELECT * INTO STRICT final_calendar
        FROM study_planner.calendar_snapshot(
            authority.tenant_id,authority.learner_id,clock_timestamp());
        IF final_calendar.revision<>calendar.revision
           OR final_calendar.time_zone<>calendar.time_zone
           OR final_calendar.local_date<>calendar.local_date THEN
            RAISE EXCEPTION 'study calendar changed' USING ERRCODE='P0040';
        END IF;
        IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
            SELECT FROM identity.session session
            WHERE session.token_hash=public.digest(session_token,'sha256')
              AND session.tenant_id=authority.tenant_id AND session.user_id=authority.learner_id
              AND session.expires_at>clock_timestamp() AND session.revoked_at IS NULL
        ) THEN
            RAISE EXCEPTION 'expired session' USING ERRCODE='P0041';
        END IF;
    EXCEPTION
        WHEN SQLSTATE 'P0039' OR unique_violation THEN
            IF authority.expires_at<=clock_timestamp() THEN RETURN 'unauthenticated';END IF;
            RETURN 'conflict';
        WHEN SQLSTATE 'P0040' THEN RETURN 'conflict';
        WHEN SQLSTATE 'P0041' THEN RETURN 'unauthenticated';
    END;
    RETURN 'saved';
END
$function$;

COMMIT;
