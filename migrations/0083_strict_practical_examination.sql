BEGIN;

-- A practical blueprint can now request the closed-book policy. Like the
-- theoretical profile, it is part of the immutable blueprint identity, so an
-- attempt reads it through its pinned blueprint instead of copying it.
ALTER TABLE examination.practical_blueprint ADD COLUMN access_profile text NOT NULL
DEFAULT 'timed-practice/1'
CHECK(access_profile IN ('timed-practice/1','strict-practical-closed-book/1'));

CREATE OR REPLACE FUNCTION examination.protect_practical_blueprint()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
 IF TG_OP='DELETE' THEN
  RAISE EXCEPTION 'practical blueprint identity is immutable' USING ERRCODE='55000';
 END IF;
 IF (NEW.id,NEW.edition_id,NEW.scenario_id,NEW.title,NEW.duration_seconds,
     NEW.specification,NEW.specification_hash,NEW.created_at,NEW.access_profile)
    IS DISTINCT FROM
    (OLD.id,OLD.edition_id,OLD.scenario_id,OLD.title,OLD.duration_seconds,
     OLD.specification,OLD.specification_hash,OLD.created_at,OLD.access_profile) THEN
  RAISE EXCEPTION 'practical blueprint identity is immutable' USING ERRCODE='55000';
 END IF;
 RETURN NEW;
END
$function$;

-- Every closed-book attempt that currently restricts its learner. Strict
-- admission keeps this to at most one row: theory start refuses uncleaned
-- laboratories, and practical start refuses any other strict attempt. A
-- practical restriction ends at submission, like a theoretical one.
CREATE FUNCTION examination.active_strict_attempts(learner uuid)
RETURNS TABLE(attempt_id uuid,tenant_id uuid,deadline_at timestamptz)
LANGUAGE sql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
 SELECT theory.id,theory.tenant_id,theory.deadline_at FROM examination.attempt AS theory
 WHERE theory.learner_id=learner AND theory.access_profile='strict-theory-closed-book/1'
   AND theory.state='active' AND theory.deadline_at>clock_timestamp()
 UNION ALL
 SELECT practical.id,practical.tenant_id,practical.expires_at
 FROM simulation.attempt AS practical
 JOIN examination.practical_blueprint AS blueprint ON blueprint.id=practical.practical_blueprint_id
 WHERE practical.learner_id=learner AND practical.cleaned_at IS NULL
   AND blueprint.access_profile='strict-practical-closed-book/1'
   AND practical.state IN ('queued','provisioning','ready')
   AND practical.expires_at>clock_timestamp()
$f$;

-- Existing callers keep their signature and deny every operation while a
-- closed-book attempt of either kind is active.
CREATE OR REPLACE FUNCTION examination.active_strict_attempt(learner uuid)
RETURNS TABLE(attempt_id uuid,tenant_id uuid)
LANGUAGE sql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
 SELECT active.attempt_id,active.tenant_id
 FROM examination.active_strict_attempts(learner) AS active
 ORDER BY active.deadline_at,active.attempt_id LIMIT 1
$f$;

-- The single exception: operations on the active attempt itself, from its own
-- membership. NULL never matches, so a missing identity is always restricted,
-- and another membership cannot tell the active attempt from any other UUID.
CREATE FUNCTION examination.strict_attempt_restricts(learner uuid,tenant uuid,permitted_attempt uuid)
RETURNS boolean
LANGUAGE sql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
 SELECT EXISTS(
  SELECT FROM examination.active_strict_attempts(learner) AS active
  WHERE permitted_attempt IS NULL OR tenant IS NULL
   OR active.attempt_id<>permitted_attempt OR active.tenant_id<>tenant
 )
$f$;

CREATE FUNCTION examination.list_practical_blueprints_with_profile(session_token text,language text)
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
  LEFT JOIN simulation.attempt AS owned
   ON owned.practical_blueprint_id=blueprint.id
  AND owned.tenant_id=authority.tenant_id AND owned.learner_id=authority.learner_id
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

