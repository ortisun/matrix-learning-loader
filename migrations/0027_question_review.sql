BEGIN;

-- This is browser attribution only. Canonical assessment.approval and its
-- legacy reviewer identity remain the authority for learner eligibility.
CREATE TABLE assessment.browser_question_review_event (
    event_id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    item_uuid uuid NOT NULL UNIQUE REFERENCES assessment.item_version(item_uuid),
    actor_tenant_id uuid NOT NULL,
    actor_user_id uuid NOT NULL,
    material_digest text NOT NULL CHECK(material_digest ~ '^[0-9a-f]{64}$'),
    rationale text NOT NULL CHECK(
        length(rationale) BETWEEN 1 AND 2000
        AND length(btrim(rationale,E' \t\n\r'))>0
        AND translate(rationale,E'\n\r\t','') !~ '[[:cntrl:]]'
    ),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);

CREATE FUNCTION assessment.reject_question_review_event_mutation()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
    RAISE EXCEPTION 'question review events are immutable' USING ERRCODE='55000';
END
$function$;
CREATE TRIGGER immutable_question_review_event
BEFORE UPDATE OR DELETE ON assessment.browser_question_review_event
FOR EACH ROW EXECUTE FUNCTION assessment.reject_question_review_event_mutation();

-- This helper cannot bypass table privileges. No browser/learner grant exposes
-- an unscoped fingerprint of the answer key or private feedback.
CREATE FUNCTION assessment.question_material_digest(requested_item uuid)
RETURNS text LANGUAGE sql STABLE SECURITY INVOKER
SET search_path=pg_catalog,pg_temp AS $function$
    SELECT encode(public.digest(convert_to(jsonb_build_object(
        'item_uuid',question.item_uuid,'program',question.program_id,
        'curriculum',question.curriculum_version,'objective',question.objective_id,
        'item',question.item_id,'revision',question.revision,'locale',question.locale,
        'policy',question.policy,'material',assessment.private_question_material(question.item_uuid)
    )::text,'UTF8'),'sha256'),'hex')
    FROM assessment.item_version question WHERE question.item_uuid=requested_item
$function$;

CREATE FUNCTION assessment.reviewer_questions(session_token text)
RETURNS TABLE(
    program_uuid uuid,program_name text,item_uuid uuid,curriculum_version text,
    objective_id text,item_id text,revision integer,locale text,stem text
)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
    SELECT * INTO STRICT authority
    FROM identity.lock_platform_content_reviewer(session_token,false);
    IF authority.status<>'authorized' THEN
        RAISE EXCEPTION 'question review is not authorized' USING ERRCODE='42501';
    END IF;
    RETURN QUERY
    SELECT program.public_id,program.name,question.item_uuid,question.curriculum_version,
           question.objective_id,question.item_id,question.revision,question.locale,question.stem
    FROM assessment.item_version question
    JOIN assessment.item_key answer_key
      USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
    JOIN catalog.program program ON program.program_id=question.program_id
    WHERE NOT EXISTS (
        SELECT FROM assessment.approval approval
        WHERE approval.program_id=question.program_id
          AND approval.curriculum_version=question.curriculum_version
          AND approval.objective_id=question.objective_id AND approval.item_id=question.item_id
          AND approval.revision=question.revision AND approval.locale=question.locale
    )
    ORDER BY question.program_id COLLATE "C",question.curriculum_version COLLATE "C",
             question.objective_id COLLATE "C",question.item_id COLLATE "C",
             question.locale,question.revision,question.item_uuid
    LIMIT 50;
    IF authority.expires_at<=clock_timestamp() THEN
        RAISE EXCEPTION 'question review is not authorized' USING ERRCODE='42501';
    END IF;
END
$function$;

CREATE FUNCTION assessment.reviewer_question(
    session_token text,requested_program uuid,requested_item uuid
)
RETURNS TABLE(
    program_uuid uuid,program_name text,item_uuid uuid,curriculum_version text,
    objective_id text,item_id text,revision integer,locale text,stem text,
    material jsonb,digest text,approval_rationale text,own_draft boolean
)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
    SELECT * INTO STRICT authority
    FROM identity.lock_platform_content_reviewer(session_token,false);
    IF authority.status<>'authorized' THEN
        RAISE EXCEPTION 'question review is not authorized' USING ERRCODE='42501';
    END IF;
    RETURN QUERY
    SELECT program.public_id,program.name,question.item_uuid,question.curriculum_version,
           question.objective_id,question.item_id,question.revision,question.locale,question.stem,
           assessment.private_question_material(question.item_uuid),
           assessment.question_material_digest(question.item_uuid),approval.rationale,
           EXISTS (
               SELECT FROM assessment.browser_question_author_event authored
               WHERE authored.item_uuid=question.item_uuid
                 AND authored.actor_user_id=authority.actor_user_id
           )
    FROM assessment.item_version question
    JOIN assessment.item_key answer_key
      USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
    JOIN catalog.program program ON program.program_id=question.program_id
    LEFT JOIN assessment.approval approval
      ON approval.program_id=question.program_id
     AND approval.curriculum_version=question.curriculum_version
     AND approval.objective_id=question.objective_id AND approval.item_id=question.item_id
     AND approval.revision=question.revision AND approval.locale=question.locale
    WHERE program.public_id=requested_program AND question.item_uuid=requested_item;
    IF authority.expires_at<=clock_timestamp() THEN
        RAISE EXCEPTION 'question review is not authorized' USING ERRCODE='42501';
    END IF;
END
$function$;

