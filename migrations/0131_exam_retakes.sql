BEGIN;

-- A finished snapshot remains immutable. The unique constraint applies only to
-- work in progress, including the capture and assessment phases of a lab.
ALTER TABLE examination.attempt DROP CONSTRAINT attempt_blueprint_id_tenant_id_learner_id_key;
CREATE UNIQUE INDEX theory_attempt_in_progress
 ON examination.attempt(blueprint_id,tenant_id,learner_id) WHERE state='active';
CREATE INDEX theory_attempt_recent
 ON examination.attempt(blueprint_id,tenant_id,learner_id,started_at DESC,id DESC);

DROP INDEX simulation.practical_attempt_owned;
CREATE UNIQUE INDEX practical_attempt_owned
 ON simulation.attempt(practical_blueprint_id,tenant_id,learner_id)
 WHERE practical_blueprint_id IS NOT NULL AND state NOT IN ('completed','failed','expired');
CREATE INDEX practical_attempt_recent
 ON simulation.attempt(practical_blueprint_id,tenant_id,learner_id,created_at DESC,id DESC)
 WHERE practical_blueprint_id IS NOT NULL;

-- Keep the listing contract at one card per blueprint. Under a strict lock the
-- existing active-only branches still resolve the exact admitted attempt.
CREATE OR REPLACE FUNCTION examination.list_blueprints_with_profile(session_token text,language text)
RETURNS TABLE(blueprint_id uuid,title text,program_name text,duration_seconds integer,item_count bigint,attempt_id uuid,access_profile text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE p_tenant uuid; p_learner uuid; auth record; active record;
BEGIN
 IF session_token IS NOT NULL AND octet_length(session_token)=64 AND session_token~'^[0-9A-Fa-f]{64}$' THEN
  SELECT s.tenant_id,s.user_id INTO p_tenant,p_learner FROM identity.session s
  WHERE s.token_hash=public.digest(session_token,'sha256') AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL;
 END IF;
 IF p_learner IS NULL THEN RAISE EXCEPTION 'examination access is not authorized' USING ERRCODE='42501'; END IF;
 PERFORM pg_advisory_xact_lock_shared(examination.learner_policy_key(p_learner));
 SELECT * INTO STRICT auth FROM examination.lock_learner_session(session_token,false);
 IF auth.status<>'authenticated' OR (auth.tenant_id,auth.learner_id) IS DISTINCT FROM (p_tenant,p_learner) THEN
  RAISE EXCEPTION 'examination access is not authorized' USING ERRCODE='42501';
 END IF;
 IF language IS NULL OR language NOT IN ('en-US','pt-BR') THEN RETURN; END IF;
 SELECT * INTO active FROM examination.active_strict_attempt(auth.learner_id);
 IF active.attempt_id IS NOT NULL THEN
  IF active.tenant_id<>auth.tenant_id THEN RETURN; END IF;
  RETURN QUERY SELECT b.id,a.title,p.name,a.duration_seconds,
   (SELECT count(*) FROM examination.attempt_item i WHERE i.attempt_id=a.id),a.id,a.access_profile
  FROM examination.attempt a JOIN examination.blueprint b ON b.id=a.blueprint_id
  JOIN catalog.program p ON p.program_id=b.program_id WHERE a.id=active.attempt_id;
 ELSE
  RETURN QUERY SELECT b.id,b.title,p.name,b.duration_seconds,
   CASE WHEN a.id IS NULL THEN (SELECT count(*) FROM examination.blueprint_item i WHERE i.blueprint_id=b.id)
        ELSE (SELECT count(*) FROM examination.attempt_item i WHERE i.attempt_id=a.id) END,
   a.id,b.access_profile
  FROM examination.blueprint b JOIN catalog.program p ON p.program_id=b.program_id
  LEFT JOIN LATERAL (
   SELECT latest.id FROM examination.attempt latest
   WHERE latest.blueprint_id=b.id AND latest.tenant_id=auth.tenant_id AND latest.learner_id=auth.learner_id
   ORDER BY latest.started_at DESC,latest.id DESC LIMIT 1
  ) a ON true
  WHERE b.locale=language AND ((b.available AND p.listed) OR a.id IS NOT NULL)
  ORDER BY b.title COLLATE "C",b.id;
 END IF;
 IF auth.expires_at<=clock_timestamp() THEN RAISE EXCEPTION 'examination access is not authorized' USING ERRCODE='42501'; END IF;
END $f$;

CREATE OR REPLACE FUNCTION examination.list_practical_blueprints_with_profile(session_token text,language text)
RETURNS TABLE(blueprint_id uuid,title text,program_name text,duration_seconds integer,
 attempt_id uuid,access_profile text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE principal_tenant uuid; principal_learner uuid; authority record; active record;
BEGIN
 IF session_token IS NOT NULL AND octet_length(session_token)=64
  AND session_token~'^[0-9A-Fa-f]{64}$' THEN
  SELECT session.tenant_id,session.user_id INTO principal_tenant,principal_learner
  FROM identity.session AS session
  WHERE session.token_hash=public.digest(session_token,'sha256')
   AND session.expires_at>clock_timestamp() AND session.revoked_at IS NULL;
 END IF;
 IF principal_learner IS NULL THEN
  RAISE EXCEPTION 'practical examination access is not authorized' USING ERRCODE='42501';
 END IF;
 PERFORM pg_advisory_xact_lock_shared(examination.learner_policy_key(principal_learner));
 SELECT * INTO STRICT authority FROM examination.lock_learner_session(session_token,false);
 IF authority.status<>'authenticated'
  OR (authority.tenant_id,authority.learner_id)
     IS DISTINCT FROM (principal_tenant,principal_learner) THEN
  RAISE EXCEPTION 'practical examination access is not authorized' USING ERRCODE='42501';
 END IF;
 IF language IS NULL OR language NOT IN ('en-US','pt-BR') THEN RETURN; END IF;
 SELECT * INTO active FROM examination.active_strict_attempt(authority.learner_id);
 IF active.attempt_id IS NOT NULL THEN
  -- Only the active practical attempt in this membership remains reachable,
  -- in any interface language. A strict theory attempt hides every row.
  IF active.tenant_id=authority.tenant_id THEN
   RETURN QUERY
   SELECT blueprint.id,blueprint.title,program.name,blueprint.duration_seconds,owned.id,
    blueprint.access_profile
   FROM simulation.attempt AS owned
   JOIN examination.practical_blueprint AS blueprint ON blueprint.id=owned.practical_blueprint_id
   JOIN content.lesson AS lesson ON lesson.edition_id=blueprint.edition_id
   JOIN catalog.program AS program ON program.program_id=lesson.program_id
   WHERE owned.id=active.attempt_id AND owned.tenant_id=authority.tenant_id
    AND owned.learner_id=authority.learner_id;
  END IF;
 ELSE
  RETURN QUERY
  SELECT blueprint.id,blueprint.title,program.name,blueprint.duration_seconds,owned.id,
   blueprint.access_profile
  FROM examination.practical_blueprint AS blueprint
  JOIN content.lesson AS lesson ON lesson.edition_id=blueprint.edition_id
  JOIN catalog.program AS program ON program.program_id=lesson.program_id
  LEFT JOIN LATERAL (
   SELECT latest.id FROM simulation.attempt latest
   WHERE latest.practical_blueprint_id=blueprint.id
    AND latest.tenant_id=authority.tenant_id AND latest.learner_id=authority.learner_id
   ORDER BY latest.created_at DESC,latest.id DESC LIMIT 1
  ) owned ON true
  WHERE lesson.locale=language
   AND (owned.id IS NOT NULL OR examination.practical_blueprint_is_eligible(blueprint.id))
  ORDER BY blueprint.title COLLATE "C",blueprint.id;
 END IF;
 IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
  SELECT FROM identity.session AS session
  WHERE session.token_hash=public.digest(session_token,'sha256')
   AND session.tenant_id=authority.tenant_id AND session.user_id=authority.learner_id
   AND session.expires_at>clock_timestamp() AND session.revoked_at IS NULL
 ) THEN
  RAISE EXCEPTION 'practical examination access is not authorized' USING ERRCODE='42501';
 END IF;
END
$function$;

-- The previous attempt is a compare-and-start key. Validate it only after
-- the existing admission lock, then reuse every first-start eligibility check.
-- A missing key always reopens the latest snapshot. A stale owned key does too.
CREATE FUNCTION examination.start_attempt(session_token text,requested_blueprint uuid,previous_attempt uuid)
RETURNS TABLE(status text,attempt_id uuid)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE p_tenant uuid; p_learner uuid; initial_profile text; auth record; active record;
 b record; existing uuid; existing_state text; recipe_count integer; first_ordinal integer; last_ordinal integer; valid_count integer;
 started timestamptz; created uuid; now_at timestamptz;
BEGIN
 IF session_token IS NULL OR octet_length(session_token)<>64 OR session_token!~'^[0-9A-Fa-f]{64}$' THEN
  RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN;
 END IF;
 SELECT s.tenant_id,s.user_id INTO p_tenant,p_learner FROM identity.session s
 WHERE s.token_hash=public.digest(session_token,'sha256') AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL;
 IF NOT FOUND THEN RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN; END IF;
 IF requested_blueprint IS NULL THEN RETURN QUERY SELECT 'invalid'::text,NULL::uuid; RETURN; END IF;
 SELECT x.access_profile INTO initial_profile FROM examination.blueprint x WHERE x.id=requested_blueprint;
 IF initial_profile='strict-theory-closed-book/1' THEN
  PERFORM pg_advisory_xact_lock(examination.learner_policy_key(p_learner));
 ELSE
  PERFORM pg_advisory_xact_lock_shared(examination.learner_policy_key(p_learner));
 END IF;
 SELECT * INTO STRICT auth FROM examination.lock_learner_session(session_token,true);
 IF auth.status<>'authenticated' OR (auth.tenant_id,auth.learner_id) IS DISTINCT FROM (p_tenant,p_learner) THEN
  RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN;
 END IF;
 SELECT * INTO active FROM examination.active_strict_attempt(auth.learner_id);
 IF active.attempt_id IS NOT NULL AND (active.tenant_id<>auth.tenant_id OR NOT EXISTS(
  SELECT FROM examination.attempt a WHERE a.id=active.attempt_id AND a.blueprint_id=requested_blueprint
 )) THEN RETURN QUERY SELECT 'restricted'::text,NULL::uuid; RETURN; END IF;
 PERFORM pg_advisory_xact_lock(hashtextextended(requested_blueprint::text||':'||auth.tenant_id::text||':'||auth.learner_id::text,28));
 IF auth.expires_at<=clock_timestamp() THEN RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN; END IF;
 SELECT a.id,a.state INTO existing,existing_state FROM examination.attempt a WHERE a.blueprint_id=requested_blueprint
  AND a.tenant_id=auth.tenant_id AND a.learner_id=auth.learner_id
 ORDER BY a.started_at DESC,a.id DESC LIMIT 1 FOR UPDATE;
 IF previous_attempt IS NOT NULL AND NOT EXISTS(
  SELECT FROM examination.attempt prior WHERE prior.id=previous_attempt
   AND prior.blueprint_id=requested_blueprint
   AND prior.tenant_id=auth.tenant_id AND prior.learner_id=auth.learner_id
 ) THEN RETURN QUERY SELECT 'not_found'::text,NULL::uuid; RETURN; END IF;
 IF existing IS NOT NULL AND (previous_attempt IS DISTINCT FROM existing
    OR existing_state<>'submitted' OR initial_profile<>'timed-practice/1') THEN
  RETURN QUERY SELECT CASE WHEN auth.expires_at>clock_timestamp() THEN 'replayed' ELSE 'unauthenticated' END,existing; RETURN; END IF;
 SELECT x.*,p.listed INTO b FROM examination.blueprint x JOIN catalog.program p ON p.program_id=x.program_id
 WHERE x.id=requested_blueprint FOR SHARE OF x,p;
 IF auth.expires_at<=clock_timestamp() THEN RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN; END IF;
 IF NOT FOUND OR NOT b.available OR NOT b.listed THEN RETURN QUERY SELECT 'not_found'::text,NULL::uuid; RETURN; END IF;
 IF b.access_profile='strict-theory-closed-book/1' AND initial_profile IS DISTINCT FROM b.access_profile THEN
  RETURN QUERY SELECT 'busy'::text,NULL::uuid; RETURN;
 END IF;
 IF b.access_profile='strict-theory-closed-book/1' THEN
  now_at:=clock_timestamp();
  DELETE FROM examination.web_request_permit p WHERE p.learner_id=auth.learner_id AND p.expires_at<=now_at;
  IF EXISTS(SELECT FROM examination.web_request_permit p WHERE p.learner_id=auth.learner_id AND p.expires_at>now_at)
   OR EXISTS(SELECT FROM simulation.attempt l WHERE l.learner_id=auth.learner_id AND l.cleaned_at IS NULL)
   OR EXISTS(SELECT FROM simulation.terminal_lease t JOIN simulation.attempt l ON l.id=t.attempt_id
             WHERE l.learner_id=auth.learner_id AND t.expires_at>now_at)
  THEN RETURN QUERY SELECT 'busy'::text,NULL::uuid; RETURN; END IF;
 END IF;
 SELECT count(*),min(i.ordinal),max(i.ordinal) INTO recipe_count,first_ordinal,last_ordinal
 FROM examination.blueprint_item i WHERE i.blueprint_id=requested_blueprint;
 IF recipe_count NOT BETWEEN 1 AND 50 OR first_ordinal<>1 OR last_ordinal<>recipe_count THEN
  RETURN QUERY SELECT 'invalid'::text,NULL::uuid; RETURN;
 END IF;
 PERFORM i.ordinal FROM examination.blueprint_item i
 JOIN assessment.item_version v ON v.item_uuid=i.item_uuid
 JOIN assessment.item_key k USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
 JOIN assessment.approval ap USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
 WHERE i.blueprint_id=requested_blueprint AND v.program_id=b.program_id
  AND v.curriculum_version=b.curriculum_version AND v.locale=b.locale
 ORDER BY i.ordinal FOR SHARE OF i,v,k,ap;
 GET DIAGNOSTICS valid_count=ROW_COUNT;
 IF auth.expires_at<=clock_timestamp() THEN RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN; END IF;
 IF valid_count<>recipe_count THEN RETURN QUERY SELECT 'invalid'::text,NULL::uuid; RETURN; END IF;
 BEGIN
  started:=clock_timestamp();
  INSERT INTO examination.attempt(blueprint_id,tenant_id,learner_id,title,locale,duration_seconds,scoring_policy,access_profile,started_at,deadline_at)
  VALUES(requested_blueprint,auth.tenant_id,auth.learner_id,b.title,b.locale,b.duration_seconds,b.scoring_policy,b.access_profile,
         started,started+make_interval(secs=>b.duration_seconds)) RETURNING id INTO created;
  INSERT INTO examination.attempt_item(attempt_id,ordinal,item_uuid,prompt_id,prompt_revision,stem,options,correct_option_id,correct_feedback,incorrect_feedback)
  SELECT created,i.ordinal,v.item_uuid,v.item_id,v.revision,v.stem,v.options,k.correct_option_id,k.correct_feedback,k.incorrect_feedback
  FROM examination.blueprint_item i JOIN assessment.item_version v ON v.item_uuid=i.item_uuid
  JOIN assessment.item_key k USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
  WHERE i.blueprint_id=requested_blueprint ORDER BY i.ordinal;
  IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session s
   WHERE s.token_hash=public.digest(session_token,'sha256') AND s.tenant_id=auth.tenant_id AND s.user_id=auth.learner_id
    AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL)
  THEN RAISE EXCEPTION 'learner session expired' USING ERRCODE='P0028'; END IF;
 EXCEPTION WHEN SQLSTATE 'P0028' THEN RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN;
 END;
 RETURN QUERY SELECT 'created'::text,created;
