BEGIN;

CREATE SCHEMA examination;

CREATE TABLE examination.blueprint (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    program_id text NOT NULL,
    curriculum_version text NOT NULL,
    locale text NOT NULL CHECK(locale IN ('en-US','pt-BR')),
    title text NOT NULL CHECK(length(btrim(title)) BETWEEN 1 AND 512),
    duration_seconds integer NOT NULL CHECK(duration_seconds BETWEEN 1 AND 14400),
    scoring_policy text NOT NULL DEFAULT 'fixed-single-choice-sum/1'
        CHECK(scoring_policy='fixed-single-choice-sum/1'),
    available boolean NOT NULL DEFAULT false,
    FOREIGN KEY(program_id,curriculum_version)
        REFERENCES curriculum.inventory(program_id,version)
);

CREATE TABLE examination.blueprint_item (
    blueprint_id uuid NOT NULL REFERENCES examination.blueprint(id) ON DELETE CASCADE,
    ordinal integer NOT NULL CHECK(ordinal BETWEEN 1 AND 50),
    item_uuid uuid NOT NULL REFERENCES assessment.item_version(item_uuid),
    PRIMARY KEY(blueprint_id,ordinal),
    UNIQUE(blueprint_id,item_uuid)
);

CREATE TABLE examination.blueprint_release (
    blueprint_id uuid PRIMARY KEY REFERENCES examination.blueprint(id),
    released_at timestamptz NOT NULL DEFAULT clock_timestamp()
);

CREATE FUNCTION examination.record_blueprint_release()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
    IF NEW.available THEN
        INSERT INTO examination.blueprint_release(blueprint_id)
        VALUES(NEW.id) ON CONFLICT(blueprint_id) DO NOTHING;
    END IF;
    RETURN NEW;
END
$function$;

CREATE TABLE examination.attempt (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    blueprint_id uuid NOT NULL REFERENCES examination.blueprint(id),
    tenant_id uuid NOT NULL,
    learner_id uuid NOT NULL,
    title text NOT NULL,
    locale text NOT NULL CHECK(locale IN ('en-US','pt-BR')),
    duration_seconds integer NOT NULL CHECK(duration_seconds BETWEEN 1 AND 14400),
    scoring_policy text NOT NULL CHECK(scoring_policy='fixed-single-choice-sum/1'),
    started_at timestamptz NOT NULL,
    deadline_at timestamptz NOT NULL CHECK(deadline_at>started_at),
    state text NOT NULL DEFAULT 'active' CHECK(state IN ('active','submitted')),
    result jsonb,
    submitted_at timestamptz,
    prepared_xid xid8,
    UNIQUE(blueprint_id,tenant_id,learner_id),
    FOREIGN KEY(tenant_id,learner_id)
        REFERENCES identity.membership(tenant_id,user_id) ON DELETE CASCADE,
    CHECK((state='active' AND result IS NULL AND submitted_at IS NULL)
       OR (state='submitted' AND result IS NOT NULL AND submitted_at IS NOT NULL))
);
CREATE INDEX examination_attempt_owner
ON examination.attempt(tenant_id,learner_id,started_at DESC);

CREATE TABLE examination.attempt_item (
    attempt_id uuid NOT NULL REFERENCES examination.attempt(id) ON DELETE CASCADE,
    ordinal integer NOT NULL CHECK(ordinal BETWEEN 1 AND 50),
    item_uuid uuid NOT NULL,
    prompt_id text NOT NULL,
    prompt_revision integer NOT NULL CHECK(prompt_revision>0),
    stem text NOT NULL,
    options jsonb NOT NULL CHECK(assessment.valid_single_choice_options(options)),
    correct_option_id text NOT NULL,
    correct_feedback text NOT NULL,
    incorrect_feedback text NOT NULL,
    selected_option text,
    flagged boolean NOT NULL DEFAULT false,
    answer_revision integer NOT NULL DEFAULT 0 CHECK(answer_revision>=0),
    PRIMARY KEY(attempt_id,ordinal)
);

