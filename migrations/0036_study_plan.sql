BEGIN;

CREATE SCHEMA study_planner;

CREATE TABLE study_planner.preference (
    tenant_id uuid NOT NULL,
    learner_id uuid NOT NULL,
    revision integer NOT NULL CHECK (revision > 0),
    program_id text NOT NULL,
    curriculum_version text NOT NULL,
    daily_minutes integer NOT NULL CHECK (daily_minutes BETWEEN 10 AND 180),
    target_date date,
    PRIMARY KEY (tenant_id,learner_id),
    FOREIGN KEY (tenant_id,learner_id)
        REFERENCES identity.membership(tenant_id,user_id) ON DELETE CASCADE,
    FOREIGN KEY (program_id,curriculum_version)
        REFERENCES curriculum.inventory(program_id,version)
);

CREATE TABLE study_planner.day_plan (
    id uuid PRIMARY KEY,
    tenant_id uuid NOT NULL,
    learner_id uuid NOT NULL,
    study_date date NOT NULL,
    revision integer NOT NULL CHECK (revision > 0),
    program_id text NOT NULL,
    curriculum_version text NOT NULL,
    daily_minutes integer NOT NULL CHECK (daily_minutes BETWEEN 10 AND 180),
    target_date date,
    activity_edition uuid NOT NULL REFERENCES content.lesson(edition_id),
    activity_title text NOT NULL CHECK (btrim(activity_title) <> ''),
    activity_locale text NOT NULL CHECK (activity_locale IN ('en-US','pt-BR')),
    activity_reason text NOT NULL CHECK (activity_reason IN ('practice','lab','continue')),
    activity_objective text NOT NULL CHECK (btrim(activity_objective) <> ''),
    activity_source uuid,
    activity_source_locale text CHECK (activity_source_locale IN ('en-US','pt-BR')),
    activity_minutes integer NOT NULL CHECK (activity_minutes > 0),
    allocation_policy text NOT NULL DEFAULT 'daily-balanced/1'
        CHECK (allocation_policy='daily-balanced/1'),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    UNIQUE (tenant_id,learner_id,revision),
    UNIQUE (id,tenant_id,learner_id),
    FOREIGN KEY (tenant_id,learner_id)
        REFERENCES identity.membership(tenant_id,user_id) ON DELETE CASCADE,
    FOREIGN KEY (program_id,curriculum_version)
        REFERENCES curriculum.inventory(program_id,version),
    CHECK (activity_minutes <= daily_minutes),
    CHECK (target_date IS NULL OR target_date >= study_date),
    CHECK ((activity_source IS NULL) = (activity_source_locale IS NULL))
);

CREATE INDEX day_plan_owner_date
ON study_planner.day_plan(tenant_id,learner_id,study_date,revision DESC);

CREATE TABLE study_planner.day_review (
    plan_id uuid NOT NULL REFERENCES study_planner.day_plan(id) ON DELETE CASCADE,
    card_id uuid NOT NULL REFERENCES memory.card(id) ON DELETE CASCADE,
    sequence integer NOT NULL CHECK (sequence > 0),
    ordinal integer NOT NULL CHECK (ordinal BETWEEN 1 AND 90),
    PRIMARY KEY (plan_id,ordinal),
    UNIQUE (plan_id,card_id,sequence)
);
CREATE INDEX day_review_card_cascade ON study_planner.day_review(card_id);

-- Private normalized request material keeps request UUID replay stable after
-- later preference revisions or recommendation changes.
CREATE TABLE study_planner.day_plan_request (
    plan_id uuid PRIMARY KEY REFERENCES study_planner.day_plan(id) ON DELETE CASCADE,
    public_program uuid NOT NULL,
    curriculum_version text NOT NULL,
    daily_minutes integer NOT NULL,
    target_date date,
    expected_revision integer NOT NULL,
    review_limit integer NOT NULL,
    activity_minutes integer NOT NULL,
    requested_locale text NOT NULL
);

