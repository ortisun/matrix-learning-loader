BEGIN;

-- Browser authoring locks the scenario before inserting its audit event. Take
-- the same authority before ALTER TABLE so migration DDL cannot invert that
-- order with a live author or qualification transaction.
LOCK TABLE simulation.scenario IN ACCESS EXCLUSIVE MODE;

ALTER TABLE simulation.browser_scenario_author_event
 ADD COLUMN legacy_was_approved boolean;

CREATE FUNCTION simulation.adopt_legacy_scenario(
 session_token text,requested_program uuid,requested_scenario uuid,
 expected_curriculum text,expected_ttl integer,expected_document jsonb
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
 authority record;
 program_code text;
 selected simulation.scenario%ROWTYPE;
 prior simulation.browser_scenario_author_event%ROWTYPE;
 prior_approval boolean;
 outcome text;
 authorization_failure text:='unauthenticated';
BEGIN
 SELECT * INTO STRICT authority
 FROM identity.lock_platform_catalog_manager(session_token,true);
 IF authority.status<>'authorized' THEN RETURN authority.status; END IF;
 IF requested_program IS NULL OR requested_scenario IS NULL
  OR requested_scenario='00000000-0000-0000-0000-000000000000'
  OR expected_curriculum IS NULL OR expected_curriculum=''
  OR expected_ttl IS NULL OR expected_ttl NOT BETWEEN 5 AND 7200
  OR expected_document IS NULL
  OR jsonb_typeof(expected_document) IS DISTINCT FROM 'object'
 THEN RETURN 'invalid'; END IF;

 -- Every possible mutation is below this subtransaction. Late authorization
 -- failure and a racing natural-key conflict both roll back the demotion and
 -- immutable event together.
 BEGIN
  -- Match 0077 authoring: manager/session -> scenario command key -> catalog
  -- program -> scenario row. Using the same UUID key prevents adoption from
  -- diverging from a concurrent browser store command for this identity.
  PERFORM pg_advisory_xact_lock(hashtextextended(requested_scenario::text,77));
  SELECT program.program_id INTO program_code
  FROM catalog.program AS program
  WHERE program.public_id=requested_program
  FOR SHARE;
  IF NOT FOUND THEN outcome:='not_found';
  ELSE
   SELECT scenario.* INTO selected
   FROM simulation.scenario AS scenario
   WHERE scenario.id=requested_scenario AND scenario.program_id=program_code
   FOR UPDATE;
   IF NOT FOUND THEN
    outcome:='not_found';
   ELSE
    SELECT event.* INTO prior
    FROM simulation.browser_scenario_author_event AS event
    WHERE event.scenario_id=selected.id;
    IF FOUND THEN
     IF prior.legacy_was_approved IS NOT NULL
      AND prior.program_id=program_code
      AND prior.program_uuid=requested_program
      AND prior.curriculum_version=expected_curriculum
      AND prior.objective_id=selected.objective_id
      AND prior.ttl_seconds=expected_ttl
      AND prior.document=expected_document
      AND prior.actor_tenant_id=authority.actor_tenant_id
      AND prior.actor_user_id=authority.actor_user_id
     THEN outcome:='replayed'; ELSE outcome:='conflict'; END IF;
    ELSIF selected.curriculum_version IS DISTINCT FROM expected_curriculum
      OR selected.ttl_seconds IS DISTINCT FROM expected_ttl
      OR selected.specification IS DISTINCT FROM expected_document
    THEN outcome:='conflict';
    ELSIF NOT simulation.valid_browser_scenario_document(
      selected.specification,selected.objective_id
     )
    THEN outcome:='invalid';
    ELSIF NOT EXISTS(
     SELECT FROM curriculum.objective AS objective
     WHERE objective.program_id=program_code
      AND objective.version=expected_curriculum
      AND objective.objective_id=selected.objective_id
    ) THEN outcome:='not_found';
    ELSIF EXISTS(
     SELECT FROM simulation.browser_scenario_author_event AS event
     WHERE event.program_id=program_code
      AND event.curriculum_version=expected_curriculum
      AND event.objective_id=selected.objective_id
      AND event.scenario_code=selected.specification->>'id'
      AND event.revision=(selected.specification->>'version')::bigint
    ) THEN outcome:='conflict';
    ELSE
     prior_approval:=selected.approved;
     BEGIN
      IF selected.approved THEN
       UPDATE simulation.scenario AS scenario SET approved=false
       WHERE scenario.id=selected.id;
      END IF;
      INSERT INTO simulation.browser_scenario_author_event(
       scenario_id,program_id,program_uuid,curriculum_version,objective_id,
       scenario_code,revision,title,ttl_seconds,document,
       actor_tenant_id,actor_user_id,legacy_was_approved
      ) VALUES (
       selected.id,program_code,requested_program,expected_curriculum,
       selected.objective_id,selected.specification->>'id',
       (selected.specification->>'version')::bigint,
       selected.specification->>'title',expected_ttl,selected.specification,
       authority.actor_tenant_id,authority.actor_user_id,prior_approval
      );
      outcome:='created';
     EXCEPTION WHEN unique_violation THEN
      -- This subtransaction restores approved if a different scenario won the
      -- natural key after our precheck.
      outcome:='conflict';
     END;
    END IF;
   END IF;
  END IF;

  IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
   SELECT FROM identity.session AS active_session
   WHERE active_session.token_hash=public.digest(session_token,'sha256')
    AND active_session.tenant_id=authority.actor_tenant_id
    AND active_session.user_id=authority.actor_user_id
    AND active_session.expires_at>clock_timestamp()
    AND active_session.revoked_at IS NULL
  ) THEN
   RAISE EXCEPTION 'legacy scenario adoption session expired'
    USING ERRCODE='P0080';
  END IF;
  IF NOT EXISTS(
   SELECT FROM identity.platform_catalog_manager AS manager
   WHERE manager.tenant_id=authority.actor_tenant_id
    AND manager.user_id=authority.actor_user_id
  ) THEN
   authorization_failure:='forbidden';
   RAISE EXCEPTION 'legacy scenario adoption authority revoked'
    USING ERRCODE='P0080';
  END IF;
 EXCEPTION WHEN SQLSTATE 'P0080' THEN RETURN authorization_failure;
 END;
 RETURN outcome;
