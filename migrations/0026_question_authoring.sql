BEGIN;

ALTER TABLE assessment.item_version
ADD COLUMN item_uuid uuid NOT NULL DEFAULT gen_random_uuid() UNIQUE;

-- Browser attribution is a private immutable snapshot. Actor identifiers are
-- deliberately not foreign keys so account deletion does not erase history.
CREATE TABLE assessment.browser_question_author_event (
    event_id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    item_uuid uuid NOT NULL UNIQUE REFERENCES assessment.item_version(item_uuid),
    actor_tenant_id uuid NOT NULL,
    actor_user_id uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);

CREATE FUNCTION assessment.reject_browser_question_author_event_mutation()
RETURNS trigger
LANGUAGE plpgsql
SET search_path=pg_catalog,pg_temp
AS $function$
BEGIN
    RAISE EXCEPTION 'browser question author events are immutable'
        USING ERRCODE='55000';
END
$function$;
CREATE TRIGGER immutable_browser_question_author_event
BEFORE UPDATE OR DELETE ON assessment.browser_question_author_event
FOR EACH ROW EXECUTE FUNCTION assessment.reject_browser_question_author_event_mutation();

-- This helper intentionally runs with invoker privileges. Browser authoring
-- functions call it as their definer; future reviewer roles must receive both
-- deliberate raw read authority and explicit EXECUTE permission.
CREATE FUNCTION assessment.private_question_material(requested_item uuid)
RETURNS jsonb
LANGUAGE sql STABLE STRICT SECURITY INVOKER
SET search_path=pg_catalog,pg_temp
AS $function$
    SELECT jsonb_build_object(
        'stem',item.stem,
        'options',item.options,
        'references',to_jsonb(item.authoritative_references),
        'correct_option_id',key.correct_option_id,
        'correct_feedback',key.correct_feedback,
        'incorrect_feedback',key.incorrect_feedback
    )
    FROM assessment.item_version item
    JOIN assessment.item_key key
      USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
    WHERE item.item_uuid=requested_item
$function$;

CREATE FUNCTION assessment.store_practice_draft(
    program text,curriculum text,objective text,item text,revision integer,
    locale text,material jsonb
)
RETURNS TABLE(status text,item_uuid uuid)
LANGUAGE plpgsql SECURITY INVOKER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    references_array text[];
    inserted_uuid uuid;
    existing_uuid uuid;