ALTER TABLE study_planner.preference ENABLE ROW LEVEL SECURITY;
ALTER TABLE study_planner.preference FORCE ROW LEVEL SECURITY;
CREATE POLICY own_study_preference ON study_planner.preference
USING (
    tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid
    AND learner_id=nullif(current_setting('learning.user',true),'')::uuid
)
WITH CHECK (
    tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid
    AND learner_id=nullif(current_setting('learning.user',true),'')::uuid
);

ALTER TABLE study_planner.day_plan ENABLE ROW LEVEL SECURITY;
ALTER TABLE study_planner.day_plan FORCE ROW LEVEL SECURITY;
CREATE POLICY own_day_plan ON study_planner.day_plan
USING (
    tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid
    AND learner_id=nullif(current_setting('learning.user',true),'')::uuid
)
WITH CHECK (
    tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid
    AND learner_id=nullif(current_setting('learning.user',true),'')::uuid
);

ALTER TABLE study_planner.day_review ENABLE ROW LEVEL SECURITY;
ALTER TABLE study_planner.day_review FORCE ROW LEVEL SECURITY;
CREATE POLICY own_day_review ON study_planner.day_review
USING (EXISTS (
    SELECT FROM study_planner.day_plan plan WHERE plan.id=day_review.plan_id
));

ALTER TABLE study_planner.day_plan_request ENABLE ROW LEVEL SECURITY;
ALTER TABLE study_planner.day_plan_request FORCE ROW LEVEL SECURITY;
CREATE POLICY own_day_plan_request ON study_planner.day_plan_request
USING (EXISTS (
    SELECT FROM study_planner.day_plan plan WHERE plan.id=day_plan_request.plan_id
));

CREATE FUNCTION study_planner.reject_plan_mutation()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
    RAISE EXCEPTION 'study plan revisions are immutable' USING ERRCODE='55000';
END
$function$;

CREATE TRIGGER immutable_day_plan BEFORE UPDATE ON study_planner.day_plan
FOR EACH ROW EXECUTE FUNCTION study_planner.reject_plan_mutation();
CREATE TRIGGER immutable_day_review BEFORE UPDATE ON study_planner.day_review
FOR EACH ROW EXECUTE FUNCTION study_planner.reject_plan_mutation();
CREATE TRIGGER immutable_day_plan_request BEFORE UPDATE ON study_planner.day_plan_request
FOR EACH ROW EXECUTE FUNCTION study_planner.reject_plan_mutation();

CREATE FUNCTION study_planner.validate_day_review_owner()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
DECLARE plan_owner record;card_owner record;assigned integer;
BEGIN
    SELECT plan.tenant_id,plan.learner_id,plan.daily_minutes,plan.activity_minutes
    INTO plan_owner FROM study_planner.day_plan plan
    WHERE plan.id=NEW.plan_id FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'unknown study plan' USING ERRCODE='23503';
    END IF;
    SELECT card.tenant_id,card.learner_id INTO card_owner
    FROM memory.card card WHERE card.id=NEW.card_id FOR KEY SHARE;
    IF NOT FOUND OR (card_owner.tenant_id,card_owner.learner_id)
       IS DISTINCT FROM (plan_owner.tenant_id,plan_owner.learner_id) THEN
        RAISE EXCEPTION 'study review owner mismatch' USING ERRCODE='23503';
    END IF;
    SELECT count(*) INTO assigned FROM study_planner.day_review review
    WHERE review.plan_id=NEW.plan_id;
    IF plan_owner.activity_minutes+(assigned+1)*2>plan_owner.daily_minutes THEN
        RAISE EXCEPTION 'study review budget exceeded' USING ERRCODE='23514';
    END IF;
    RETURN NEW;
END
$function$;

CREATE TRIGGER validate_day_review_owner
BEFORE INSERT ON study_planner.day_review
FOR EACH ROW EXECUTE FUNCTION study_planner.validate_day_review_owner();

