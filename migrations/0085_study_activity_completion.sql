BEGIN;

-- A learner records that today's study activity was done. The record keeps
-- the exact lesson edition and the recommendation that led to it. Completion
-- is study evidence, not graded competency: prerequisite support still needs
-- full-credit results.
CREATE TABLE study_planner.activity_completion (
    plan_id uuid PRIMARY KEY,
    tenant_id uuid NOT NULL,
    learner_id uuid NOT NULL,
    program_id text NOT NULL,
    curriculum_version text NOT NULL,
    objective_id text NOT NULL CHECK (btrim(objective_id) <> ''),
    edition_id uuid NOT NULL REFERENCES content.lesson(edition_id),
    activity_reason text NOT NULL
        CHECK (activity_reason IN ('practice','lab','continue','prerequisite')),
    activity_source uuid,
    activity_source_locale text CHECK (activity_source_locale IN ('en-US','pt-BR')),
    completed_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    FOREIGN KEY (plan_id,tenant_id,learner_id)
        REFERENCES study_planner.day_plan(id,tenant_id,learner_id) ON DELETE CASCADE,
    FOREIGN KEY (program_id,curriculum_version)
        REFERENCES curriculum.inventory(program_id,version),
    CHECK ((activity_source IS NULL) = (activity_source_locale IS NULL))
);

CREATE INDEX activity_completion_owner_objective
ON study_planner.activity_completion(
    tenant_id,learner_id,program_id,curriculum_version,objective_id,completed_at DESC);

ALTER TABLE study_planner.activity_completion ENABLE ROW LEVEL SECURITY;
ALTER TABLE study_planner.activity_completion FORCE ROW LEVEL SECURITY;
CREATE POLICY own_activity_completion ON study_planner.activity_completion
USING (
    tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid
    AND learner_id=nullif(current_setting('learning.user',true),'')::uuid
)
WITH CHECK (
    tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid
    AND learner_id=nullif(current_setting('learning.user',true),'')::uuid
);

CREATE TRIGGER immutable_activity_completion BEFORE UPDATE ON study_planner.activity_completion
FOR EACH ROW EXECUTE FUNCTION study_planner.reject_plan_mutation();

-- A studied objective moves behind every objective still waiting for study.
-- It returns to its earlier position when a graded miss is recorded after
-- the latest completion. Relative order inside each group is unchanged.
CREATE OR REPLACE FUNCTION study_planner.rank_activities(
    owner_tenant uuid, owner_learner uuid, study_program text, study_version text, study_locale text
)
RETURNS TABLE(edition_id uuid,title text,locale text,objective_id text,
              reason text,source_id uuid,source_locale text,priority bigint)