CREATE FUNCTION assessment.approve_browser_question(
    session_token text,requested_program uuid,requested_item uuid,
    material_digest text,rationale text
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
    authority record;
    question assessment.item_version%ROWTYPE;
    existing_event assessment.browser_question_review_event%ROWTYPE;
    existing_rationale text;
    actual_digest text;
    outcome text;
    authorization_failure text := 'unauthenticated';
BEGIN
    SELECT * INTO STRICT authority
    FROM identity.lock_platform_content_reviewer(session_token,true);
    IF authority.status<>'authorized' THEN RETURN authority.status; END IF;
    IF material_digest IS NULL OR material_digest !~ '^[0-9a-f]{64}$'
       OR rationale IS NULL OR length(rationale) NOT BETWEEN 1 AND 2000
       OR length(btrim(rationale,E' \t\n\r'))=0
       OR translate(rationale,E'\n\r\t','') ~ '[[:cntrl:]]' THEN
        RETURN 'invalid';
    END IF;

    BEGIN
        -- Fixed order: version then key. NO KEY UPDATE serializes reviewers
        -- and material writers, while allowing legacy approval FK KEY SHARE.
        SELECT version.* INTO question
        FROM assessment.item_version version JOIN catalog.program program
          ON program.program_id=version.program_id
        WHERE program.public_id=requested_program AND version.item_uuid=requested_item
        FOR NO KEY UPDATE OF version;
        IF NOT FOUND THEN
            outcome := 'not_found';
        ELSE
            PERFORM FROM assessment.item_key answer_key
            WHERE answer_key.program_id=question.program_id
              AND answer_key.curriculum_version=question.curriculum_version
              AND answer_key.objective_id=question.objective_id
              AND answer_key.item_id=question.item_id
              AND answer_key.revision=question.revision AND answer_key.locale=question.locale
            FOR NO KEY UPDATE;
            IF NOT FOUND THEN
                outcome := 'not_found';
            ELSE
                actual_digest := assessment.question_material_digest(question.item_uuid);
                IF actual_digest IS DISTINCT FROM material_digest THEN
                    outcome := 'stale';
                ELSIF EXISTS (
                    -- A second membership never permits review of one's own
                    -- browser-authored question. CLI attribution is untouched.
                    SELECT FROM assessment.browser_question_author_event authored
                    WHERE authored.item_uuid=question.item_uuid
                      AND authored.actor_user_id=authority.actor_user_id
                ) THEN
                    outcome := 'self_review';
                ELSE
                    SELECT approval.rationale INTO existing_rationale
                    FROM assessment.approval approval
                    WHERE approval.program_id=question.program_id
                      AND approval.curriculum_version=question.curriculum_version
                      AND approval.objective_id=question.objective_id
                      AND approval.item_id=question.item_id
                      AND approval.revision=question.revision AND approval.locale=question.locale;
                    SELECT event.* INTO existing_event
                    FROM assessment.browser_question_review_event event
                    WHERE event.item_uuid=question.item_uuid;
                    IF existing_rationale IS NOT NULL OR existing_event.item_uuid IS NOT NULL THEN
                        IF existing_rationale=rationale AND existing_event.rationale=rationale
                           AND existing_event.material_digest=material_digest
                           AND existing_event.actor_tenant_id=authority.actor_tenant_id
                           AND existing_event.actor_user_id=authority.actor_user_id THEN
                            outcome := 'replayed';
                        ELSE
                            outcome := 'conflict';
                        END IF;
                    ELSE
                        BEGIN
                            INSERT INTO assessment.approval(
                                program_id,curriculum_version,objective_id,item_id,
                                revision,locale,reviewer,rationale
                            ) VALUES (
                                question.program_id,question.curriculum_version,question.objective_id,
                                question.item_id,question.revision,question.locale,'browser-review',rationale
                            );
                            INSERT INTO assessment.browser_question_review_event(
                                item_uuid,actor_tenant_id,actor_user_id,material_digest,rationale
                            ) VALUES (
                                question.item_uuid,authority.actor_tenant_id,authority.actor_user_id,
                                material_digest,rationale
                            );
                            outcome := 'created';
                        EXCEPTION WHEN unique_violation THEN
                            -- A legacy CLI approval may have won the unique
                            -- index wait. Its decision and actor remain intact.
                            outcome := 'conflict';
                        END;
                    END IF;
                END IF;
            END IF;
        END IF;

        -- A clock deadline can pass during any lock/index/trigger wait. Raising
        -- inside this block rolls back canonical approval and audit together.
        IF authority.expires_at<=clock_timestamp() OR NOT EXISTS (
            SELECT FROM identity.session active_session
            WHERE active_session.token_hash=public.digest(session_token,'sha256')
              AND active_session.tenant_id=authority.actor_tenant_id
              AND active_session.user_id=authority.actor_user_id
              AND active_session.expires_at>clock_timestamp()
              AND active_session.revoked_at IS NULL
        ) THEN
            RAISE EXCEPTION 'question reviewer session expired' USING ERRCODE='P0027';
        END IF;
        IF NOT EXISTS (
            SELECT FROM identity.platform_content_reviewer reviewer
            WHERE reviewer.tenant_id=authority.actor_tenant_id
              AND reviewer.user_id=authority.actor_user_id
        ) THEN
            authorization_failure := 'forbidden';
            RAISE EXCEPTION 'question reviewer authority revoked' USING ERRCODE='P0027';
        END IF;
    EXCEPTION WHEN SQLSTATE 'P0027' THEN
        RETURN authorization_failure;
    END;
    RETURN outcome;
END
$function$;

REVOKE ALL ON assessment.browser_question_review_event FROM PUBLIC;
REVOKE ALL ON FUNCTION assessment.reject_question_review_event_mutation(),
    assessment.question_material_digest(uuid),assessment.reviewer_questions(text),
    assessment.reviewer_question(text,uuid,uuid),
    assessment.approve_browser_question(text,uuid,uuid,text,text)
FROM PUBLIC;

COMMIT;
