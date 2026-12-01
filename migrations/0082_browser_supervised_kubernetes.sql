BEGIN;

-- Independent QA enrollment is narrower than the operator execution profile:
-- it binds one membership to one approved lesson edition and one exact draft.
CREATE TABLE simulation.browser_kubernetes_enrollment(
 tenant_id uuid NOT NULL,
 learner_id uuid NOT NULL,
 edition_id uuid NOT NULL,
 scenario_id uuid NOT NULL,
 scenario_fingerprint bytea NOT NULL CHECK(octet_length(scenario_fingerprint)=32),
 enrolled_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 enrolled_by text NOT NULL DEFAULT session_user,
 PRIMARY KEY(tenant_id,learner_id,edition_id,scenario_id),
 FOREIGN KEY(tenant_id,learner_id)
  REFERENCES identity.membership(tenant_id,user_id) ON DELETE CASCADE,
 FOREIGN KEY(edition_id) REFERENCES content.lesson(edition_id) ON DELETE CASCADE,
 FOREIGN KEY(scenario_id,scenario_fingerprint)
  REFERENCES simulation.supervised_kubernetes_profile(
   scenario_id,scenario_fingerprint
  ) ON DELETE CASCADE
);

CREATE FUNCTION simulation.browser_kubernetes_labs(session_token text,edition uuid)
RETURNS TABLE(scenario_id uuid,title text,instructions text)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE principal_tenant uuid; principal_learner uuid; authority record;
 selected_ids uuid[]; selected_titles text[]; selected_instructions text[];
 item integer;
BEGIN
 IF session_token IS NULL OR octet_length(session_token)<>64
  OR session_token!~'^[0-9A-Fa-f]{64}$' OR edition IS NULL THEN RETURN; END IF;
 SELECT active_session.tenant_id,active_session.user_id
 INTO principal_tenant,principal_learner
 FROM identity.session AS active_session
 WHERE active_session.token_hash=public.digest(session_token,'sha256')
  AND active_session.expires_at>clock_timestamp()
  AND active_session.revoked_at IS NULL;
 IF NOT FOUND THEN RETURN; END IF;

 PERFORM pg_advisory_xact_lock_shared(examination.learner_policy_key(principal_learner));
 PERFORM FROM identity.membership AS member
 WHERE member.tenant_id=principal_tenant AND member.user_id=principal_learner
 FOR KEY SHARE;
 IF NOT FOUND THEN RETURN; END IF;
 SELECT * INTO STRICT authority FROM examination.lock_learner_session(session_token,false);
 IF authority.status<>'authenticated'
  OR (authority.tenant_id,authority.learner_id)
     IS DISTINCT FROM (principal_tenant,principal_learner) THEN RETURN; END IF;
 IF EXISTS(
  SELECT FROM examination.active_strict_attempt(principal_learner)
 ) THEN RETURN; END IF;

 SELECT array_agg(eligible.scenario_id ORDER BY eligible.title COLLATE "C",eligible.scenario_id),
        array_agg(eligible.title ORDER BY eligible.title COLLATE "C",eligible.scenario_id),
        array_agg(eligible.instructions ORDER BY eligible.title COLLATE "C",eligible.scenario_id)
 INTO selected_ids,selected_titles,selected_instructions
 FROM (
  SELECT selected_scenario.id AS scenario_id,
         selected_scenario.specification->>'title' AS title,
         selected_scenario.specification->>'instructions' AS instructions
  FROM simulation.browser_kubernetes_enrollment AS enrollment
  JOIN content.lesson AS lesson ON lesson.edition_id=enrollment.edition_id
  JOIN content.approval AS approval
   USING(program_id,curriculum_version,lesson_id,locale,revision)
  JOIN catalog.program AS program ON program.program_id=lesson.program_id
  JOIN simulation.scenario AS selected_scenario
   ON selected_scenario.id=enrollment.scenario_id
  AND selected_scenario.program_id=lesson.program_id
  AND selected_scenario.curriculum_version=lesson.curriculum_version
  AND selected_scenario.objective_id=lesson.objective_id
  JOIN simulation.supervised_kubernetes_profile AS profile
   ON profile.scenario_id=enrollment.scenario_id
  AND profile.scenario_fingerprint=enrollment.scenario_fingerprint
  WHERE enrollment.tenant_id=principal_tenant
   AND enrollment.learner_id=principal_learner
   AND enrollment.edition_id=edition
   AND program.listed AND NOT selected_scenario.approved
   AND enrollment.scenario_fingerprint=
       public.digest(selected_scenario.specification::text,'sha256')
   AND simulation.valid_supervised_kubernetes_scenario(
       selected_scenario.specification,selected_scenario.objective_id)
 ) AS eligible;

 IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
  SELECT FROM identity.session AS active_session
  WHERE active_session.token_hash=public.digest(session_token,'sha256')
   AND active_session.tenant_id=principal_tenant
   AND active_session.user_id=principal_learner
   AND active_session.expires_at>clock_timestamp()
   AND active_session.revoked_at IS NULL
 ) OR NOT EXISTS(
  SELECT FROM identity.membership AS member
  WHERE member.tenant_id=principal_tenant AND member.user_id=principal_learner
 ) OR EXISTS(SELECT FROM examination.active_strict_attempt(principal_learner))
 THEN RETURN; END IF;
 IF selected_ids IS NULL THEN RETURN; END IF;
 FOR item IN 1..array_length(selected_ids,1) LOOP
  scenario_id:=selected_ids[item];
  title:=selected_titles[item];
  instructions:=selected_instructions[item];
  RETURN NEXT;
 END LOOP;
END
$function$;

