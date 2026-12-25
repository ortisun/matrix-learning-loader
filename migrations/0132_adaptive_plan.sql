BEGIN;

-- Reuse the daily ranking, including comparable later results, completions
-- and prerequisites. Only publish the first objective of each requested track.
CREATE FUNCTION study_planner.session_priorities(
    session_token text, requested_locale text, programs uuid[], versions text[]
)
RETURNS TABLE(program_uuid uuid, edition_id uuid, title text, reason text, retry_scenario uuid,
              program_key text, exam_title text, exam_seconds integer)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
    authority record;
BEGIN
    SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,false);
    IF authority.status<>'authorized' THEN
        RAISE EXCEPTION 'session planning is not authorized' USING ERRCODE='42501';
    END IF;
    IF requested_locale IS NULL OR requested_locale NOT IN ('en-US','pt-BR')
       OR cardinality(programs) IS DISTINCT FROM cardinality(versions) THEN
        RAISE EXCEPTION 'invalid session scope' USING ERRCODE='22023';
    END IF;
    RETURN QUERY
    WITH scopes AS (
        SELECT DISTINCT p.public_id,p.program_id,requested.version
        FROM unnest(programs,versions) AS requested(public_id,version)
        JOIN catalog.program p ON p.public_id=requested.public_id AND p.listed
        JOIN curriculum.inventory i ON i.program_id=p.program_id AND i.version=requested.version
    ), mocks AS (
        SELECT DISTINCT ON (b.program_id,b.curriculum_version)
               b.program_id,b.curriculum_version,listed.title,listed.duration_seconds
        FROM examination.list_blueprints_with_profile(session_token,requested_locale) listed
        JOIN examination.blueprint b ON b.id=listed.blueprint_id
        WHERE listed.item_count>0 AND listed.access_profile='timed-practice/1'
          AND (listed.attempt_id IS NULL OR EXISTS (
              SELECT FROM examination.my_exam_history(session_token,requested_locale) AS history
              WHERE history.kind='theory' AND history.attempt_id=listed.attempt_id
                AND history.can_retake
          ))
        ORDER BY b.program_id,b.curriculum_version,listed.duration_seconds,listed.attempt_id IS NOT NULL,b.id
    )
    SELECT scope.public_id,activity.edition_id,activity.title,activity.reason,evidence.scenario_id,
           scope.program_id,mock.title,mock.duration_seconds
    FROM scopes scope
    LEFT JOIN LATERAL (
        SELECT ranked.edition_id,ranked.title,ranked.reason,ranked.source_id
        FROM study_planner.rank_activities(authority.tenant_id,authority.learner_id,
            scope.program_id,scope.version,requested_locale) ranked
        WHERE ranked.priority=1 AND ranked.reason<>'continue'
          AND ranked.locale=requested_locale
    ) activity ON true
    LEFT JOIN simulation.my_practical_evidence evidence
      ON activity.reason='lab' AND evidence.attempt_id=activity.source_id
    LEFT JOIN mocks mock ON mock.program_id=scope.program_id AND mock.curriculum_version=scope.version;
    IF authority.expires_at<=clock_timestamp() THEN
        RAISE EXCEPTION 'session planning is not authorized' USING ERRCODE='42501';
    END IF;
END
$function$;

REVOKE ALL ON FUNCTION study_planner.session_priorities(text,text,uuid[],text[]) FROM PUBLIC;
COMMIT;