END $f$;

REVOKE ALL ON FUNCTION examination.start_attempt(text,uuid,uuid) FROM PUBLIC;

CREATE OR REPLACE FUNCTION examination.start_attempt(session_token text,requested_blueprint uuid)
RETURNS TABLE(status text,attempt_id uuid)
LANGUAGE sql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $wrapper$
 SELECT * FROM examination.start_attempt($1,$2,NULL::uuid)
$wrapper$;

CREATE FUNCTION examination.start_practical_attempt(session_token text,requested_blueprint uuid,previous_attempt uuid)
RETURNS TABLE(status text,attempt_id uuid)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE principal_tenant uuid; principal_learner uuid; authority record; active record;
 initial_profile text; blueprint examination.practical_blueprint%ROWTYPE;
 existing_state text; existing_attempt uuid; created_attempt uuid; started_clock timestamptz; now_at timestamptz;
BEGIN
 IF session_token IS NULL OR octet_length(session_token)<>64
  OR session_token!~'^[0-9A-Fa-f]{64}$' THEN
  RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN;
 END IF;
 SELECT session.tenant_id,session.user_id INTO principal_tenant,principal_learner
 FROM identity.session AS session
 WHERE session.token_hash=public.digest(session_token,'sha256')
  AND session.expires_at>clock_timestamp() AND session.revoked_at IS NULL;
 IF NOT FOUND THEN RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN; END IF;
 IF requested_blueprint IS NULL THEN RETURN QUERY SELECT 'not_found'::text,NULL::uuid; RETURN; END IF;
 -- The profile is immutable, so this unlocked read selects the policy lock mode.
 -- Closed-book admission excludes every admitted learner operation, as for theory.
 SELECT configured.access_profile INTO initial_profile
 FROM examination.practical_blueprint AS configured WHERE configured.id=requested_blueprint;
 IF initial_profile='strict-practical-closed-book/1' THEN
  PERFORM pg_advisory_xact_lock(examination.learner_policy_key(principal_learner));
 ELSE
  PERFORM pg_advisory_xact_lock_shared(examination.learner_policy_key(principal_learner));
 END IF;
 -- SHARE blocks session revocation/deletion for this transaction while staying
 -- compatible with terminal ticket/lease foreign-key KEY SHARE acquisition.
 SELECT * INTO STRICT authority FROM examination.lock_learner_session(session_token,false);
 IF authority.status<>'authenticated'
  OR (authority.tenant_id,authority.learner_id)
     IS DISTINCT FROM (principal_tenant,principal_learner) THEN
  RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN;
 END IF;
 -- An active closed-book attempt admits only a replay of itself.
 SELECT * INTO active FROM examination.active_strict_attempt(authority.learner_id);
 IF active.attempt_id IS NOT NULL AND (active.tenant_id<>authority.tenant_id OR NOT EXISTS(
  SELECT FROM simulation.attempt AS attempt
  WHERE attempt.id=active.attempt_id AND attempt.practical_blueprint_id=requested_blueprint
 )) THEN
  RETURN QUERY SELECT 'restricted'::text,NULL::uuid; RETURN;
 END IF;
 -- Match ordinary lab ordering: learner policy, exact membership quota, row.
 PERFORM pg_advisory_xact_lock(hashtextextended(
  authority.tenant_id::text||authority.learner_id::text,17));
 IF authority.expires_at<=clock_timestamp() THEN
  RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN;
 END IF;
 SELECT attempt.id,attempt.state INTO existing_attempt,existing_state FROM simulation.attempt AS attempt
 WHERE attempt.practical_blueprint_id=requested_blueprint
  AND attempt.tenant_id=authority.tenant_id AND attempt.learner_id=authority.learner_id
 ORDER BY attempt.created_at DESC,attempt.id DESC LIMIT 1 FOR UPDATE;
 IF previous_attempt IS NOT NULL AND NOT EXISTS(
  SELECT FROM simulation.attempt prior WHERE prior.id=previous_attempt
   AND prior.practical_blueprint_id=requested_blueprint
   AND prior.tenant_id=authority.tenant_id AND prior.learner_id=authority.learner_id
 ) THEN RETURN QUERY SELECT 'not_found'::text,NULL::uuid; RETURN; END IF;
 IF existing_attempt IS NOT NULL AND (previous_attempt IS DISTINCT FROM existing_attempt
    OR existing_state NOT IN ('completed','failed','expired') OR initial_profile<>'timed-practice/1') THEN
  RETURN QUERY SELECT CASE WHEN authority.expires_at>clock_timestamp()
   THEN 'replayed' ELSE 'unauthenticated' END,existing_attempt;
  RETURN;
 END IF;
 -- Lock every current eligibility source before admission.  This is the locked
 -- form of practical_blueprint_is_eligible used by list.
 SELECT configured.* INTO blueprint
 FROM examination.practical_blueprint AS configured
 JOIN content.lesson AS lesson ON lesson.edition_id=configured.edition_id
 JOIN content.approval AS approval
  USING(program_id,curriculum_version,lesson_id,locale,revision)
 JOIN catalog.program AS program ON program.program_id=lesson.program_id
 JOIN simulation.scenario AS scenario
  ON scenario.id=configured.scenario_id
 AND scenario.program_id=lesson.program_id
 AND scenario.curriculum_version=lesson.curriculum_version
 AND scenario.objective_id=lesson.objective_id
 JOIN simulation.terminal_profile AS terminal
  ON terminal.scenario_fingerprint=configured.specification_hash
 WHERE configured.id=requested_blueprint AND configured.available
  AND program.listed AND scenario.approved
  AND configured.duration_seconds<=scenario.ttl_seconds
  AND configured.specification=scenario.specification
  AND configured.specification_hash=public.digest(scenario.specification::text,'sha256')
 FOR SHARE OF configured,lesson,approval,program,scenario,terminal;
 IF authority.expires_at<=clock_timestamp() THEN
  RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN;
 END IF;
 IF NOT FOUND THEN RETURN QUERY SELECT 'not_found'::text,NULL::uuid; RETURN; END IF;
 IF blueprint.access_profile='strict-practical-closed-book/1' THEN
  -- A blueprint created after the unlocked read was admitted under a shared lock.
  IF initial_profile IS DISTINCT FROM blueprint.access_profile THEN
   RETURN QUERY SELECT 'busy'::text,NULL::uuid; RETURN;
  END IF;
  -- Start the clock only after admitted requests, other laboratories and live
  -- terminal writers have finished. None can begin while the exclusive policy
  -- lock is held, and each one rechecks the restriction after acquiring it.
  now_at:=clock_timestamp();
  DELETE FROM examination.web_request_permit AS permit
  WHERE permit.learner_id=authority.learner_id AND permit.expires_at<=now_at;
  IF EXISTS(SELECT FROM examination.web_request_permit AS permit
            WHERE permit.learner_id=authority.learner_id AND permit.expires_at>now_at)
   OR EXISTS(SELECT FROM simulation.attempt AS laboratory
             WHERE laboratory.learner_id=authority.learner_id AND laboratory.cleaned_at IS NULL)
   OR EXISTS(SELECT FROM simulation.terminal_lease AS lease
             JOIN simulation.attempt AS laboratory ON laboratory.id=lease.attempt_id
             WHERE laboratory.learner_id=authority.learner_id AND lease.expires_at>now_at)
  THEN
   RETURN QUERY SELECT 'busy'::text,NULL::uuid; RETURN;
  END IF;
 END IF;
 IF (SELECT count(*) FROM simulation.attempt AS attempt
  WHERE attempt.tenant_id=authority.tenant_id AND attempt.learner_id=authority.learner_id
   AND attempt.state IN ('queued','provisioning','ready','capturing','assessing')
   AND attempt.expires_at>clock_timestamp())>=2 THEN
  RETURN QUERY SELECT 'limit'::text,NULL::uuid; RETURN;
 END IF;
 BEGIN
  started_clock:=clock_timestamp();
  INSERT INTO simulation.attempt(
   id,tenant_id,learner_id,edition_id,scenario_id,specification,
   state,created_at,expires_at,practical_blueprint_id,execution_provider
  ) VALUES(
   gen_random_uuid(),authority.tenant_id,authority.learner_id,
   blueprint.edition_id,blueprint.scenario_id,blueprint.specification,
   'queued',started_clock,
   started_clock+make_interval(secs=>blueprint.duration_seconds),blueprint.id,
   CASE blueprint.specification->>'format' WHEN 'kubernetes-exam/v1' THEN 'kubernetes-exam'
    ELSE 'container' END
  ) RETURNING id INTO created_attempt;
  IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
   SELECT FROM identity.session AS session
   WHERE session.token_hash=public.digest(session_token,'sha256')
    AND session.tenant_id=authority.tenant_id AND session.user_id=authority.learner_id
    AND session.expires_at>clock_timestamp() AND session.revoked_at IS NULL
  ) THEN RAISE EXCEPTION 'learner session expired' USING ERRCODE='P0075'; END IF;
 EXCEPTION WHEN SQLSTATE 'P0075' THEN
  RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN;
 END;
 RETURN QUERY SELECT 'created'::text,created_attempt;