CREATE FUNCTION examination.lock_learner_session(session_token text,write_access boolean)
RETURNS TABLE(status text,tenant_id uuid,learner_id uuid,expires_at timestamptz)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE selected_tenant uuid; selected_learner uuid; selected_expiry timestamptz;
BEGIN
    IF session_token IS NULL OR octet_length(session_token)<>64
       OR session_token !~ '^[0-9A-Fa-f]{64}$' THEN
        RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid,NULL::uuid,NULL::timestamptz;
        RETURN;
    END IF;
    IF write_access THEN
        SELECT session.tenant_id,session.user_id,session.expires_at
        INTO selected_tenant,selected_learner,selected_expiry
        FROM identity.session session
        WHERE session.token_hash=public.digest(session_token,'sha256')
          AND session.expires_at>clock_timestamp() AND session.revoked_at IS NULL FOR UPDATE;
    ELSE
        SELECT session.tenant_id,session.user_id,session.expires_at
        INTO selected_tenant,selected_learner,selected_expiry
        FROM identity.session session
        WHERE session.token_hash=public.digest(session_token,'sha256')
          AND session.expires_at>clock_timestamp() AND session.revoked_at IS NULL FOR SHARE;
    END IF;
    IF NOT FOUND OR selected_expiry<=clock_timestamp() THEN
        RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid,NULL::uuid,NULL::timestamptz;
        RETURN;
    END IF;
    RETURN QUERY SELECT 'authenticated'::text,selected_tenant,selected_learner,selected_expiry;
END
$function$;

CREATE FUNCTION examination.list_blueprints(session_token text,language text)
RETURNS TABLE(
    blueprint_id uuid,title text,program_name text,duration_seconds integer,
    item_count bigint,attempt_id uuid
)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
    SELECT * INTO STRICT authority FROM examination.lock_learner_session(session_token,false);
    IF authority.status<>'authenticated' THEN
        RAISE EXCEPTION 'examination access is not authorized' USING ERRCODE='42501';
    END IF;
    IF language IS NULL OR language NOT IN ('en-US','pt-BR') THEN RETURN; END IF;
    RETURN QUERY
    SELECT blueprint.id,blueprint.title,program.name,blueprint.duration_seconds,
           CASE WHEN owned.id IS NULL THEN
               (SELECT count(*) FROM examination.blueprint_item recipe
                WHERE recipe.blueprint_id=blueprint.id)
           ELSE
               (SELECT count(*) FROM examination.attempt_item snapshot
                WHERE snapshot.attempt_id=owned.id)
           END,
           owned.id
    FROM examination.blueprint blueprint
    JOIN catalog.program program ON program.program_id=blueprint.program_id
    LEFT JOIN examination.attempt owned
      ON owned.blueprint_id=blueprint.id
     AND owned.tenant_id=authority.tenant_id AND owned.learner_id=authority.learner_id
    WHERE blueprint.locale=language
      AND ((blueprint.available AND program.listed) OR owned.id IS NOT NULL)
    ORDER BY blueprint.title COLLATE "C",blueprint.id;
    IF authority.expires_at<=clock_timestamp() THEN
        RAISE EXCEPTION 'examination access is not authorized' USING ERRCODE='42501';
    END IF;
END
$function$;

CREATE FUNCTION examination.start_attempt(session_token text,requested_blueprint uuid)
RETURNS TABLE(status text,attempt_id uuid)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
    authority record; blueprint_record record; existing_attempt uuid;
    recipe_count integer; first_ordinal integer; last_ordinal integer; valid_count integer;
    started_clock timestamptz; created_attempt uuid;
