BEGIN;

-- The question review queue listed only the first 50 waiting drafts in
-- program order. Imported packages now hold hundreds of drafts, so a
-- reviewer pages through the queue and can narrow it to one program.

-- Every draft with a key and no approval, in the queue's order. Only the
-- SECURITY DEFINER functions below read it.
CREATE FUNCTION assessment.waiting_questions()
RETURNS TABLE(
    program_id text,program_uuid uuid,program_name text,item_uuid uuid,curriculum_version text,
    objective_id text,item_id text,revision integer,locale text,stem text,queue_position bigint
)
LANGUAGE sql STABLE SET search_path=pg_catalog,pg_temp AS $function$
    SELECT question.program_id,program.public_id,program.name,question.item_uuid,question.curriculum_version,
           question.objective_id,question.item_id,question.revision,question.locale,question.stem,
           row_number() OVER (ORDER BY question.program_id COLLATE "C",question.curriculum_version COLLATE "C",
               question.objective_id COLLATE "C",question.item_id COLLATE "C",
               question.locale,question.revision,question.item_uuid)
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
$function$;

-- Programs with waiting drafts and how many each has.
CREATE FUNCTION assessment.reviewer_question_programs(session_token text)
RETURNS TABLE(program_uuid uuid,program_name text,waiting bigint)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
    SELECT * INTO STRICT authority
    FROM identity.lock_platform_content_reviewer(session_token,false);
    IF authority.status<>'authorized' THEN
        RAISE EXCEPTION 'question review is not authorized' USING ERRCODE='42501';
    END IF;
    RETURN QUERY
    SELECT waiting.program_uuid,waiting.program_name,count(*)
    FROM assessment.waiting_questions() waiting
    GROUP BY waiting.program_id,waiting.program_uuid,waiting.program_name
    ORDER BY waiting.program_id COLLATE "C";
    IF authority.expires_at<=clock_timestamp() THEN
        RAISE EXCEPTION 'question review is not authorized' USING ERRCODE='42501';
    END IF;
END
$function$;

-- One page of 50 waiting drafts, optionally for one program, with the
-- number of drafts that match.
CREATE FUNCTION assessment.reviewer_question_page(session_token text,requested_program uuid,requested_page integer)
RETURNS TABLE(
    program_uuid uuid,program_name text,item_uuid uuid,curriculum_version text,
    objective_id text,item_id text,revision integer,locale text,stem text,matching bigint
)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
    SELECT * INTO STRICT authority
    FROM identity.lock_platform_content_reviewer(session_token,false);
    IF authority.status<>'authorized' THEN
        RAISE EXCEPTION 'question review is not authorized' USING ERRCODE='42501';
    END IF;
    IF requested_page IS NULL OR requested_page NOT BETWEEN 1 AND 10000 THEN
        RAISE EXCEPTION 'invalid review queue page' USING ERRCODE='22023';
    END IF;
    RETURN QUERY
    SELECT waiting.program_uuid,waiting.program_name,waiting.item_uuid,waiting.curriculum_version,
           waiting.objective_id,waiting.item_id,waiting.revision,waiting.locale,waiting.stem,
           count(*) OVER ()
    FROM assessment.waiting_questions() waiting
    WHERE requested_program IS NULL OR waiting.program_uuid=requested_program
    ORDER BY waiting.queue_position
    OFFSET (requested_page-1)*50 LIMIT 50;
    IF authority.expires_at<=clock_timestamp() THEN
        RAISE EXCEPTION 'question review is not authorized' USING ERRCODE='42501';
    END IF;
END
$function$;

REVOKE ALL ON FUNCTION assessment.waiting_questions(),
    assessment.reviewer_question_programs(text),
    assessment.reviewer_question_page(text,uuid,integer)
FROM PUBLIC;

COMMIT;