END
$function$;

-- Existing exact attempts replay before this final admission query. New starts
-- explicitly lock the approved scenario row so adoption cannot withdraw it
-- between eligibility and snapshot insertion.
CREATE OR REPLACE FUNCTION simulation.request_lab(
 request_id uuid,edition uuid,scenario uuid
)
RETURNS uuid LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog AS $function$
DECLARE
 tenant uuid:=nullif(current_setting('learning.tenant',true),'')::uuid;
 learner uuid:=nullif(current_setting('learning.user',true),'')::uuid;
 inserted uuid;
BEGIN
 IF tenant IS NULL OR learner IS NULL OR NOT EXISTS(
  SELECT FROM identity.membership AS member
  WHERE member.tenant_id=tenant AND member.user_id=learner
 ) THEN
  RAISE EXCEPTION 'laboratory access is not authorized' USING ERRCODE='42501';
 END IF;
 PERFORM pg_advisory_xact_lock_shared(examination.learner_policy_key(learner));
 PERFORM pg_advisory_xact_lock(hashtextextended(tenant::text||learner::text,17));
 IF NOT EXISTS(
  SELECT FROM identity.membership AS member
  WHERE member.tenant_id=tenant AND member.user_id=learner
 ) OR EXISTS(SELECT FROM examination.active_strict_attempt(learner)) THEN
  RAISE EXCEPTION 'laboratory access is not authorized' USING ERRCODE='42501';
 END IF;
 IF EXISTS(
  SELECT FROM simulation.my_attempt
  WHERE id=request_id AND edition_id=edition AND scenario_id=scenario
 ) THEN RETURN request_id; END IF;
 IF (SELECT count(*) FROM simulation.my_attempt
     WHERE state IN ('queued','provisioning','ready','capturing','assessing')
      AND expires_at>now())>=2 THEN
  RAISE EXCEPTION 'active laboratory quota reached' USING ERRCODE='P0001';
 END IF;
 INSERT INTO simulation.attempt(
  id,tenant_id,learner_id,edition_id,scenario_id,specification,expires_at
 )
 SELECT request_id,tenant,learner,edition,selected.id,
        selected.specification,now()+make_interval(secs=>selected.ttl_seconds)
 FROM simulation.scenario AS selected
 JOIN simulation.lesson_lab AS lab ON lab.id=selected.id
 WHERE selected.id=scenario AND lab.edition_id=edition AND selected.approved
 FOR SHARE OF selected
 RETURNING id INTO inserted;
 RETURN inserted;
END
$function$;

REVOKE ALL ON FUNCTION
 simulation.adopt_legacy_scenario(text,uuid,uuid,text,integer,jsonb),
 simulation.request_lab(uuid,uuid,uuid)
FROM PUBLIC;

COMMIT;