BEGIN
    SELECT * INTO STRICT authority FROM examination.lock_learner_session(session_token,true);
    IF authority.status<>'authenticated' THEN
        RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN;
    END IF;
    IF requested_blueprint IS NULL THEN
        RETURN QUERY SELECT 'invalid'::text,NULL::uuid; RETURN;
    END IF;
    PERFORM pg_advisory_xact_lock(hashtextextended(
        requested_blueprint::text||':'||authority.tenant_id::text||':'||authority.learner_id::text,28
    ));
    IF authority.expires_at<=clock_timestamp() THEN
        RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN;
    END IF;
    SELECT attempt.id INTO existing_attempt FROM examination.attempt attempt
    WHERE attempt.blueprint_id=requested_blueprint
      AND attempt.tenant_id=authority.tenant_id AND attempt.learner_id=authority.learner_id
    FOR UPDATE;
    IF FOUND THEN
        IF authority.expires_at<=clock_timestamp() THEN
            RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid;
        ELSE
            RETURN QUERY SELECT 'replayed'::text,existing_attempt;
        END IF;
        RETURN;
    END IF;

    SELECT blueprint.*,program.listed INTO blueprint_record
    FROM examination.blueprint blueprint
    JOIN catalog.program program ON program.program_id=blueprint.program_id
    WHERE blueprint.id=requested_blueprint FOR SHARE OF blueprint,program;
    IF authority.expires_at<=clock_timestamp() THEN
        RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN;
    END IF;
    IF NOT FOUND OR NOT blueprint_record.available OR NOT blueprint_record.listed THEN
        RETURN QUERY SELECT 'not_found'::text,NULL::uuid; RETURN;
    END IF;
    SELECT count(*),min(recipe.ordinal),max(recipe.ordinal)
    INTO recipe_count,first_ordinal,last_ordinal
    FROM examination.blueprint_item recipe WHERE recipe.blueprint_id=requested_blueprint;
    IF recipe_count NOT BETWEEN 1 AND 50 OR first_ordinal<>1 OR last_ordinal<>recipe_count THEN
        RETURN QUERY SELECT 'invalid'::text,NULL::uuid; RETURN;
    END IF;

    PERFORM recipe.ordinal
    FROM examination.blueprint_item recipe
    JOIN assessment.item_version item ON item.item_uuid=recipe.item_uuid
    JOIN assessment.item_key answer_key
      USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
    JOIN assessment.approval approval
      USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
    WHERE recipe.blueprint_id=requested_blueprint
      AND item.program_id=blueprint_record.program_id
      AND item.curriculum_version=blueprint_record.curriculum_version
      AND item.locale=blueprint_record.locale
    ORDER BY recipe.ordinal FOR SHARE OF recipe,item,answer_key,approval;
    GET DIAGNOSTICS valid_count=ROW_COUNT;
    IF authority.expires_at<=clock_timestamp() THEN
        RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN;
    END IF;
    IF valid_count<>recipe_count THEN
        RETURN QUERY SELECT 'invalid'::text,NULL::uuid; RETURN;
    END IF;

    BEGIN
        started_clock := clock_timestamp();
        INSERT INTO examination.attempt(
            blueprint_id,tenant_id,learner_id,title,locale,duration_seconds,scoring_policy,
            started_at,deadline_at
        ) VALUES (
            requested_blueprint,authority.tenant_id,authority.learner_id,
            blueprint_record.title,blueprint_record.locale,blueprint_record.duration_seconds,
            blueprint_record.scoring_policy,started_clock,
            started_clock+make_interval(secs=>blueprint_record.duration_seconds)
        ) RETURNING id INTO created_attempt;
        INSERT INTO examination.attempt_item(
            attempt_id,ordinal,item_uuid,prompt_id,prompt_revision,stem,options,
            correct_option_id,correct_feedback,incorrect_feedback
        )
        SELECT created_attempt,recipe.ordinal,item.item_uuid,item.item_id,item.revision,
               item.stem,item.options,answer_key.correct_option_id,
               answer_key.correct_feedback,answer_key.incorrect_feedback
        FROM examination.blueprint_item recipe
        JOIN assessment.item_version item ON item.item_uuid=recipe.item_uuid
        JOIN assessment.item_key answer_key
          USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
        WHERE recipe.blueprint_id=requested_blueprint ORDER BY recipe.ordinal;
        IF authority.expires_at<=clock_timestamp() OR NOT EXISTS (
            SELECT FROM identity.session session
            WHERE session.token_hash=public.digest(session_token,'sha256')
              AND session.tenant_id=authority.tenant_id AND session.user_id=authority.learner_id
              AND session.expires_at>clock_timestamp() AND session.revoked_at IS NULL
        ) THEN
            RAISE EXCEPTION 'learner session expired' USING ERRCODE='P0028';
        END IF;
    EXCEPTION WHEN SQLSTATE 'P0028' THEN
        RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN;
    END;
    RETURN QUERY SELECT 'created'::text,created_attempt;
END
$function$;

CREATE FUNCTION examination.read_attempt(session_token text,requested_attempt uuid)
RETURNS TABLE(title text,locale text,remaining_seconds integer,state text,items jsonb,result jsonb)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
    authority record; selected_attempt examination.attempt%ROWTYPE;
    visible_state text; visible_remaining integer; visible_items jsonb;