CREATE FUNCTION study_planner.read_daily_plan(session_token text,requested_locale text)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;today date;options jsonb;preference_json jsonb;plan_json jsonb;
 selected_preference record;selected_plan record;assigned bigint;completed bigint;activity_available boolean;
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
    today:=(clock_timestamp() AT TIME ZONE 'UTC')::date;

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

        SELECT plan.* INTO selected_plan FROM study_planner.day_plan plan
        WHERE plan.tenant_id=authority.tenant_id AND plan.learner_id=authority.learner_id
          AND plan.study_date=today AND plan.revision=selected_preference.revision;
        IF FOUND THEN
            SELECT count(*),count(reviewed.card_id)
            INTO assigned,completed
            FROM study_planner.day_review planned
            LEFT JOIN memory.review reviewed
              ON reviewed.card_id=planned.card_id AND reviewed.sequence=planned.sequence
            WHERE planned.plan_id=selected_plan.id;
            SELECT EXISTS(SELECT FROM content.published_lesson lesson
                          WHERE lesson.edition_id=selected_plan.activity_edition)
            INTO activity_available;
            plan_json:=jsonb_build_object(
                'id',selected_plan.id,
                'date',to_char(selected_plan.study_date,'YYYY-MM-DD'),
                'minutes',selected_plan.daily_minutes,
                'review_minutes',assigned*2,
                'assigned',assigned,
                'completed',completed,
                'activity',jsonb_build_object(
                    'edition',selected_plan.activity_edition,
                    'locale',selected_plan.activity_locale,
                    'title',selected_plan.activity_title,
                    'minutes',selected_plan.activity_minutes,
                    'reason',selected_plan.activity_reason,
                    'objective',selected_plan.activity_objective,
                    'source_id',selected_plan.activity_source,
                    'source_locale',selected_plan.activity_source_locale,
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
    RETURN jsonb_build_object(
        'today',to_char(today,'YYYY-MM-DD'),
        'options',options,
        'preferences',preference_json,
        'plan',plan_json);
END
$function$;

CREATE FUNCTION study_planner.save_daily_plan(
    session_token text,public_program uuid,version text,daily_minutes integer,
    target_date text,expected_revision integer,request_id uuid,review_limit integer,
    activity_minutes integer,requested_locale text
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
    authority record;today date;parsed_target date;internal_program text;existing_preference record;
    existing_request record;selected_activity record;new_revision integer;completed_before bigint;
    assignment_snapshot jsonb;inserted_plan uuid;
BEGIN
    SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,true);
    IF authority.status='unauthenticated' THEN RETURN 'unauthenticated';
    ELSIF authority.status='restricted' THEN RETURN 'restricted';END IF;
    IF public_program IS NULL OR version IS NULL OR btrim(version)='' OR daily_minutes IS NULL
       OR daily_minutes NOT BETWEEN 10 AND 180 OR expected_revision IS NULL OR expected_revision<0
       OR request_id IS NULL OR review_limit IS NULL OR review_limit NOT BETWEEN 0 AND 90
       OR activity_minutes IS NULL OR activity_minutes NOT BETWEEN 1 AND 180
       OR activity_minutes+review_limit*2>daily_minutes
       OR requested_locale IS NULL OR requested_locale NOT IN ('en-US','pt-BR') THEN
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
        IF to_char(parsed_target,'YYYY-MM-DD')<>target_date THEN
            RETURN 'invalid';
        END IF;
    END IF;

    PERFORM pg_advisory_xact_lock(hashtextextended(
        authority.tenant_id::text||':'||authority.learner_id::text,36));
    IF authority.expires_at<=clock_timestamp() THEN RETURN 'unauthenticated';END IF;

    SELECT request.* INTO existing_request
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
           AND existing_request.requested_locale=requested_locale THEN
            IF authority.expires_at<=clock_timestamp() THEN RETURN 'unauthenticated';END IF;
            RETURN 'replayed';
        END IF;
        RETURN 'conflict';
    END IF;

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
    today:=(clock_timestamp() AT TIME ZONE 'UTC')::date;
    IF parsed_target IS NOT NULL AND parsed_target<today THEN RETURN 'invalid';END IF;

    -- Each comparable key contributes only its latest sealed/graded owner
    -- outcome. A later success suppresses an older wrong or partial source;
    -- ungraded and expired attempts never become recommendation evidence.
    WITH theory_outcome AS (
        SELECT attempt.id,attempt.objective_id,attempt.locale,response.responded_at AS happened,
               response.result,
               row_number() OVER (
                   PARTITION BY attempt.program_id,attempt.curriculum_version,
                                attempt.objective_id,attempt.item_id,attempt.revision,attempt.locale
                   ORDER BY response.responded_at DESC,attempt.id DESC
               ) AS outcome_rank
        FROM assessment.attempt attempt
        JOIN assessment.response response ON response.attempt_id=attempt.id
        WHERE attempt.tenant_id=authority.tenant_id AND attempt.learner_id=authority.learner_id
          AND attempt.program_id=internal_program AND attempt.curriculum_version=version
    ),lab_outcome AS (
        SELECT evidence.attempt_id AS id,evidence.objective_id,source_lesson.locale,
               evidence.sealed_at AS happened,evidence.result,
               row_number() OVER (
                   PARTITION BY evidence.scenario_id,evidence.scenario_fingerprint,evidence.evaluator
                   ORDER BY evidence.sealed_at DESC,evidence.attempt_id DESC
               ) AS outcome_rank
        FROM simulation.my_practical_evidence evidence
        JOIN content.lesson source_lesson ON source_lesson.edition_id=evidence.edition_id
        WHERE evidence.program_id=internal_program AND evidence.curriculum_version=version
          AND evidence.scenario_fingerprint IS NOT NULL AND evidence.evaluator IS NOT NULL
    ),recommendation AS (
        SELECT published.edition_id,published.title,published.locale,published.objective_id,
               'practice'::text AS reason,
               outcome.id AS source_id,outcome.locale AS source_locale,outcome.happened,0 AS kind_order
        FROM theory_outcome outcome
        CROSS JOIN LATERAL (
            SELECT lesson.edition_id,lesson.title,lesson.locale,lesson.objective_id
            FROM content.published_lesson lesson
            WHERE lesson.program_id=internal_program AND lesson.curriculum_version=version
              AND lesson.objective_id=outcome.objective_id
            ORDER BY (lesson.locale=requested_locale) DESC,lesson.lesson_id COLLATE "C",lesson.revision DESC
            LIMIT 1
        ) published
        WHERE outcome.outcome_rank=1
          AND analytics.safe_u32(outcome.result->'score') IS NOT NULL
          AND analytics.safe_u32(outcome.result->'maximum')>0
          AND analytics.safe_u32(outcome.result->'score')<analytics.safe_u32(outcome.result->'maximum')
        UNION ALL
        SELECT published.edition_id,published.title,published.locale,published.objective_id,
               'lab',
               outcome.id,outcome.locale,outcome.happened,1
        FROM lab_outcome outcome
        CROSS JOIN LATERAL (
            SELECT lesson.edition_id,lesson.title,lesson.locale,lesson.objective_id
            FROM content.published_lesson lesson
            WHERE lesson.program_id=internal_program AND lesson.curriculum_version=version
              AND lesson.objective_id=outcome.objective_id
            ORDER BY (lesson.locale=requested_locale) DESC,lesson.lesson_id COLLATE "C",lesson.revision DESC
            LIMIT 1
        ) published
        WHERE outcome.outcome_rank=1
          AND analytics.safe_u32(outcome.result->'score') IS NOT NULL
          AND analytics.safe_u32(outcome.result->'maximum')>0
          AND analytics.safe_u32(outcome.result->'score')<analytics.safe_u32(outcome.result->'maximum')
    )
    SELECT candidate.* INTO selected_activity FROM recommendation candidate
    ORDER BY candidate.happened DESC,candidate.kind_order,candidate.source_id LIMIT 1;

    IF NOT FOUND THEN
        SELECT lesson.edition_id,lesson.title,lesson.locale,lesson.objective_id,
               'continue'::text AS reason,
               NULL::uuid AS source_id,NULL::text AS source_locale,
               NULL::timestamptz AS happened,2 AS kind_order
        INTO selected_activity
        FROM content.published_lesson lesson
        WHERE lesson.program_id=internal_program AND lesson.curriculum_version=version
        ORDER BY (lesson.locale=requested_locale) DESC,lesson.objective_id COLLATE "C",
                 lesson.lesson_id COLLATE "C",lesson.revision DESC
        LIMIT 1;
    END IF;
    IF NOT FOUND THEN RETURN 'not_found';END IF;

    WITH prior_completed AS MATERIALIZED (
        SELECT planned.card_id,planned.sequence,min(reviewed.reviewed_at) AS reviewed_at,
               bool_or(old_plan.program_id=internal_program
                       AND old_plan.curriculum_version=version) AS same_scope
        FROM study_planner.day_plan old_plan
        JOIN study_planner.day_review planned ON planned.plan_id=old_plan.id
        JOIN memory.review reviewed
          ON reviewed.card_id=planned.card_id AND reviewed.sequence=planned.sequence
        JOIN memory.card card ON card.id=planned.card_id
          AND card.tenant_id=authority.tenant_id AND card.learner_id=authority.learner_id
        WHERE old_plan.tenant_id=authority.tenant_id AND old_plan.learner_id=authority.learner_id
          AND old_plan.study_date=today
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
          AND due.due_at<=clock_timestamp()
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
            activity_reason,activity_objective,activity_source,activity_source_locale,activity_minutes)
        VALUES(request_id,authority.tenant_id,authority.learner_id,today,new_revision,
               internal_program,version,daily_minutes,parsed_target,selected_activity.edition_id,
               selected_activity.title,selected_activity.locale,selected_activity.reason,
               selected_activity.objective_id,selected_activity.source_id,
               selected_activity.source_locale,activity_minutes)
        ON CONFLICT(id) DO NOTHING RETURNING id INTO inserted_plan;
        IF inserted_plan IS NULL THEN
            RAISE EXCEPTION 'request collision' USING ERRCODE='P0036';
        END IF;

        INSERT INTO study_planner.day_plan_request(
            plan_id,public_program,curriculum_version,daily_minutes,target_date,
            expected_revision,review_limit,activity_minutes,requested_locale)
        VALUES(request_id,public_program,version,daily_minutes,parsed_target,
               expected_revision,review_limit,activity_minutes,requested_locale);

        -- Persist the single post-authority assignment snapshot computed above.
        -- Completed same-scope tuples preserve progress; completed tuples from
        -- every scope consume the shared daily quota without leaking into this plan.
        INSERT INTO study_planner.day_review(plan_id,card_id,sequence,ordinal)
        SELECT request_id,assignment.card_id,assignment.sequence,assignment.ordinal
        FROM jsonb_to_recordset(assignment_snapshot)
             AS assignment(card_id uuid,sequence integer,ordinal integer)
        ORDER BY assignment.ordinal;

        IF (clock_timestamp() AT TIME ZONE 'UTC')::date<>today THEN
            RAISE EXCEPTION 'study date changed' USING ERRCODE='P0038';
        END IF;
        IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
            SELECT FROM identity.session session
            WHERE session.token_hash=public.digest(session_token,'sha256')
              AND session.tenant_id=authority.tenant_id AND session.user_id=authority.learner_id
              AND session.expires_at>clock_timestamp() AND session.revoked_at IS NULL
        ) THEN
            RAISE EXCEPTION 'expired session' USING ERRCODE='P0037';
        END IF;
    EXCEPTION
        WHEN SQLSTATE 'P0036' OR unique_violation THEN
            IF authority.expires_at<=clock_timestamp() THEN RETURN 'unauthenticated';END IF;
            RETURN 'conflict';
        WHEN SQLSTATE 'P0037' THEN RETURN 'unauthenticated';
        WHEN SQLSTATE 'P0038' THEN RETURN 'invalid';
    END;
    RETURN 'saved';
END
$function$;

REVOKE ALL ON SCHEMA study_planner FROM PUBLIC;
REVOKE ALL ON study_planner.preference,study_planner.day_plan,
    study_planner.day_review,study_planner.day_plan_request FROM PUBLIC;
REVOKE ALL ON FUNCTION study_planner.reject_plan_mutation(),
    study_planner.validate_day_review_owner(),
    study_planner.read_daily_plan(text,text),
    study_planner.save_daily_plan(text,uuid,text,integer,text,integer,uuid,integer,integer,text)
FROM PUBLIC;

COMMIT;
