BEGIN;

-- Use the same evidence order for the current recommendation and future days.
-- Each result names one preferred published lesson for a distinct objective.
CREATE FUNCTION study_planner.rank_activities(
    owner_tenant uuid, owner_learner uuid, study_program text, study_version text, study_locale text
)
RETURNS TABLE(edition_id uuid,title text,locale text,objective_id text,
              reason text,source_id uuid,source_locale text,priority bigint)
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
    ),miss_by_objective AS (
        SELECT DISTINCT ON (candidate.objective_id)
               candidate.objective_id,candidate.id,candidate.locale,
               candidate.reason,candidate.happened,candidate.kind_order
        FROM outcome candidate
        WHERE candidate.outcome_rank=1
          AND analytics.safe_u32(candidate.result->'score') IS NOT NULL
          AND analytics.safe_u32(candidate.result->'maximum')>0
          AND analytics.safe_u32(candidate.result->'score')<analytics.safe_u32(candidate.result->'maximum')
        ORDER BY candidate.objective_id,candidate.happened DESC,candidate.kind_order,candidate.id
    ),preferred_lesson AS (
        SELECT DISTINCT ON (lesson.objective_id) lesson.*
        FROM lessons lesson
        ORDER BY lesson.objective_id,(lesson.locale=study_locale) DESC,
                 lesson.lesson_id COLLATE "C",lesson.revision DESC
    )
    SELECT lesson.edition_id,lesson.title,lesson.locale,lesson.objective_id,
           coalesce(miss.reason,'continue'),miss.id,miss.locale,
           row_number() OVER(
               ORDER BY miss.happened DESC NULLS LAST,miss.kind_order,miss.id,
                        (lesson.locale=study_locale) DESC,lesson.objective_id COLLATE "C",
                        lesson.lesson_id COLLATE "C",lesson.revision DESC
           )
    FROM preferred_lesson lesson
    LEFT JOIN miss_by_objective miss USING(objective_id)
$function$;

REVOKE ALL ON FUNCTION study_planner.rank_activities(uuid,uuid,text,text,text) FROM PUBLIC;

CREATE OR REPLACE FUNCTION study_planner.recommend_activity(
    owner_tenant uuid, owner_learner uuid, study_program text, study_version text, study_locale text
)
RETURNS TABLE(edition_id uuid,title text,locale text,objective_id text,
              reason text,source_id uuid,source_locale text)
LANGUAGE sql STABLE SET search_path=pg_catalog,pg_temp AS $function$
    SELECT activity.edition_id,activity.title,activity.locale,activity.objective_id,
           activity.reason,activity.source_id,activity.source_locale
    FROM study_planner.rank_activities(owner_tenant,owner_learner,study_program,study_version,study_locale) activity
    ORDER BY activity.priority
    LIMIT 1
$function$;

-- Read one current due date per card. Existing overdue cards enter the first
-- forecast day. Rust owns workload allocation and carry between days.
CREATE FUNCTION study_planner.upcoming_days(
    owner_tenant uuid,owner_learner uuid,study_program text,study_version text,
    local_today date,last_day date,study_zone text,availability integer[]
)
RETURNS jsonb LANGUAGE sql STABLE SET search_path=pg_catalog,pg_temp AS $function$
    WITH due_counts AS (
        SELECT greatest(local_today+1,(schedule.due_at AT TIME ZONE study_zone)::date) AS due_day,
               count(*) AS reviews
        FROM memory.schedule schedule
        JOIN memory.card card ON card.id=schedule.id
        LEFT JOIN content.lesson lesson ON lesson.edition_id=card.edition_id
        LEFT JOIN workspace.mistake_entry mistake ON mistake.entry_id=card.mistake_entry_id
        WHERE card.tenant_id=owner_tenant AND card.learner_id=owner_learner
          AND coalesce(lesson.program_id,mistake.program_id)=study_program
          AND coalesce(lesson.curriculum_version,mistake.curriculum_version)=study_version
          AND (schedule.due_at AT TIME ZONE study_zone)::date<=last_day
          AND last_day>local_today
        GROUP BY 1
    ),days AS (
        SELECT local_today+day_offset AS local_day,
               extract(isodow FROM local_today+day_offset)::integer AS weekday
        FROM generate_series(1,last_day-local_today) day_offset
    )
    SELECT coalesce(jsonb_agg(jsonb_build_object(
        'date',to_char(day.local_day,'YYYY-MM-DD'),
        'weekday',day.weekday,
        'minutes',availability[day.weekday],
        'due_reviews',coalesce(due.reviews,0)
    ) ORDER BY day.local_day),'[]'::jsonb)
    FROM days day
    LEFT JOIN due_counts due ON due.due_day=day.local_day
$function$;

REVOKE ALL ON FUNCTION study_planner.upcoming_days(uuid,uuid,text,text,date,date,text,integer[]) FROM PUBLIC;

CREATE OR REPLACE FUNCTION study_planner.read_daily_plan(session_token text,requested_locale text)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
    authority record;calendar record;as_of timestamptz;options jsonb;week_json jsonb;
    preference_json jsonb;plan_json jsonb;selected_preference record;selected_plan record;
    assigned bigint;completed bigint;current_activity record;
    activity_available boolean;activity_refreshed boolean;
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

COMMIT;