LANGUAGE sql STABLE SET search_path=pg_catalog,pg_temp AS $function$
    WITH RECURSIVE lessons AS MATERIALIZED (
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
    ),graded_outcomes AS MATERIALIZED (
        SELECT candidate.*,analytics.safe_u32(candidate.result->'score') AS points,
               analytics.safe_u32(candidate.result->'maximum') AS maximum
        FROM outcome candidate
        WHERE candidate.outcome_rank=1
    ),miss_by_objective AS (
        SELECT DISTINCT ON (candidate.objective_id)
               candidate.objective_id,candidate.id,candidate.locale,
               candidate.reason,candidate.happened,candidate.kind_order
        FROM graded_outcomes candidate
        WHERE candidate.maximum>0 AND candidate.points<candidate.maximum
        ORDER BY candidate.objective_id,candidate.happened DESC,candidate.kind_order,candidate.id
    ),preferred_lesson AS (
        SELECT DISTINCT ON (lesson.objective_id) lesson.*
        FROM lessons lesson
        ORDER BY lesson.objective_id,(lesson.locale=study_locale) DESC,
                 lesson.lesson_id COLLATE "C",lesson.revision DESC
    ),base_ranking AS MATERIALIZED (
        SELECT lesson.edition_id,lesson.title,lesson.locale,lesson.objective_id,
               coalesce(miss.reason,'continue') AS reason,miss.id AS source_id,miss.locale AS source_locale,
               miss.happened AS missed_at,
               row_number() OVER(
                   ORDER BY miss.happened DESC NULLS LAST,miss.kind_order,miss.id,
                            (lesson.locale=study_locale) DESC,lesson.objective_id COLLATE "C",
                            lesson.lesson_id COLLATE "C",lesson.revision DESC
               ) AS base_priority
        FROM preferred_lesson lesson
        LEFT JOIN miss_by_objective miss USING(objective_id)
    ),supported AS (
        -- Full credit across the currently observed comparable contexts allows
        -- the planner to sequence past this objective.
        SELECT candidate.objective_id
        FROM graded_outcomes candidate
        WHERE candidate.maximum>0 AND candidate.points BETWEEN 0 AND candidate.maximum
        GROUP BY candidate.objective_id
        HAVING bool_and(candidate.points=candidate.maximum)
    ),active_edges AS MATERIALIZED (
        SELECT edge.prerequisite_id,edge.objective_id
        FROM curriculum.published_prerequisites(study_program,study_version) edge
        WHERE NOT EXISTS(SELECT FROM supported
                         WHERE supported.objective_id=edge.prerequisite_id)
    ),dependents(prerequisite_id,objective_id) AS (
        SELECT edge.prerequisite_id,edge.objective_id FROM active_edges edge
        UNION
        SELECT edge.prerequisite_id,path.objective_id
        FROM active_edges edge
        JOIN dependents path ON path.prerequisite_id=edge.objective_id
    ),ordered_dependencies AS (
        SELECT path.prerequisite_id,count(*) AS dependent_count,min(later.base_priority) AS inherited_priority
        FROM dependents path
        JOIN base_ranking later ON later.objective_id=path.objective_id
        GROUP BY path.prerequisite_id
    ),studied AS (
        SELECT completion.objective_id,max(completion.completed_at) AS completed_at
        FROM study_planner.activity_completion completion
        WHERE completion.tenant_id=owner_tenant AND completion.learner_id=owner_learner
          AND completion.program_id=study_program AND completion.curriculum_version=study_version
        GROUP BY completion.objective_id
    ),sequenced AS (
        SELECT ranked.edition_id,ranked.title,ranked.locale,ranked.objective_id,
               CASE WHEN ranked.reason='continue' AND dependency.dependent_count>0
                    THEN 'prerequisite' ELSE ranked.reason END AS reason,
               ranked.source_id,ranked.source_locale,
               studied.completed_at IS NOT NULL
                   AND (ranked.missed_at IS NULL OR ranked.missed_at<=studied.completed_at) AS is_studied,
               -- An earlier required objective inherits its earliest descendant's
               -- priority. Break ties by reachable lesson count. A prerequisite
               -- reaches the dependent and all of its descendants, so it sorts first.
               row_number() OVER(
                   ORDER BY least(ranked.base_priority,dependency.inherited_priority),
                            coalesce(dependency.dependent_count,0) DESC,ranked.base_priority
               ) AS sequence_priority
        FROM base_ranking ranked
        LEFT JOIN ordered_dependencies dependency ON dependency.prerequisite_id=ranked.objective_id
        LEFT JOIN studied ON studied.objective_id=ranked.objective_id
    )
    SELECT activity.edition_id,activity.title,activity.locale,activity.objective_id,
           activity.reason,activity.source_id,activity.source_locale,
           row_number() OVER(ORDER BY activity.is_studied,activity.sequence_priority)
    FROM sequenced activity
$function$;