CREATE OR REPLACE FUNCTION examination.list_practical_blueprints(session_token text,language text)
RETURNS TABLE(blueprint_id uuid,title text,program_name text,duration_seconds integer,attempt_id uuid)
LANGUAGE sql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
 SELECT listed.blueprint_id,listed.title,listed.program_name,listed.duration_seconds,listed.attempt_id
 FROM examination.list_practical_blueprints_with_profile(session_token,language) AS listed
$f$;

CREATE OR REPLACE FUNCTION examination.start_practical_attempt(session_token text,requested_blueprint uuid)
RETURNS TABLE(status text,attempt_id uuid)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE principal_tenant uuid; principal_learner uuid; authority record; active record;
 initial_profile text; blueprint examination.practical_blueprint%ROWTYPE;
 existing_attempt uuid; created_attempt uuid; started_clock timestamptz; now_at timestamptz;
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
 SELECT attempt.id INTO existing_attempt FROM simulation.attempt AS attempt
 WHERE attempt.practical_blueprint_id=requested_blueprint
  AND attempt.tenant_id=authority.tenant_id AND attempt.learner_id=authority.learner_id
 FOR UPDATE;
 IF FOUND THEN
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
   state,created_at,expires_at,practical_blueprint_id
  ) VALUES(
   gen_random_uuid(),authority.tenant_id,authority.learner_id,
   blueprint.edition_id,blueprint.scenario_id,blueprint.specification,
   'queued',started_clock,
   started_clock+make_interval(secs=>blueprint.duration_seconds),blueprint.id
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

CREATE OR REPLACE FUNCTION examination.read_practical_attempt(session_token text,requested_attempt uuid)
RETURNS TABLE(title text,language text,remaining_seconds integer,state text,
 instructions text,expires_at timestamptz,result jsonb)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE principal_tenant uuid; principal_learner uuid; authority record;
 selected_attempt record; visible_state text; legal_evidence boolean;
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
 IF examination.strict_attempt_restricts(authority.learner_id,authority.tenant_id,requested_attempt) THEN RETURN; END IF;
 SELECT attempt.*,blueprint.title AS configured_title,lesson.locale AS configured_language
 INTO selected_attempt
 FROM simulation.attempt AS attempt
 JOIN examination.practical_blueprint AS blueprint
  ON blueprint.id=attempt.practical_blueprint_id
 JOIN content.lesson AS lesson ON lesson.edition_id=attempt.edition_id
 WHERE attempt.id=requested_attempt AND attempt.tenant_id=authority.tenant_id
  AND attempt.learner_id=authority.learner_id;
 IF NOT FOUND THEN RETURN; END IF;
 SELECT EXISTS(
  SELECT FROM simulation.submission AS submission
  WHERE submission.attempt_id=selected_attempt.id
   AND selected_attempt.submission_requested_at IS NOT NULL
   AND selected_attempt.submission_requested_at<=submission.sealed_at
   AND submission.sealed_at<selected_attempt.expires_at
 ) INTO legal_evidence;
 visible_state:=CASE
  WHEN selected_attempt.state IN ('completed','failed','expired') THEN selected_attempt.state
  -- Capturing may have obtained a trusted pre-deadline seal timestamp before
  -- the paused-runtime copy commits.  Let the worker resolve that admitted
  -- submission; final grading still requires the legal committed snapshot.
  WHEN selected_attempt.state IN ('capturing','assessing') THEN selected_attempt.state
  WHEN selected_attempt.expires_at>clock_timestamp() THEN selected_attempt.state
  ELSE 'expired' END;
 RETURN QUERY SELECT selected_attempt.configured_title::text,
  selected_attempt.configured_language::text,
  greatest(0,ceil(extract(epoch FROM
   selected_attempt.expires_at-clock_timestamp()))::integer),
  visible_state,selected_attempt.specification->>'instructions',
  selected_attempt.expires_at,
  CASE WHEN visible_state='completed' AND legal_evidence
   THEN selected_attempt.result ELSE NULL::jsonb END;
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

CREATE FUNCTION examination.read_practical_attempt_with_profile(session_token text,requested_attempt uuid)
RETURNS TABLE(title text,language text,remaining_seconds integer,state text,
 instructions text,expires_at timestamptz,result jsonb,access_profile text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE viewed record; profile text;
BEGIN
 SELECT * INTO viewed FROM examination.read_practical_attempt(session_token,requested_attempt);
 IF NOT FOUND THEN RETURN; END IF;
 SELECT blueprint.access_profile INTO STRICT profile
 FROM simulation.attempt AS attempt
 JOIN examination.practical_blueprint AS blueprint ON blueprint.id=attempt.practical_blueprint_id
 WHERE attempt.id=requested_attempt;
 RETURN QUERY SELECT viewed.title,viewed.language,viewed.remaining_seconds,viewed.state,
  viewed.instructions,viewed.expires_at,viewed.result,profile;
END
$function$;

CREATE OR REPLACE FUNCTION examination.submit_practical_attempt(session_token text,requested_attempt uuid)
RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE principal_tenant uuid; principal_learner uuid; authority record;
 selected_attempt simulation.attempt%ROWTYPE;
 previous_tenant text:=current_setting('learning.tenant',true);
 previous_user text:=current_setting('learning.user',true); accepted boolean;
BEGIN
 IF session_token IS NULL OR octet_length(session_token)<>64
  OR session_token!~'^[0-9A-Fa-f]{64}$' THEN RETURN 'unauthenticated'; END IF;
 SELECT session.tenant_id,session.user_id INTO principal_tenant,principal_learner
 FROM identity.session AS session
 WHERE session.token_hash=public.digest(session_token,'sha256')
  AND session.expires_at>clock_timestamp() AND session.revoked_at IS NULL;
 IF NOT FOUND THEN RETURN 'unauthenticated'; END IF;
 PERFORM pg_advisory_xact_lock_shared(examination.learner_policy_key(principal_learner));
 SELECT * INTO STRICT authority FROM examination.lock_learner_session(session_token,false);
 IF authority.status<>'authenticated'
  OR (authority.tenant_id,authority.learner_id)
     IS DISTINCT FROM (principal_tenant,principal_learner) THEN RETURN 'unauthenticated'; END IF;
 IF examination.strict_attempt_restricts(authority.learner_id,authority.tenant_id,requested_attempt) THEN
  RETURN 'restricted';
 END IF;
 SELECT attempt.* INTO selected_attempt FROM simulation.attempt AS attempt
 WHERE attempt.id=requested_attempt AND attempt.practical_blueprint_id IS NOT NULL
  AND attempt.tenant_id=authority.tenant_id AND attempt.learner_id=authority.learner_id
 FOR UPDATE;
 IF NOT FOUND THEN RETURN 'not_found'; END IF;
 IF authority.expires_at<=clock_timestamp() THEN RETURN 'unauthenticated'; END IF;
 IF selected_attempt.state IN ('capturing','assessing','completed') THEN RETURN 'replayed'; END IF;
 IF selected_attempt.state<>'ready' OR selected_attempt.expires_at<=clock_timestamp() THEN
  RETURN 'unavailable';
 END IF;
 BEGIN
  PERFORM set_config('learning.tenant',authority.tenant_id::text,true),
          set_config('learning.user',authority.learner_id::text,true);
  accepted:=simulation.submit_lab(selected_attempt.id);
  PERFORM set_config('learning.tenant',coalesce(previous_tenant,''),true),
          set_config('learning.user',coalesce(previous_user,''),true);
  IF NOT accepted THEN RETURN 'unavailable'; END IF;
  IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
   SELECT FROM identity.session AS session
   WHERE session.token_hash=public.digest(session_token,'sha256')
    AND session.tenant_id=authority.tenant_id AND session.user_id=authority.learner_id
    AND session.expires_at>clock_timestamp() AND session.revoked_at IS NULL
  ) THEN RAISE EXCEPTION 'learner session expired' USING ERRCODE='P0075'; END IF;
 EXCEPTION
  WHEN SQLSTATE 'P0075' THEN
  PERFORM set_config('learning.tenant',coalesce(previous_tenant,''),true),
          set_config('learning.user',coalesce(previous_user,''),true);
  RETURN 'unauthenticated';
  WHEN SQLSTATE 'P0076' THEN
   PERFORM set_config('learning.tenant',coalesce(previous_tenant,''),true),
           set_config('learning.user',coalesce(previous_user,''),true);
   RETURN 'unavailable';
 END;
 RETURN 'submitted';
END
$function$;

-- Terminal authority admits the active closed-book practical attempt and
-- nothing else. CREATE OR REPLACE preserves the HTTP and broker grants.

CREATE OR REPLACE FUNCTION simulation.issue_terminal_ticket(
    session_token text, requested_attempt uuid, ticket_hash bytea, request_origin text
)
RETURNS TABLE(status text,ticket_expires_at timestamptz,attempt_expires_at timestamptz)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog AS $function$
DECLARE
    caller identity.session%ROWTYPE;
    principal_tenant uuid;
    principal_learner uuid;
    principal_session bytea;
    attempt simulation.attempt%ROWTYPE;
    runtime simulation.terminal_runtime%ROWTYPE;
    current_timepoint timestamptz;
    deadline timestamptz;
BEGIN
    IF session_token IS NULL OR octet_length(session_token)<>64 THEN
        RETURN QUERY SELECT 'unauthenticated'::text,NULL::timestamptz,NULL::timestamptz;
        RETURN;
    END IF;
    IF octet_length(ticket_hash) IS DISTINCT FROM 32 OR request_origin IS NULL
       OR length(request_origin) NOT BETWEEN 1 AND 512 THEN
        RETURN QUERY SELECT 'invalid'::text,NULL::timestamptz,NULL::timestamptz;
        RETURN;
    END IF;
    SELECT s.* INTO caller FROM identity.session s
    WHERE s.token_hash=public.digest(session_token,'sha256')
      AND s.revoked_at IS NULL AND s.expires_at>clock_timestamp();
    IF NOT FOUND THEN
        RETURN QUERY SELECT 'unauthenticated'::text,NULL::timestamptz,NULL::timestamptz;
        RETURN;
    END IF;
    principal_tenant := caller.tenant_id;
    principal_learner := caller.user_id;
    principal_session := caller.token_hash;
    PERFORM pg_advisory_xact_lock_shared(examination.learner_policy_key(principal_learner));
    -- Retain the existing rate limit across this membership's attempts/sessions.
    PERFORM pg_advisory_xact_lock(hashtextextended(principal_tenant::text||principal_learner::text,18));
    SELECT a.* INTO attempt FROM simulation.attempt a
    WHERE a.id=requested_attempt AND a.tenant_id=principal_tenant
      AND a.learner_id=principal_learner FOR UPDATE;
    SELECT s.* INTO caller FROM identity.session s
    WHERE s.token_hash=principal_session AND s.tenant_id=principal_tenant
      AND s.user_id=principal_learner
      AND s.revoked_at IS NULL AND s.expires_at>clock_timestamp();
    IF NOT FOUND THEN
        RETURN QUERY SELECT 'unauthenticated'::text,NULL::timestamptz,NULL::timestamptz;
        RETURN;
    END IF;
    IF attempt.id IS NULL THEN
        RETURN QUERY SELECT 'not_found'::text,NULL::timestamptz,NULL::timestamptz;
        RETURN;
    END IF;
    IF examination.strict_attempt_restricts(principal_learner,principal_tenant,attempt.id) THEN
        RETURN QUERY SELECT 'restricted'::text,NULL::timestamptz,NULL::timestamptz;
        RETURN;
    END IF;
    current_timepoint := clock_timestamp();
    IF attempt.state<>'ready' OR attempt.expires_at<=current_timepoint OR EXISTS (
        SELECT FROM simulation.terminal_lease l
        WHERE l.attempt_id=attempt.id AND l.expires_at>current_timepoint
    ) THEN
        RETURN QUERY SELECT 'conflict'::text,NULL::timestamptz,NULL::timestamptz;
        RETURN;
    END IF;
    SELECT r.* INTO runtime FROM simulation.terminal_runtime r
    WHERE r.attempt_id=attempt.id
      AND r.scenario_fingerprint=public.digest(attempt.specification::text,'sha256');
    IF NOT FOUND THEN
        RETURN QUERY SELECT 'unavailable'::text,NULL::timestamptz,NULL::timestamptz;
        RETURN;
    END IF;
    IF (SELECT count(*) FROM simulation.terminal_ticket t
        JOIN identity.session s ON s.token_hash=t.session_hash
        WHERE s.tenant_id=principal_tenant AND s.user_id=principal_learner
          AND t.issued_at>current_timepoint-interval '1 minute')>=6 THEN
        RETURN QUERY SELECT 'throttled'::text,NULL::timestamptz,NULL::timestamptz;
        RETURN;
    END IF;
    deadline := least(current_timepoint+interval '30 seconds',caller.expires_at,attempt.expires_at);
    IF deadline<=current_timepoint THEN
        RETURN QUERY SELECT 'conflict'::text,NULL::timestamptz,NULL::timestamptz;
        RETURN;
    END IF;
    UPDATE simulation.terminal_ticket
    SET revoked_at=current_timepoint
    WHERE attempt_id=attempt.id AND session_hash=principal_session
      AND consumed_at IS NULL AND revoked_at IS NULL;
    INSERT INTO simulation.terminal_ticket(hash,attempt_id,generation,session_hash,origin,issued_at,expires_at)
    VALUES(ticket_hash,attempt.id,runtime.generation,principal_session,request_origin,current_timepoint,deadline);
    RETURN QUERY SELECT 'issued'::text,deadline,attempt.expires_at;
END
$function$;

CREATE OR REPLACE FUNCTION simulation.consume_terminal_ticket(
    ticket_hash bytea, request_origin text, requested_host uuid, new_connection uuid
)
RETURNS TABLE(attempt_id uuid,generation uuid,container_id text,lease_expires_at timestamptz,
              attempt_expires_at timestamptz,authority_time timestamptz)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog AS $function$
DECLARE
    context_attempt uuid;
    principal_tenant uuid;
    principal_learner uuid;
    principal_session bytea;
    current_timepoint timestamptz;
    candidate record;
BEGIN
    SELECT t.attempt_id,a.tenant_id,a.learner_id,t.session_hash
    INTO context_attempt,principal_tenant,principal_learner,principal_session
    FROM simulation.terminal_ticket t
    JOIN simulation.attempt a ON a.id=t.attempt_id
    JOIN identity.session s ON s.token_hash=t.session_hash
      AND s.tenant_id=a.tenant_id AND s.user_id=a.learner_id
    WHERE t.hash=ticket_hash;
    IF NOT FOUND THEN RETURN; END IF;
    PERFORM pg_advisory_xact_lock_shared(examination.learner_policy_key(principal_learner));
    PERFORM FROM simulation.attempt a
    WHERE a.id=context_attempt AND a.tenant_id=principal_tenant
      AND a.learner_id=principal_learner FOR UPDATE;
    IF NOT FOUND OR examination.strict_attempt_restricts(principal_learner,principal_tenant,context_attempt) THEN
        RETURN;
    END IF;
    current_timepoint := clock_timestamp();
    SELECT r.generation,r.container_id,a.expires_at AS attempt_deadline,
           s.expires_at AS session_deadline,t.session_hash INTO candidate
    FROM simulation.terminal_ticket t
    JOIN simulation.attempt a ON a.id=t.attempt_id
    JOIN simulation.terminal_runtime r ON r.attempt_id=a.id AND r.generation=t.generation
    JOIN identity.session s ON s.token_hash=t.session_hash
    WHERE t.hash=ticket_hash AND t.attempt_id=context_attempt
      AND t.session_hash=principal_session AND t.origin=request_origin
      AND t.revoked_at IS NULL AND t.consumed_at IS NULL
      AND t.expires_at>current_timepoint AND a.state='ready' AND a.expires_at>current_timepoint
      AND r.host_id=requested_host
      AND r.scenario_fingerprint=public.digest(a.specification::text,'sha256')
      AND s.revoked_at IS NULL AND s.expires_at>current_timepoint
      AND s.tenant_id=principal_tenant AND s.user_id=principal_learner
      AND a.tenant_id=principal_tenant AND a.learner_id=principal_learner;
    IF NOT FOUND OR EXISTS (
        SELECT FROM simulation.terminal_lease l
        WHERE l.attempt_id=context_attempt AND l.expires_at>current_timepoint
    ) THEN RETURN; END IF;
    lease_expires_at := least(current_timepoint+interval '10 seconds',candidate.attempt_deadline,candidate.session_deadline);
    UPDATE simulation.terminal_ticket t SET consumed_at=current_timepoint WHERE t.hash=ticket_hash;
    DELETE FROM simulation.terminal_lease l WHERE l.attempt_id=context_attempt;
    INSERT INTO simulation.terminal_lease(attempt_id,generation,session_hash,connection_id,expires_at)
    VALUES(context_attempt,candidate.generation,principal_session,new_connection,lease_expires_at);
    RETURN QUERY SELECT context_attempt,candidate.generation,candidate.container_id,lease_expires_at,
                        candidate.attempt_deadline,current_timepoint;
END
$function$;

CREATE OR REPLACE FUNCTION simulation.renew_terminal_lease(
    requested_attempt uuid, requested_connection uuid, requested_host uuid
)
RETURNS TABLE(lease_expires_at timestamptz,authority_time timestamptz)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog AS $function$
DECLARE
    principal_tenant uuid;
    principal_learner uuid;
    principal_session bytea;
    current_timepoint timestamptz;
BEGIN
    SELECT a.tenant_id,a.learner_id,l.session_hash
    INTO principal_tenant,principal_learner,principal_session
    FROM simulation.terminal_lease l
    JOIN simulation.attempt a ON a.id=l.attempt_id
    JOIN identity.session s ON s.token_hash=l.session_hash
      AND s.tenant_id=a.tenant_id AND s.user_id=a.learner_id
    WHERE l.attempt_id=requested_attempt AND l.connection_id=requested_connection;
    IF NOT FOUND THEN RETURN; END IF;
    PERFORM pg_advisory_xact_lock_shared(examination.learner_policy_key(principal_learner));
    PERFORM FROM simulation.attempt a
    WHERE a.id=requested_attempt AND a.tenant_id=principal_tenant
      AND a.learner_id=principal_learner FOR UPDATE;
    IF NOT FOUND OR examination.strict_attempt_restricts(principal_learner,principal_tenant,requested_attempt) THEN
        RETURN;
    END IF;
    current_timepoint := clock_timestamp();
    RETURN QUERY
    UPDATE simulation.terminal_lease l
       SET expires_at=least(current_timepoint+interval '10 seconds',a.expires_at,s.expires_at)
      FROM simulation.attempt a,simulation.terminal_runtime r,identity.session s
     WHERE l.attempt_id=requested_attempt AND l.connection_id=requested_connection
       AND l.session_hash=principal_session AND l.expires_at>current_timepoint
       AND r.attempt_id=l.attempt_id AND r.generation=l.generation
       AND r.host_id=requested_host
       AND r.scenario_fingerprint=public.digest(a.specification::text,'sha256')
       AND a.id=l.attempt_id AND a.state='ready' AND a.expires_at>current_timepoint
       AND a.tenant_id=principal_tenant AND a.learner_id=principal_learner
       AND s.token_hash=principal_session AND s.revoked_at IS NULL AND s.expires_at>current_timepoint
       AND s.tenant_id=principal_tenant AND s.user_id=principal_learner
    RETURNING l.expires_at,current_timepoint;
END
$function$;

CREATE OR REPLACE FUNCTION simulation.read_terminal_retention(
    used_ticket_hash bytea,requested_attempt uuid,requested_generation uuid,requested_host uuid
)
RETURNS TABLE(session_scope text,retention_expires_at timestamptz,authority_time timestamptz)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog AS $function$
DECLARE principal_tenant uuid;principal_learner uuid;principal_session bytea;
        current_timepoint timestamptz;
BEGIN
    IF octet_length(used_ticket_hash) IS DISTINCT FROM 32
       OR requested_attempt IS NULL OR requested_generation IS NULL OR requested_host IS NULL THEN
        RETURN;
    END IF;
    SELECT attempt.tenant_id,attempt.learner_id,ticket.session_hash
    INTO principal_tenant,principal_learner,principal_session
    FROM simulation.terminal_ticket AS ticket
    JOIN simulation.attempt AS attempt ON attempt.id=ticket.attempt_id
    JOIN identity.session AS session ON session.token_hash=ticket.session_hash
      AND session.tenant_id=attempt.tenant_id AND session.user_id=attempt.learner_id
    WHERE ticket.hash=used_ticket_hash AND ticket.attempt_id=requested_attempt
      AND ticket.generation=requested_generation AND ticket.consumed_at IS NOT NULL
      AND ticket.revoked_at IS NULL;
    IF NOT FOUND THEN RETURN; END IF;

    -- Match consume/renew/admit lock order, and take a fresh clock after waits.
    PERFORM pg_advisory_xact_lock_shared(examination.learner_policy_key(principal_learner));
    PERFORM FROM simulation.attempt AS attempt
    WHERE attempt.id=requested_attempt AND attempt.tenant_id=principal_tenant
      AND attempt.learner_id=principal_learner FOR UPDATE;
    IF NOT FOUND OR examination.strict_attempt_restricts(principal_learner,principal_tenant,requested_attempt) THEN
        RETURN;
    END IF;
    current_timepoint:=clock_timestamp();

    RETURN QUERY
    SELECT encode(public.digest(
               convert_to('matrix-terminal-retention/session-scope/v1:','UTF8')||ticket.session_hash,
               'sha256'),'hex'),
           least(attempt.expires_at,session.expires_at,current_timepoint+interval '30 seconds'),
           current_timepoint
    FROM simulation.terminal_ticket AS ticket
    JOIN simulation.attempt AS attempt ON attempt.id=ticket.attempt_id
    JOIN simulation.terminal_runtime AS runtime
      ON runtime.attempt_id=attempt.id AND runtime.generation=ticket.generation
    JOIN identity.session AS session ON session.token_hash=ticket.session_hash
    JOIN identity.membership AS membership
      ON membership.tenant_id=session.tenant_id AND membership.user_id=session.user_id
    WHERE ticket.hash=used_ticket_hash AND ticket.attempt_id=requested_attempt
      AND ticket.generation=requested_generation AND ticket.session_hash=principal_session
      AND ticket.consumed_at IS NOT NULL AND ticket.consumed_at<=current_timepoint
      AND ticket.revoked_at IS NULL
      -- Its single-use exchange already happened: ticket.expires_at is not a
      -- retention deadline and must not invalidate a still-authorized session.
      AND attempt.state='ready' AND attempt.expires_at>current_timepoint
      AND attempt.tenant_id=principal_tenant AND attempt.learner_id=principal_learner
      AND runtime.host_id=requested_host
      AND runtime.scenario_fingerprint=public.digest(attempt.specification::text,'sha256')
      AND session.revoked_at IS NULL AND session.expires_at>current_timepoint
      AND session.tenant_id=principal_tenant AND session.user_id=principal_learner;
END
$function$;

REVOKE ALL ON FUNCTION examination.active_strict_attempts(uuid),
 examination.strict_attempt_restricts(uuid,uuid,uuid),
 examination.list_practical_blueprints_with_profile(text,text),
 examination.read_practical_attempt_with_profile(text,uuid)
FROM PUBLIC;

COMMIT;