BEGIN
    IF $1 IS NULL OR $1=''
       OR $2 IS NULL OR $2=''
       OR $3 IS NULL OR $3=''
       OR $4 IS NULL OR $5 IS NULL OR $6 IS NULL
       OR jsonb_typeof($7) IS DISTINCT FROM 'object' THEN
        RETURN QUERY SELECT 'invalid'::text,NULL::uuid;
        RETURN;
    END IF;
    IF (SELECT count(*) FROM jsonb_object_keys($7))<>6
       OR jsonb_typeof($7->'stem') IS DISTINCT FROM 'string'
       OR jsonb_typeof($7->'options') IS DISTINCT FROM 'array'
       OR jsonb_typeof($7->'references') IS DISTINCT FROM 'array'
       OR jsonb_typeof($7->'correct_option_id') IS DISTINCT FROM 'string'
       OR jsonb_typeof($7->'correct_feedback') IS DISTINCT FROM 'string'
       OR jsonb_typeof($7->'incorrect_feedback') IS DISTINCT FROM 'string' THEN
        RETURN QUERY SELECT 'invalid'::text,NULL::uuid;
        RETURN;
    END IF;
    IF EXISTS (
        SELECT FROM jsonb_array_elements($7->'references') reference(value)
        WHERE jsonb_typeof(value) IS DISTINCT FROM 'string'
    ) THEN
        RETURN QUERY SELECT 'invalid'::text,NULL::uuid;
        RETURN;
    END IF;
    SELECT array_agg(value ORDER BY ordinal)
    INTO references_array
    FROM jsonb_array_elements_text($7->'references')
         WITH ORDINALITY reference(value,ordinal);
    IF NOT assessment.valid_single_choice_options($7->'options')
       OR NOT assessment.valid_authoritative_references(references_array) THEN
        RETURN QUERY SELECT 'invalid'::text,NULL::uuid;
        RETURN;
    END IF;

    BEGIN
        INSERT INTO assessment.item_version(
            program_id,curriculum_version,objective_id,item_id,revision,locale,
            stem,options,policy,authoritative_references
        ) VALUES (
            $1,$2,$3,$4,$5,$6,
            $7->>'stem',$7->'options','single-choice-exact/1',
            references_array
        )
        ON CONFLICT ON CONSTRAINT item_version_pkey DO NOTHING
        RETURNING assessment.item_version.item_uuid INTO inserted_uuid;
        IF inserted_uuid IS NOT NULL THEN
            INSERT INTO assessment.item_key(
                program_id,curriculum_version,objective_id,item_id,revision,locale,
                correct_option_id,correct_feedback,incorrect_feedback
            ) VALUES (
                $1,$2,$3,$4,$5,$6,
                $7->>'correct_option_id',$7->>'correct_feedback',
                $7->>'incorrect_feedback'
            );
        END IF;
    EXCEPTION
        WHEN check_violation OR foreign_key_violation OR not_null_violation THEN
            RETURN QUERY SELECT 'invalid'::text,NULL::uuid;
            RETURN;
    END;
    IF inserted_uuid IS NOT NULL THEN
        RETURN QUERY SELECT 'created'::text,inserted_uuid;
        RETURN;
    END IF;

    SELECT stored.item_uuid INTO existing_uuid
    FROM assessment.item_version stored
    JOIN assessment.item_key stored_key
      USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
    WHERE stored.program_id=$1
      AND stored.curriculum_version=$2
      AND stored.objective_id=$3
      AND stored.item_id=$4
      AND stored.revision=$5
      AND stored.locale=$6
      AND stored.stem=$7->>'stem'
      AND stored.options=$7->'options'
      AND stored.policy='single-choice-exact/1'
      AND stored.authoritative_references=references_array
      AND stored_key.correct_option_id=$7->>'correct_option_id'
      AND stored_key.correct_feedback=$7->>'correct_feedback'
      AND stored_key.incorrect_feedback=$7->>'incorrect_feedback';
    IF FOUND THEN
        RETURN QUERY SELECT 'replayed'::text,existing_uuid;
    ELSE
        RETURN QUERY SELECT 'conflict'::text,NULL::uuid;
    END IF;
END
$function$;

CREATE FUNCTION assessment.author_questions(session_token text,program_uuid uuid)
RETURNS TABLE(
    item_uuid uuid,curriculum_version text,objective_id text,item_id text,
    revision integer,locale text,stem text,approved boolean
)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE authority record;
BEGIN
    SELECT * INTO STRICT authority
    FROM identity.lock_platform_catalog_manager(session_token,false);
    IF authority.status<>'authorized' THEN
        RAISE EXCEPTION 'question authoring is not authorized' USING ERRCODE='42501';
    END IF;
    RETURN QUERY
    SELECT item.item_uuid,item.curriculum_version,item.objective_id,item.item_id,
           item.revision,item.locale,item.stem,
           EXISTS (
               SELECT FROM assessment.approval approval
               WHERE approval.program_id=item.program_id
                 AND approval.curriculum_version=item.curriculum_version
                 AND approval.objective_id=item.objective_id
                 AND approval.item_id=item.item_id
                 AND approval.revision=item.revision
                 AND approval.locale=item.locale
           )
    FROM catalog.program program
    JOIN assessment.item_version item ON item.program_id=program.program_id
    WHERE program.public_id=program_uuid
    ORDER BY item.curriculum_version COLLATE "C",item.objective_id COLLATE "C",
             item.item_id COLLATE "C",item.locale,item.revision DESC,item.item_uuid
    LIMIT 100;
    IF authority.expires_at<=clock_timestamp() THEN
        RAISE EXCEPTION 'question authoring is not authorized' USING ERRCODE='42501';
    END IF;
END
$function$;