BEGIN
    SELECT * INTO STRICT authority FROM examination.lock_learner_session(session_token,false);
    IF authority.status<>'authenticated' THEN
        RAISE EXCEPTION 'examination access is not authorized' USING ERRCODE='42501';
    END IF;
    SELECT attempt.* INTO selected_attempt FROM examination.attempt attempt
    WHERE attempt.id=requested_attempt
      AND attempt.tenant_id=authority.tenant_id AND attempt.learner_id=authority.learner_id;
    IF NOT FOUND THEN RETURN; END IF;
    visible_state := CASE WHEN selected_attempt.state='submitted' THEN 'submitted'
        WHEN selected_attempt.deadline_at<=clock_timestamp() THEN 'expired' ELSE 'active' END;
    visible_remaining := greatest(
        0,ceil(extract(epoch FROM selected_attempt.deadline_at-clock_timestamp()))::integer
    );
    SELECT jsonb_agg(jsonb_build_object(
        'ordinal',snapshot.ordinal,'stem',snapshot.stem,'options',snapshot.options,
        'selected',snapshot.selected_option,'flagged',snapshot.flagged,
        'revision',snapshot.answer_revision
    ) ORDER BY snapshot.ordinal)
    INTO visible_items FROM examination.attempt_item snapshot
    WHERE snapshot.attempt_id=selected_attempt.id;
    RETURN QUERY SELECT selected_attempt.title,selected_attempt.locale,visible_remaining,
        visible_state,visible_items,
        CASE WHEN visible_state='submitted' THEN selected_attempt.result ELSE NULL::jsonb END;
    IF authority.expires_at<=clock_timestamp() THEN
        RAISE EXCEPTION 'examination access is not authorized' USING ERRCODE='42501';
    END IF;
END
$function$;