END
$function$;

REVOKE ALL ON FUNCTION examination.start_practical_attempt(text,uuid,uuid) FROM PUBLIC;

CREATE OR REPLACE FUNCTION examination.start_practical_attempt(session_token text,requested_blueprint uuid)
RETURNS TABLE(status text,attempt_id uuid)
LANGUAGE sql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $wrapper$
 SELECT * FROM examination.start_practical_attempt($1,$2,NULL::uuid)
$wrapper$;

-- A visible attempt supplies the exact membership. Expand only practice
-- history, so a strict session never reveals past grades or other memberships.
CREATE FUNCTION examination.my_exam_history(session_token text,language text)
RETURNS TABLE(kind text,blueprint_id uuid,program_id text,passing_percent integer,
 attempt_id uuid,state text,score numeric,maximum numeric,started_at timestamptz,finished_at timestamptz,can_retake boolean)
LANGUAGE sql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
 SELECT 'theory',listed.blueprint_id,blueprint.program_id,
  CASE WHEN jsonb_typeof(inventory.document->'exam'->'passing_percent')='number'
   THEN round((inventory.document->'exam'->>'passing_percent')::numeric)::integer END,
  owned.id,owned.state,
  CASE WHEN jsonb_typeof(owned.result->'score')='number' THEN (owned.result->>'score')::numeric END,
  CASE WHEN jsonb_typeof(owned.result->'maximum')='number' THEN (owned.result->>'maximum')::numeric END,
  owned.started_at,owned.submitted_at,
  owned.id=listed.attempt_id AND owned.state='submitted' AND listed.access_profile='timed-practice/1'
   AND blueprint.available AND program.listed
 FROM examination.list_blueprints_with_profile($1,$2) AS listed
 JOIN examination.blueprint AS blueprint ON blueprint.id=listed.blueprint_id
 LEFT JOIN curriculum.inventory AS inventory
  ON inventory.program_id=blueprint.program_id AND inventory.version=blueprint.curriculum_version
 JOIN catalog.program AS program ON program.program_id=blueprint.program_id
 LEFT JOIN examination.attempt AS latest ON latest.id=listed.attempt_id
 LEFT JOIN examination.attempt AS owned ON owned.blueprint_id=listed.blueprint_id
  AND owned.tenant_id=latest.tenant_id AND owned.learner_id=latest.learner_id
  AND (owned.id=latest.id OR listed.access_profile='timed-practice/1')
 UNION ALL
 SELECT 'practical',listed.blueprint_id,lesson.program_id,
  CASE WHEN jsonb_typeof(inventory.document->'exam'->'passing_percent')='number'
   THEN round((inventory.document->'exam'->>'passing_percent')::numeric)::integer END,
  owned.id,owned.state,
  CASE WHEN jsonb_typeof(owned.result->'score')='number' THEN (owned.result->>'score')::numeric END,
  CASE WHEN jsonb_typeof(owned.result->'maximum')='number' THEN (owned.result->>'maximum')::numeric END,
  owned.created_at,
  CASE WHEN owned.state='completed' THEN coalesce(owned.submission_requested_at,owned.expires_at) END,
  owned.id=listed.attempt_id AND owned.state IN ('completed','failed','expired')
   AND listed.access_profile='timed-practice/1' AND examination.practical_blueprint_is_eligible(blueprint.id)
 FROM examination.list_practical_blueprints_with_profile($1,$2) AS listed
 JOIN examination.practical_blueprint AS blueprint ON blueprint.id=listed.blueprint_id
 JOIN content.lesson AS lesson ON lesson.edition_id=blueprint.edition_id
 LEFT JOIN curriculum.inventory AS inventory
  ON inventory.program_id=lesson.program_id AND inventory.version=lesson.curriculum_version
 LEFT JOIN simulation.attempt AS latest ON latest.id=listed.attempt_id
 LEFT JOIN simulation.attempt AS owned ON owned.practical_blueprint_id=listed.blueprint_id
  AND owned.tenant_id=latest.tenant_id AND owned.learner_id=latest.learner_id
  AND (owned.id=latest.id OR listed.access_profile='timed-practice/1')
$function$;

REVOKE ALL ON FUNCTION examination.my_exam_history(text,text) FROM PUBLIC;

COMMIT;