-- Today's plan shows a completed activity as done instead of the next live
-- recommendation. Other plan fields keep the 0042 projection.
CREATE OR REPLACE FUNCTION study_planner.read_daily_plan(session_token text,requested_locale text)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
    authority record;calendar record;as_of timestamptz;options jsonb;week_json jsonb;
    preference_json jsonb;plan_json jsonb;selected_preference record;selected_plan record;
    assigned bigint;completed bigint;current_activity record;completion record;
    has_completion boolean:=false;activity_available boolean;activity_refreshed boolean;
    ranked_activities jsonb;forecast_days jsonb;upcoming jsonb;today_objective text;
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
        -- Use one snapshot for activity ranking, review progress and due dates.
        WITH ranking AS MATERIALIZED (
            SELECT coalesce(jsonb_agg(to_jsonb(activity) ORDER BY activity.priority),'[]'::jsonb) AS activities
            FROM (
                SELECT *
                FROM study_planner.rank_activities(
                    authority.tenant_id,authority.learner_id,selected_preference.program_id,
                    selected_preference.curriculum_version,coalesce(selected_plan.recommendation_locale,requested_locale))
                ORDER BY priority
                LIMIT 8
            ) activity
        ),review_progress AS (
            SELECT count(*) AS assigned,count(reviewed.card_id) AS completed
            FROM study_planner.day_review planned
            LEFT JOIN memory.review reviewed
              ON reviewed.card_id=planned.card_id AND reviewed.sequence=planned.sequence
            WHERE planned.plan_id=selected_plan.id
        )
        SELECT ranking.activities,progress.assigned,progress.completed,
               CASE WHEN jsonb_array_length(ranking.activities)>0 THEN study_planner.upcoming_days(
                    authority.tenant_id,authority.learner_id,selected_preference.program_id,
                    selected_preference.curriculum_version,calendar.local_date,
                    least(calendar.local_date+7,selected_preference.target_date),
                    calendar.time_zone,coalesce(calendar.availability,
                        array_fill(selected_preference.daily_minutes,ARRAY[7]))) END
        INTO ranked_activities,assigned,completed,forecast_days
        FROM ranking CROSS JOIN review_progress progress;

        IF selected_plan.id IS NOT NULL THEN
            SELECT done.*,lesson.title,lesson.locale,
                   EXISTS(SELECT FROM content.published_lesson published
                          WHERE published.edition_id=done.edition_id) AS available
            INTO completion
            FROM study_planner.activity_completion done
            JOIN content.lesson lesson ON lesson.edition_id=done.edition_id
            WHERE done.plan_id=selected_plan.id;
            has_completion:=FOUND;
        END IF;

        IF has_completion THEN
            today_objective:=completion.objective_id;
            plan_json:=jsonb_build_object(
                'id',selected_plan.id,
                'date',to_char(selected_plan.study_date,'YYYY-MM-DD'),
                'minutes',selected_plan.daily_minutes,
                'review_minutes',assigned*2,
                'assigned',assigned,
                'completed',completed,
                'activity_refreshed',false,
                'activity_completed_at',to_char(completion.completed_at AT TIME ZONE calendar.time_zone,
                    'YYYY-MM-DD"T"HH24:MI'),
                'activity',jsonb_build_object(
                    'edition',completion.edition_id,
                    'locale',completion.locale,
                    'title',completion.title,
                    'minutes',selected_plan.activity_minutes,
                    'reason',completion.activity_reason,
                    'objective',completion.objective_id,
                    'source_id',completion.activity_source,
                    'source_locale',completion.activity_source_locale,
                    'available',completion.available));
        ELSIF selected_plan.id IS NOT NULL THEN
            SELECT * INTO current_activity
            FROM jsonb_to_record(ranked_activities->0) AS activity(
                edition_id uuid,title text,locale text,objective_id text,
                reason text,source_id uuid,source_locale text);
            activity_available:=current_activity.edition_id IS NOT NULL;
            today_objective:=current_activity.objective_id;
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

        IF forecast_days IS NOT NULL THEN
            upcoming:=jsonb_build_object(
                'days',forecast_days,
                'activities',(
                    SELECT coalesce(jsonb_agg(activity ORDER BY ordinal),'[]'::jsonb)
                    FROM jsonb_array_elements(ranked_activities) WITH ORDINALITY AS item(activity,ordinal)
                    WHERE activity->>'objective_id' IS DISTINCT FROM today_objective
                ));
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
        'plan',plan_json,
        'upcoming_inputs',upcoming);
END
$function$;