CREATE FUNCTION examination.save_answer(
    session_token text,requested_attempt uuid,requested_ordinal integer,
    expected_revision integer,selected text,flagged boolean
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
    authority record; selected_attempt examination.attempt%ROWTYPE;
    selected_item examination.attempt_item%ROWTYPE; outcome text;
BEGIN
    SELECT * INTO STRICT authority FROM examination.lock_learner_session(session_token,true);
    IF authority.status<>'authenticated' THEN RETURN 'unauthenticated'; END IF;
    IF requested_attempt IS NULL OR requested_ordinal IS NULL
       OR requested_ordinal NOT BETWEEN 1 AND 50
       OR expected_revision IS NULL OR expected_revision<0 OR flagged IS NULL THEN
        RETURN 'invalid';
    END IF;
    BEGIN
        SELECT attempt.* INTO selected_attempt FROM examination.attempt attempt
        WHERE attempt.id=requested_attempt
          AND attempt.tenant_id=authority.tenant_id AND attempt.learner_id=authority.learner_id
        FOR UPDATE;
        IF NOT FOUND THEN outcome := 'not_found';
        ELSIF authority.expires_at<=clock_timestamp() THEN
            RAISE EXCEPTION 'learner session expired' USING ERRCODE='P0028';
        ELSIF selected_attempt.state='submitted' THEN outcome := 'submitted';
        ELSIF selected_attempt.deadline_at<=clock_timestamp() THEN outcome := 'expired';
        ELSE
            SELECT snapshot.* INTO selected_item FROM examination.attempt_item snapshot
            WHERE snapshot.attempt_id=selected_attempt.id AND snapshot.ordinal=requested_ordinal
            FOR UPDATE;
            IF selected_attempt.deadline_at<=clock_timestamp() THEN outcome := 'expired';
            ELSIF NOT FOUND OR (selected IS NOT NULL AND NOT EXISTS (
                SELECT FROM jsonb_array_elements(selected_item.options) entry(option)
                WHERE option->>'id'=selected
            )) THEN outcome := 'invalid';
            ELSIF selected_item.selected_option IS NOT DISTINCT FROM selected
               AND selected_item.flagged=flagged THEN outcome := 'replayed';
            ELSIF selected_item.answer_revision<>expected_revision THEN outcome := 'stale';
            ELSE
                UPDATE examination.attempt_item snapshot
                SET selected_option=$5,flagged=$6,
                    answer_revision=snapshot.answer_revision+1
                WHERE snapshot.attempt_id=selected_attempt.id
                  AND snapshot.ordinal=requested_ordinal;
                IF selected_attempt.deadline_at<=clock_timestamp() THEN
                    RAISE EXCEPTION 'examination deadline elapsed' USING ERRCODE='P0029';
                END IF;
                outcome := 'saved';
            END IF;
        END IF;
        IF authority.expires_at<=clock_timestamp() OR NOT EXISTS (
            SELECT FROM identity.session session
            WHERE session.token_hash=public.digest(session_token,'sha256')
              AND session.tenant_id=authority.tenant_id AND session.user_id=authority.learner_id
              AND session.expires_at>clock_timestamp() AND session.revoked_at IS NULL
        ) THEN RAISE EXCEPTION 'learner session expired' USING ERRCODE='P0028'; END IF;
    EXCEPTION
        WHEN SQLSTATE 'P0028' THEN RETURN 'unauthenticated';
        WHEN SQLSTATE 'P0029' THEN RETURN 'expired';
    END;
    RETURN outcome;
END
$function$;
CREATE TRIGGER record_blueprint_release
AFTER INSERT OR UPDATE OF available ON examination.blueprint
FOR EACH ROW EXECUTE FUNCTION examination.record_blueprint_release();

CREATE FUNCTION examination.protect_released_blueprint()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
    IF EXISTS (SELECT FROM examination.blueprint_release release
               WHERE release.blueprint_id=OLD.id) THEN
        IF TG_OP='DELETE' THEN
            RAISE EXCEPTION 'released examination blueprints cannot be deleted'
                USING ERRCODE='55000';
        END IF;
        IF NEW.id IS DISTINCT FROM OLD.id
           OR NEW.program_id IS DISTINCT FROM OLD.program_id
           OR NEW.curriculum_version IS DISTINCT FROM OLD.curriculum_version
           OR NEW.locale IS DISTINCT FROM OLD.locale
           OR NEW.title IS DISTINCT FROM OLD.title
           OR NEW.duration_seconds IS DISTINCT FROM OLD.duration_seconds
           OR NEW.scoring_policy IS DISTINCT FROM OLD.scoring_policy THEN
            RAISE EXCEPTION 'released examination blueprint identity is immutable'
                USING ERRCODE='55000';
        END IF;
    END IF;
    RETURN CASE WHEN TG_OP='DELETE' THEN OLD ELSE NEW END;
END
$function$;
CREATE TRIGGER protect_released_blueprint
BEFORE UPDATE OR DELETE ON examination.blueprint
FOR EACH ROW EXECUTE FUNCTION examination.protect_released_blueprint();

CREATE FUNCTION examination.protect_released_blueprint_item()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
DECLARE selected_blueprint uuid;
BEGIN
    IF TG_OP='UPDATE' AND NEW.blueprint_id IS DISTINCT FROM OLD.blueprint_id THEN
        RAISE EXCEPTION 'move examination items with delete and insert' USING ERRCODE='55000';
    END IF;
    selected_blueprint := CASE WHEN TG_OP='DELETE' THEN OLD.blueprint_id ELSE NEW.blueprint_id END;
    -- UPDATE/DELETE already own the child row before this trigger runs. Reject
    -- released recipes before requesting the parent lock, avoiding a cycle
    -- with start_attempt's parent-then-child lock order.
    IF EXISTS (SELECT FROM examination.blueprint_release release
               WHERE release.blueprint_id=selected_blueprint) THEN
        RAISE EXCEPTION 'released examination blueprint recipe is immutable'
            USING ERRCODE='55000';
    END IF;
    PERFORM FROM examination.blueprint blueprint
    WHERE blueprint.id=selected_blueprint FOR UPDATE;
    -- A concurrent first release may have been invisible before the parent
    -- wait; this second check closes that race.
    IF EXISTS (SELECT FROM examination.blueprint_release release
               WHERE release.blueprint_id=selected_blueprint) THEN
        RAISE EXCEPTION 'released examination blueprint recipe is immutable'
            USING ERRCODE='55000';
    END IF;
    RETURN CASE WHEN TG_OP='DELETE' THEN OLD ELSE NEW END;
END
$function$;
CREATE TRIGGER protect_released_blueprint_item
BEFORE INSERT OR UPDATE OR DELETE ON examination.blueprint_item
FOR EACH ROW EXECUTE FUNCTION examination.protect_released_blueprint_item();

CREATE FUNCTION examination.protect_attempt_snapshot()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.blueprint_id IS DISTINCT FROM OLD.blueprint_id
       OR NEW.tenant_id IS DISTINCT FROM OLD.tenant_id
       OR NEW.learner_id IS DISTINCT FROM OLD.learner_id
       OR NEW.title IS DISTINCT FROM OLD.title OR NEW.locale IS DISTINCT FROM OLD.locale
       OR NEW.duration_seconds IS DISTINCT FROM OLD.duration_seconds
       OR NEW.scoring_policy IS DISTINCT FROM OLD.scoring_policy
       OR NEW.started_at IS DISTINCT FROM OLD.started_at
       OR NEW.deadline_at IS DISTINCT FROM OLD.deadline_at THEN
        RAISE EXCEPTION 'examination attempt snapshot is immutable' USING ERRCODE='55000';
    END IF;
    RETURN NEW;
END
$function$;
CREATE TRIGGER protect_attempt_snapshot BEFORE UPDATE ON examination.attempt
FOR EACH ROW EXECUTE FUNCTION examination.protect_attempt_snapshot();

CREATE FUNCTION examination.protect_attempt_item_snapshot()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
    IF NEW.attempt_id IS DISTINCT FROM OLD.attempt_id OR NEW.ordinal IS DISTINCT FROM OLD.ordinal
       OR NEW.item_uuid IS DISTINCT FROM OLD.item_uuid OR NEW.prompt_id IS DISTINCT FROM OLD.prompt_id
       OR NEW.prompt_revision IS DISTINCT FROM OLD.prompt_revision OR NEW.stem IS DISTINCT FROM OLD.stem
       OR NEW.options IS DISTINCT FROM OLD.options
       OR NEW.correct_option_id IS DISTINCT FROM OLD.correct_option_id
       OR NEW.correct_feedback IS DISTINCT FROM OLD.correct_feedback
       OR NEW.incorrect_feedback IS DISTINCT FROM OLD.incorrect_feedback THEN
        RAISE EXCEPTION 'examination item snapshot is immutable' USING ERRCODE='55000';
    END IF;
    RETURN NEW;
END
$function$;
CREATE TRIGGER protect_attempt_item_snapshot BEFORE UPDATE ON examination.attempt_item
FOR EACH ROW EXECUTE FUNCTION examination.protect_attempt_item_snapshot();

CREATE FUNCTION examination.prepare_submission(session_token text,requested_attempt uuid)
RETURNS TABLE(status text,inputs jsonb)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; selected_attempt examination.attempt%ROWTYPE; grading_inputs jsonb;
BEGIN
    SELECT * INTO STRICT authority FROM examination.lock_learner_session(session_token,true);
    IF authority.status<>'authenticated' THEN
        RETURN QUERY SELECT 'unauthenticated'::text,NULL::jsonb; RETURN;
    END IF;
    BEGIN
        SELECT attempt.* INTO selected_attempt FROM examination.attempt attempt
        WHERE attempt.id=requested_attempt
          AND attempt.tenant_id=authority.tenant_id AND attempt.learner_id=authority.learner_id
        FOR UPDATE;
        IF NOT FOUND THEN RETURN QUERY SELECT 'not_found'::text,NULL::jsonb; RETURN; END IF;
        IF authority.expires_at<=clock_timestamp() THEN
            RAISE EXCEPTION 'learner session expired' USING ERRCODE='P0028';
        END IF;
        IF selected_attempt.state='submitted' THEN
            RETURN QUERY SELECT 'replayed'::text,NULL::jsonb; RETURN;
        END IF;
        SELECT jsonb_agg(jsonb_build_object(
            'ordinal',snapshot.ordinal,'prompt_id',snapshot.prompt_id,
            'stem',snapshot.stem,'options',snapshot.options,
            'correct_option_id',snapshot.correct_option_id,
            'correct_feedback',snapshot.correct_feedback,
            'incorrect_feedback',snapshot.incorrect_feedback,
            'selected',snapshot.selected_option
        ) ORDER BY snapshot.ordinal)
        INTO grading_inputs FROM examination.attempt_item snapshot
        WHERE snapshot.attempt_id=selected_attempt.id;
        UPDATE examination.attempt attempt SET prepared_xid=pg_current_xact_id()
        WHERE attempt.id=selected_attempt.id;
        IF authority.expires_at<=clock_timestamp() OR NOT EXISTS (
            SELECT FROM identity.session session
            WHERE session.token_hash=public.digest(session_token,'sha256')
              AND session.tenant_id=authority.tenant_id AND session.user_id=authority.learner_id
              AND session.expires_at>clock_timestamp() AND session.revoked_at IS NULL
        ) THEN RAISE EXCEPTION 'learner session expired' USING ERRCODE='P0028'; END IF;
        RETURN QUERY SELECT 'ready'::text,grading_inputs;
    EXCEPTION WHEN SQLSTATE 'P0028' THEN
        RETURN QUERY SELECT 'unauthenticated'::text,NULL::jsonb;
    END;
END
$function$;

CREATE FUNCTION examination.valid_submission_result(requested_attempt uuid,candidate jsonb)
RETURNS boolean LANGUAGE plpgsql STABLE SECURITY INVOKER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
    result_item jsonb; snapshot examination.attempt_item%ROWTYPE;
    expected_items integer; seen_ordinals integer[] := ARRAY[]::integer[];
    item_ordinal numeric; item_earned numeric; result_score numeric; result_maximum numeric;
    earned_total numeric := 0; correct_text text; selected_text text;
BEGIN
    IF jsonb_typeof(candidate) IS DISTINCT FROM 'object' THEN RETURN false; END IF;
    IF octet_length(candidate::text) NOT BETWEEN 2 AND 2097152 THEN RETURN false; END IF;
    IF NOT (candidate ?& ARRAY['score','maximum','items'])
       OR (SELECT count(*) FROM jsonb_object_keys(candidate))<>3
       OR jsonb_typeof(candidate->'score') IS DISTINCT FROM 'number'
       OR jsonb_typeof(candidate->'maximum') IS DISTINCT FROM 'number'
       OR jsonb_typeof(candidate->'items') IS DISTINCT FROM 'array' THEN RETURN false; END IF;
    result_score := (candidate->>'score')::numeric;
    result_maximum := (candidate->>'maximum')::numeric;
    IF result_score<>trunc(result_score) OR result_maximum<>trunc(result_maximum)
       OR result_score NOT BETWEEN 0 AND 4294967295
       OR result_maximum NOT BETWEEN 0 AND 4294967295
       OR result_score>result_maximum THEN RETURN false; END IF;
    SELECT count(*) INTO expected_items FROM examination.attempt_item item
    WHERE item.attempt_id=requested_attempt;
    IF jsonb_array_length(candidate->'items')<>expected_items
       OR result_maximum<>expected_items THEN RETURN false; END IF;

    FOR result_item IN SELECT value FROM jsonb_array_elements(candidate->'items') LOOP
        IF jsonb_typeof(result_item) IS DISTINCT FROM 'object'
           OR NOT (result_item ?& ARRAY['ordinal','stem','selected','correct','earned','feedback'])
           OR (SELECT count(*) FROM jsonb_object_keys(result_item))<>6
           OR jsonb_typeof(result_item->'ordinal') IS DISTINCT FROM 'number'
           OR jsonb_typeof(result_item->'stem') IS DISTINCT FROM 'string'
           OR jsonb_typeof(result_item->'correct') IS DISTINCT FROM 'string'
           OR jsonb_typeof(result_item->'earned') IS DISTINCT FROM 'number'
           OR (jsonb_typeof(result_item->'selected') IS DISTINCT FROM 'string'
               AND jsonb_typeof(result_item->'selected') IS DISTINCT FROM 'null')
           OR (jsonb_typeof(result_item->'feedback') IS DISTINCT FROM 'string'
               AND jsonb_typeof(result_item->'feedback') IS DISTINCT FROM 'null') THEN RETURN false; END IF;
        IF (jsonb_typeof(result_item->'selected')='string'
            AND length(result_item->>'selected')>8192)
           OR (jsonb_typeof(result_item->'feedback')='string'
               AND length(result_item->>'feedback')>16384) THEN RETURN false; END IF;
        item_ordinal := (result_item->>'ordinal')::numeric;
        item_earned := (result_item->>'earned')::numeric;
        IF item_ordinal<>trunc(item_ordinal) OR item_ordinal NOT BETWEEN 1 AND 50
           OR item_earned<>trunc(item_earned) OR item_earned NOT BETWEEN 0 AND 1
           OR item_ordinal::integer=ANY(seen_ordinals) THEN RETURN false; END IF;
        SELECT item.* INTO snapshot FROM examination.attempt_item item
        WHERE item.attempt_id=requested_attempt AND item.ordinal=item_ordinal::integer;
        IF NOT FOUND OR result_item->>'stem'<>snapshot.stem THEN RETURN false; END IF;
        selected_text := NULL;
        IF snapshot.selected_option IS NOT NULL THEN
            SELECT option->>'text' INTO selected_text
            FROM jsonb_array_elements(snapshot.options) entry(option)
            WHERE option->>'id'=snapshot.selected_option;
            IF selected_text IS NULL THEN RETURN false; END IF;
        END IF;
        IF (CASE WHEN jsonb_typeof(result_item->'selected')='null' THEN NULL
                 ELSE result_item->>'selected' END)
           IS DISTINCT FROM selected_text THEN RETURN false; END IF;
        SELECT option->>'text' INTO correct_text
        FROM jsonb_array_elements(snapshot.options) entry(option)
        WHERE option->>'id'=snapshot.correct_option_id;
        IF correct_text IS NULL OR result_item->>'correct'<>correct_text THEN RETURN false; END IF;
        seen_ordinals := array_append(seen_ordinals,item_ordinal::integer);
        earned_total := earned_total+item_earned;
    END LOOP;
    RETURN cardinality(seen_ordinals)=expected_items AND result_score=earned_total;
EXCEPTION WHEN numeric_value_out_of_range OR invalid_text_representation THEN RETURN false;
END
$function$;

CREATE FUNCTION examination.finish_submission(
    session_token text,requested_attempt uuid,graded_result jsonb
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; selected_attempt examination.attempt%ROWTYPE; outcome text;
BEGIN
    SELECT * INTO STRICT authority FROM examination.lock_learner_session(session_token,true);
    IF authority.status<>'authenticated' THEN RETURN 'unauthenticated'; END IF;
    BEGIN
        SELECT attempt.* INTO selected_attempt FROM examination.attempt attempt
        WHERE attempt.id=requested_attempt
          AND attempt.tenant_id=authority.tenant_id AND attempt.learner_id=authority.learner_id
        FOR UPDATE;
        IF NOT FOUND THEN outcome := 'not_found';
        ELSIF authority.expires_at<=clock_timestamp() THEN
            RAISE EXCEPTION 'learner session expired' USING ERRCODE='P0028';
        ELSIF selected_attempt.state='submitted' THEN
            outcome := CASE WHEN selected_attempt.result=graded_result THEN 'replayed' ELSE 'conflict' END;
        ELSIF NOT examination.valid_submission_result(selected_attempt.id,graded_result) THEN
            outcome := 'invalid';
        ELSIF selected_attempt.prepared_xid IS DISTINCT FROM pg_current_xact_id() THEN
            outcome := 'invalid';
        ELSE
            UPDATE examination.attempt attempt
            SET state='submitted',result=graded_result,
                submitted_at=clock_timestamp(),prepared_xid=NULL
            WHERE attempt.id=selected_attempt.id;
            outcome := 'submitted';
        END IF;
        IF authority.expires_at<=clock_timestamp() OR NOT EXISTS (
            SELECT FROM identity.session session
            WHERE session.token_hash=public.digest(session_token,'sha256')
              AND session.tenant_id=authority.tenant_id AND session.user_id=authority.learner_id
              AND session.expires_at>clock_timestamp() AND session.revoked_at IS NULL
        ) THEN RAISE EXCEPTION 'learner session expired' USING ERRCODE='P0028'; END IF;
    EXCEPTION WHEN SQLSTATE 'P0028' THEN RETURN 'unauthenticated'; END;
    RETURN outcome;
END
$function$;

REVOKE ALL ON SCHEMA examination FROM PUBLIC;
REVOKE ALL ON examination.blueprint,examination.blueprint_item,
    examination.blueprint_release,examination.attempt,examination.attempt_item FROM PUBLIC;
REVOKE ALL ON FUNCTION
    examination.record_blueprint_release(),examination.protect_released_blueprint(),
    examination.protect_released_blueprint_item(),examination.protect_attempt_snapshot(),
    examination.protect_attempt_item_snapshot(),examination.lock_learner_session(text,boolean),
    examination.list_blueprints(text,text),examination.start_attempt(text,uuid),
    examination.read_attempt(text,uuid),
    examination.save_answer(text,uuid,integer,integer,text,boolean),
    examination.prepare_submission(text,uuid),
    examination.valid_submission_result(uuid,jsonb),
    examination.finish_submission(text,uuid,jsonb)
FROM PUBLIC;

COMMIT;