CREATE FUNCTION simulation.submit_browser_kubernetes_lab(
 session_token text,request_id uuid,edition uuid,scenario uuid,policy jsonb
)
RETURNS uuid LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE principal_tenant uuid; principal_learner uuid; authority record;
 allowed_scenario uuid; made uuid;
BEGIN
 IF session_token IS NULL OR octet_length(session_token)<>64
  OR session_token!~'^[0-9A-Fa-f]{64}$' THEN RETURN NULL; END IF;
 SELECT active_session.tenant_id,active_session.user_id
 INTO principal_tenant,principal_learner
 FROM identity.session AS active_session
 WHERE active_session.token_hash=public.digest(session_token,'sha256')
  AND active_session.expires_at>clock_timestamp()
  AND active_session.revoked_at IS NULL;
 IF NOT FOUND THEN RETURN NULL; END IF;

 -- Match the 0081 admission order. The exact attempt prelock keeps the later
 -- profile/enrollment locks from inverting a concurrent CLI replay.
 PERFORM pg_advisory_xact_lock_shared(examination.learner_policy_key(principal_learner));
 PERFORM pg_advisory_xact_lock(hashtextextended(
  principal_tenant::text||principal_learner::text,17));
 IF request_id IS NOT NULL THEN
  PERFORM pg_advisory_xact_lock(hashtextextended(request_id::text,81));
 END IF;
 PERFORM FROM identity.membership AS member
 WHERE member.tenant_id=principal_tenant AND member.user_id=principal_learner
 FOR KEY SHARE;
 IF NOT FOUND THEN RETURN NULL; END IF;
 SELECT * INTO STRICT authority FROM examination.lock_learner_session(session_token,false);
 IF authority.status<>'authenticated'
  OR (authority.tenant_id,authority.learner_id)
     IS DISTINCT FROM (principal_tenant,principal_learner) THEN RETURN NULL; END IF;
 IF EXISTS(
  SELECT FROM examination.active_strict_attempt(principal_learner)
 ) THEN RETURN NULL; END IF;
 IF request_id IS NOT NULL THEN
  PERFORM FROM simulation.attempt AS attempt WHERE attempt.id=request_id FOR UPDATE;
 END IF;

 SELECT selected_scenario.id INTO allowed_scenario
 FROM content.lesson AS lesson
 JOIN content.approval AS approval
  USING(program_id,curriculum_version,lesson_id,locale,revision)
 JOIN catalog.program AS program ON program.program_id=lesson.program_id
 JOIN simulation.scenario AS selected_scenario
  ON selected_scenario.id=scenario
 AND selected_scenario.program_id=lesson.program_id
 AND selected_scenario.curriculum_version=lesson.curriculum_version
 AND selected_scenario.objective_id=lesson.objective_id
 JOIN simulation.supervised_kubernetes_profile AS profile
  ON profile.scenario_id=selected_scenario.id
 AND profile.scenario_fingerprint=
     public.digest(selected_scenario.specification::text,'sha256')
 JOIN simulation.browser_kubernetes_enrollment AS enrollment
  ON enrollment.scenario_id=selected_scenario.id
 AND enrollment.scenario_fingerprint=profile.scenario_fingerprint
 AND enrollment.edition_id=lesson.edition_id
 WHERE lesson.edition_id=edition AND program.listed AND NOT selected_scenario.approved
  AND enrollment.tenant_id=principal_tenant
  AND enrollment.learner_id=principal_learner
  AND simulation.valid_supervised_kubernetes_scenario(
      selected_scenario.specification,selected_scenario.objective_id)
 FOR SHARE OF lesson,approval,program,selected_scenario,profile,enrollment;
 IF NOT FOUND THEN RETURN NULL; END IF;

 IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
  SELECT FROM identity.session AS active_session
  WHERE active_session.token_hash=public.digest(session_token,'sha256')
   AND active_session.tenant_id=principal_tenant
   AND active_session.user_id=principal_learner
   AND active_session.expires_at>clock_timestamp()
   AND active_session.revoked_at IS NULL
 ) OR NOT EXISTS(
  SELECT FROM identity.membership AS member
  WHERE member.tenant_id=principal_tenant AND member.user_id=principal_learner
 ) OR EXISTS(SELECT FROM examination.active_strict_attempt(principal_learner))
 THEN RETURN NULL; END IF;

 BEGIN
  made:=simulation.request_supervised_kubernetes_lab(
   session_token,request_id,edition,allowed_scenario,policy
  );
  IF made IS NOT NULL AND (
   authority.expires_at<=clock_timestamp() OR NOT EXISTS(
    SELECT FROM identity.session AS active_session
    WHERE active_session.token_hash=public.digest(session_token,'sha256')
     AND active_session.tenant_id=principal_tenant
     AND active_session.user_id=principal_learner
     AND active_session.expires_at>clock_timestamp()
     AND active_session.revoked_at IS NULL
   ) OR NOT EXISTS(
    SELECT FROM identity.membership AS member
    WHERE member.tenant_id=principal_tenant AND member.user_id=principal_learner
   ) OR EXISTS(SELECT FROM examination.active_strict_attempt(principal_learner))
  ) THEN
   RAISE EXCEPTION 'browser Kubernetes authority changed' USING ERRCODE='P0082';
  END IF;
 EXCEPTION WHEN SQLSTATE 'P0082' THEN RETURN NULL;
 END;
 RETURN made;
END
$function$;

REVOKE ALL ON TABLE simulation.browser_kubernetes_enrollment FROM PUBLIC;
REVOKE ALL ON FUNCTION simulation.browser_kubernetes_labs(text,uuid),
 simulation.submit_browser_kubernetes_lab(text,uuid,uuid,uuid,jsonb)
FROM PUBLIC;

COMMIT;