CREATE FUNCTION assessment.author_question(
    session_token text,program_uuid uuid,requested_item uuid
)
RETURNS TABLE(
    item_uuid uuid,curriculum_version text,objective_id text,item_id text,
    revision integer,locale text,stem text,approved boolean,material jsonb
)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE authority record;
BEGIN
    SELECT * INTO STRICT authority
    FROM identity.lock_platform_catalog_manager(session_token,false);
    IF authority.status<>'authorized' THEN
        RAISE EXCEPTION 'question authoring is not authorized' USING ERRCODE='42501';
    END IF;
    RETURN QUERY
    SELECT item.item_uuid,item.curriculum_version,item.objective_id,item.item_id,
           item.revision,item.locale,item.stem,
           EXISTS (
               SELECT FROM assessment.approval approval
               WHERE approval.program_id=item.program_id
                 AND approval.curriculum_version=item.curriculum_version
                 AND approval.objective_id=item.objective_id
                 AND approval.item_id=item.item_id
                 AND approval.revision=item.revision
                 AND approval.locale=item.locale
           ),
           assessment.private_question_material(item.item_uuid)
    FROM catalog.program program
    JOIN assessment.item_version item ON item.program_id=program.program_id
    WHERE program.public_id=program_uuid AND item.item_uuid=requested_item;
    IF authority.expires_at<=clock_timestamp() THEN
        RAISE EXCEPTION 'question authoring is not authorized' USING ERRCODE='42501';
    END IF;
END
$function$;

CREATE FUNCTION assessment.author_store_question(
    session_token text,program_uuid uuid,curriculum text,objective text,item text,
    revision integer,locale text,material jsonb
)
RETURNS TABLE(status text,item_uuid uuid)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    authority record;
    program_code text;
    stored_status text;
    stored_uuid uuid;
    authorization_failure text := 'unauthenticated';
BEGIN
    SELECT * INTO STRICT authority
    FROM identity.lock_platform_catalog_manager(session_token,true);
    IF authority.status<>'authorized' THEN
        RETURN QUERY SELECT authority.status,NULL::uuid;
        RETURN;
    END IF;
    SELECT program.program_id INTO program_code
    FROM catalog.program program WHERE program.public_id=program_uuid;
    IF NOT FOUND THEN
        RETURN QUERY SELECT 'not_found'::text,NULL::uuid;
        RETURN;
    END IF;
    IF authority.expires_at<=clock_timestamp() THEN
        RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid;
        RETURN;
    END IF;

    BEGIN
        SELECT draft.status,draft.item_uuid INTO STRICT stored_status,stored_uuid
        FROM assessment.store_practice_draft(
            program_code,curriculum,objective,item,revision,locale,material
        ) draft;
        IF stored_status='created' THEN
            INSERT INTO assessment.browser_question_author_event(
                item_uuid,actor_tenant_id,actor_user_id
            ) VALUES (
                stored_uuid,authority.actor_tenant_id,authority.actor_user_id
            );
        END IF;

        IF authority.expires_at<=clock_timestamp() OR NOT EXISTS (
            SELECT FROM identity.session active_session
            WHERE active_session.token_hash=public.digest(session_token,'sha256')
              AND active_session.tenant_id=authority.actor_tenant_id
              AND active_session.user_id=authority.actor_user_id
              AND active_session.expires_at>clock_timestamp()
              AND active_session.revoked_at IS NULL
        ) THEN
            RAISE EXCEPTION 'question author session expired' USING ERRCODE='P0026';
        END IF;
        IF NOT EXISTS (
            SELECT FROM identity.platform_catalog_manager manager
            WHERE manager.tenant_id=authority.actor_tenant_id
              AND manager.user_id=authority.actor_user_id
        ) THEN
            authorization_failure := 'forbidden';
            RAISE EXCEPTION 'question author authority revoked' USING ERRCODE='P0026';
        END IF;
    EXCEPTION WHEN SQLSTATE 'P0026' THEN
        RETURN QUERY SELECT authorization_failure,NULL::uuid;
        RETURN;
    END;
    RETURN QUERY SELECT stored_status,stored_uuid;
END
$function$;

REVOKE ALL ON assessment.browser_question_author_event FROM PUBLIC;
REVOKE ALL ON FUNCTION
    assessment.reject_browser_question_author_event_mutation(),
    assessment.private_question_material(uuid),
    assessment.store_practice_draft(text,text,text,text,integer,text,jsonb),
    assessment.author_questions(text,uuid),
    assessment.author_question(text,uuid,uuid),
    assessment.author_store_question(text,uuid,text,text,text,integer,text,jsonb)
FROM PUBLIC;

COMMIT;