-- Complete the activity the learner currently sees on today's actionable
-- plan. A stale tab, a superseded plan revision or another day conflicts.
CREATE FUNCTION study_planner.complete_activity(
    session_token text,requested_plan uuid,requested_edition uuid
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
    authority record;calendar record;selected_plan record;current_revision integer;
    existing_edition uuid;current_activity record;
BEGIN
    SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,true);
    IF authority.status='unauthenticated' THEN RETURN 'unauthenticated';
    ELSIF authority.status='restricted' THEN RETURN 'restricted';END IF;
    IF requested_plan IS NULL OR requested_edition IS NULL THEN RETURN 'invalid';END IF;

    PERFORM pg_advisory_xact_lock(hashtextextended(
        authority.tenant_id::text||':'||authority.learner_id::text,36));
    IF authority.expires_at<=clock_timestamp() THEN RETURN 'unauthenticated';END IF;

    SELECT plan.*,request.requested_locale AS recommendation_locale INTO selected_plan
    FROM study_planner.day_plan plan
    JOIN study_planner.day_plan_request request ON request.plan_id=plan.id
    WHERE plan.id=requested_plan AND plan.tenant_id=authority.tenant_id
      AND plan.learner_id=authority.learner_id;
    IF NOT FOUND THEN RETURN 'not_found';END IF;

    SELECT completion.edition_id INTO existing_edition
    FROM study_planner.activity_completion completion
    WHERE completion.plan_id=requested_plan;
    IF FOUND THEN
        IF authority.expires_at<=clock_timestamp() THEN RETURN 'unauthenticated';END IF;
        IF existing_edition=requested_edition THEN RETURN 'replayed';END IF;
        RETURN 'conflict';
    END IF;

    SELECT * INTO STRICT calendar
    FROM study_planner.calendar_snapshot(authority.tenant_id,authority.learner_id,clock_timestamp());
    SELECT preference.revision INTO current_revision
    FROM study_planner.preference preference
    WHERE preference.tenant_id=authority.tenant_id AND preference.learner_id=authority.learner_id;
    IF selected_plan.study_date<>calendar.local_date
       OR selected_plan.revision IS DISTINCT FROM current_revision
       OR selected_plan.calendar_revision<>calendar.revision THEN
        IF authority.expires_at<=clock_timestamp() THEN RETURN 'unauthenticated';END IF;
        RETURN 'conflict';
    END IF;

    SELECT * INTO current_activity
    FROM study_planner.recommend_activity(
        authority.tenant_id,authority.learner_id,selected_plan.program_id,
        selected_plan.curriculum_version,selected_plan.recommendation_locale);
    IF NOT FOUND THEN
        IF authority.expires_at<=clock_timestamp() THEN RETURN 'unauthenticated';END IF;
        RETURN 'not_found';
    END IF;
    IF current_activity.edition_id<>requested_edition THEN
        IF authority.expires_at<=clock_timestamp() THEN RETURN 'unauthenticated';END IF;
        RETURN 'conflict';
    END IF;

    BEGIN
        INSERT INTO study_planner.activity_completion(
            plan_id,tenant_id,learner_id,program_id,curriculum_version,objective_id,
            edition_id,activity_reason,activity_source,activity_source_locale)
        VALUES(requested_plan,authority.tenant_id,authority.learner_id,
               selected_plan.program_id,selected_plan.curriculum_version,current_activity.objective_id,
               current_activity.edition_id,current_activity.reason,current_activity.source_id,
               current_activity.source_locale);

        IF (clock_timestamp() AT TIME ZONE calendar.time_zone)::date<>calendar.local_date THEN
            RAISE EXCEPTION 'study date changed' USING ERRCODE='P0086';
        END IF;
        IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
            SELECT FROM identity.session session
            WHERE session.token_hash=public.digest(session_token,'sha256')
              AND session.tenant_id=authority.tenant_id AND session.user_id=authority.learner_id
              AND session.expires_at>clock_timestamp() AND session.revoked_at IS NULL
        ) THEN
            RAISE EXCEPTION 'expired session' USING ERRCODE='P0085';
        END IF;
    EXCEPTION
        WHEN SQLSTATE 'P0085' THEN RETURN 'unauthenticated';
        WHEN SQLSTATE 'P0086' THEN RETURN 'conflict';
    END;
    RETURN 'completed';
END
$function$;

REVOKE ALL ON study_planner.activity_completion FROM PUBLIC;
REVOKE ALL ON FUNCTION study_planner.complete_activity(text,uuid,uuid) FROM PUBLIC;

COMMIT;
