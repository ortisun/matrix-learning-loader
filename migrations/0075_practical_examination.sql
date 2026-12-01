BEGIN;

CREATE TABLE examination.practical_blueprint (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    edition_id uuid NOT NULL REFERENCES content.lesson(edition_id),
    scenario_id uuid NOT NULL REFERENCES simulation.scenario(id),
    title text NOT NULL CHECK (length(btrim(title)) BETWEEN 1 AND 512),
    duration_seconds integer NOT NULL CHECK (duration_seconds BETWEEN 5 AND 7200),
    available boolean NOT NULL DEFAULT false,
    specification jsonb NOT NULL,
    specification_hash bytea NOT NULL CHECK (octet_length(specification_hash)=32),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);

-- Operators configure blueprints directly.  Pin executable input only after
-- resolving the exact approved lesson/scenario and its terminal allowlist row.
CREATE FUNCTION examination.pin_practical_blueprint()
RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE pinned_specification jsonb; approved_ttl integer;
BEGIN
 SELECT scenario.specification,scenario.ttl_seconds
 INTO pinned_specification,approved_ttl
 FROM content.lesson AS lesson
 JOIN content.approval AS approval
  USING(program_id,curriculum_version,lesson_id,locale,revision)
 JOIN catalog.program AS program ON program.program_id=lesson.program_id
 JOIN simulation.scenario AS scenario
  ON scenario.id=NEW.scenario_id
 AND scenario.program_id=lesson.program_id
 AND scenario.curriculum_version=lesson.curriculum_version
 AND scenario.objective_id=lesson.objective_id
 JOIN simulation.terminal_profile AS terminal
  ON terminal.scenario_fingerprint=public.digest(scenario.specification::text,'sha256')
 WHERE lesson.edition_id=NEW.edition_id AND program.listed AND scenario.approved
 FOR SHARE OF lesson,approval,program,scenario,terminal;
 IF NOT FOUND THEN
  RAISE EXCEPTION 'practical blueprint requires an approved terminal laboratory'
   USING ERRCODE='23514',CONSTRAINT='practical_blueprint_eligible';
 END IF;
 IF NEW.duration_seconds>approved_ttl THEN
  RAISE EXCEPTION 'practical duration exceeds the approved scenario lifetime'
   USING ERRCODE='23514',CONSTRAINT='practical_blueprint_duration';
 END IF;
 NEW.specification:=pinned_specification;
 NEW.specification_hash:=public.digest(pinned_specification::text,'sha256');
 RETURN NEW;
END
$function$;

CREATE TRIGGER practical_blueprint_pin
BEFORE INSERT ON examination.practical_blueprint
FOR EACH ROW EXECUTE FUNCTION examination.pin_practical_blueprint();

CREATE FUNCTION examination.protect_practical_blueprint()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
 IF TG_OP='DELETE' THEN
  RAISE EXCEPTION 'practical blueprint identity is immutable' USING ERRCODE='55000';
 END IF;
 IF (NEW.id,NEW.edition_id,NEW.scenario_id,NEW.title,NEW.duration_seconds,
     NEW.specification,NEW.specification_hash,NEW.created_at)
    IS DISTINCT FROM
    (OLD.id,OLD.edition_id,OLD.scenario_id,OLD.title,OLD.duration_seconds,
     OLD.specification,OLD.specification_hash,OLD.created_at) THEN
  RAISE EXCEPTION 'practical blueprint identity is immutable' USING ERRCODE='55000';
 END IF;
 RETURN NEW;
END
$function$;

CREATE TRIGGER practical_blueprint_identity
BEFORE UPDATE OR DELETE ON examination.practical_blueprint
FOR EACH ROW EXECUTE FUNCTION examination.protect_practical_blueprint();

-- Owned attempts do not use this current-eligibility rule, so withdrawal does
-- not strand an admitted learner.  Listing and new admission do use it.
CREATE FUNCTION examination.practical_blueprint_is_eligible(requested_blueprint uuid)
RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
 SELECT EXISTS(
  SELECT 1
  FROM examination.practical_blueprint AS blueprint
  JOIN content.lesson AS lesson ON lesson.edition_id=blueprint.edition_id
  JOIN content.approval AS approval
   USING(program_id,curriculum_version,lesson_id,locale,revision)
  JOIN catalog.program AS program ON program.program_id=lesson.program_id
  JOIN simulation.scenario AS scenario
   ON scenario.id=blueprint.scenario_id
  AND scenario.program_id=lesson.program_id
  AND scenario.curriculum_version=lesson.curriculum_version
  AND scenario.objective_id=lesson.objective_id
  JOIN simulation.terminal_profile AS terminal
   ON terminal.scenario_fingerprint=blueprint.specification_hash
  WHERE blueprint.id=requested_blueprint AND blueprint.available
   AND program.listed AND scenario.approved
   AND blueprint.duration_seconds<=scenario.ttl_seconds
   AND blueprint.specification=scenario.specification
   AND blueprint.specification_hash=public.digest(scenario.specification::text,'sha256')
 )
$function$;

ALTER TABLE simulation.attempt
 ADD COLUMN practical_blueprint_id uuid REFERENCES examination.practical_blueprint(id);

CREATE UNIQUE INDEX practical_attempt_owned
ON simulation.attempt(practical_blueprint_id,tenant_id,learner_id)
WHERE practical_blueprint_id IS NOT NULL;

-- The same simulation row owns provisioning, capture, grading and the result.
-- Its queued-at deadline is an immutable ceiling for terminal, seal and cleanup.
CREATE FUNCTION examination.protect_practical_attempt()
RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE blueprint examination.practical_blueprint%ROWTYPE;
BEGIN
 IF TG_OP='INSERT' THEN
  IF NEW.practical_blueprint_id IS NULL THEN RETURN NEW; END IF;
  SELECT configured.* INTO blueprint FROM examination.practical_blueprint AS configured
  WHERE configured.id=NEW.practical_blueprint_id;
  IF NOT FOUND OR NEW.edition_id IS DISTINCT FROM blueprint.edition_id
   OR NEW.scenario_id IS DISTINCT FROM blueprint.scenario_id
   OR NEW.specification IS DISTINCT FROM blueprint.specification
   OR NEW.state<>'queued' OR NEW.result IS NOT NULL
   OR NEW.expires_at IS DISTINCT FROM
      NEW.created_at+make_interval(secs=>blueprint.duration_seconds) THEN
   RAISE EXCEPTION 'practical attempt does not match its blueprint snapshot'
    USING ERRCODE='23514',CONSTRAINT='practical_attempt_snapshot';
  END IF;
  RETURN NEW;
 END IF;
 IF NEW.practical_blueprint_id IS DISTINCT FROM OLD.practical_blueprint_id THEN
  RAISE EXCEPTION 'practical attempt ownership is immutable' USING ERRCODE='55000';
 END IF;
 IF OLD.practical_blueprint_id IS NOT NULL THEN
  IF (NEW.id,NEW.tenant_id,NEW.learner_id,NEW.edition_id,NEW.scenario_id,
      NEW.specification,NEW.created_at,NEW.expires_at)
     IS DISTINCT FROM
     (OLD.id,OLD.tenant_id,OLD.learner_id,OLD.edition_id,OLD.scenario_id,
      OLD.specification,OLD.created_at,OLD.expires_at) THEN
   RAISE EXCEPTION 'practical attempt snapshot and deadline are immutable' USING ERRCODE='55000';
  END IF;
  IF OLD.submission_requested_at IS NOT NULL
   AND NEW.submission_requested_at IS DISTINCT FROM OLD.submission_requested_at THEN
   RAISE EXCEPTION 'practical submission request is immutable' USING ERRCODE='55000';
  END IF;
  -- Close the procedural check/update gap in the reused submit_lab function.
  -- The request timestamp is evaluated by that UPDATE and must itself precede
  -- the immutable deadline before ready may become capturing.
  IF OLD.state='ready' AND NEW.state='capturing'
   AND (NEW.submission_requested_at IS NULL
        OR NEW.submission_requested_at>=OLD.expires_at) THEN
   RAISE EXCEPTION 'practical submission deadline passed' USING ERRCODE='P0076';
  END IF;
  IF OLD.state='completed'
   AND (NEW.state,NEW.result) IS DISTINCT FROM (OLD.state,OLD.result) THEN
   RAISE EXCEPTION 'practical grade is immutable' USING ERRCODE='55000';
  END IF;
 END IF;
 RETURN NEW;
END
$function$;

CREATE TRIGGER practical_attempt_snapshot
BEFORE INSERT OR UPDATE ON simulation.attempt
FOR EACH ROW EXECUTE FUNCTION examination.protect_practical_attempt();

-- The worker records its trusted seal instant before reading guest state.  A
-- practical seal is legal only for a requested capture and before the deadline.
CREATE FUNCTION examination.require_timely_practical_seal()
RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE selected_attempt record;
BEGIN
 SELECT attempt.practical_blueprint_id,attempt.state,
        attempt.submission_requested_at,attempt.expires_at
 INTO selected_attempt
 FROM simulation.attempt AS attempt WHERE attempt.id=NEW.attempt_id
 FOR NO KEY UPDATE;
 IF selected_attempt.practical_blueprint_id IS NOT NULL
  AND (selected_attempt.state<>'capturing'
   OR selected_attempt.submission_requested_at IS NULL
   OR selected_attempt.submission_requested_at>NEW.sealed_at
   OR NEW.sealed_at>=selected_attempt.expires_at) THEN
  RAISE EXCEPTION 'practical evidence was not legally sealed before its deadline'
   USING ERRCODE='23514',CONSTRAINT='practical_submission_before_deadline';
 END IF;
 RETURN NEW;
END
$function$;

CREATE TRIGGER practical_submission_before_deadline
BEFORE INSERT ON simulation.submission
FOR EACH ROW EXECUTE FUNCTION examination.require_timely_practical_seal();

-- Keep trusted worker mistakes from producing an assessing/completed practical
-- result without the one legal evidence snapshot.  The worker inserts evidence
-- and changes capturing -> assessing in one transaction, so defer the check.
CREATE FUNCTION examination.require_practical_grade_evidence()
RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
 IF NEW.practical_blueprint_id IS NOT NULL AND NEW.state IN ('assessing','completed')
  AND NOT EXISTS(
   SELECT FROM simulation.submission AS submission
   WHERE submission.attempt_id=NEW.id
    AND NEW.submission_requested_at IS NOT NULL
    AND NEW.submission_requested_at<=submission.sealed_at
    AND submission.sealed_at<NEW.expires_at
  ) THEN
  RAISE EXCEPTION 'practical grade requires timely sealed evidence'
   USING ERRCODE='23514',CONSTRAINT='practical_grade_has_evidence';
 END IF;
 RETURN NULL;
END
$function$;

CREATE CONSTRAINT TRIGGER practical_grade_has_evidence
AFTER INSERT OR UPDATE OF state,result,submission_requested_at ON simulation.attempt
DEFERRABLE INITIALLY DEFERRED
FOR EACH ROW EXECUTE FUNCTION examination.require_practical_grade_evidence();

CREATE FUNCTION examination.list_practical_blueprints(session_token text,language text)
RETURNS TABLE(blueprint_id uuid,title text,program_name text,duration_seconds integer,attempt_id uuid)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE principal_tenant uuid; principal_learner uuid; authority record;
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
 -- Do not pass NULL to exam_operation_guard: its requested-attempt comparison
 -- is three-valued.  Practical access is denied learner-wide during strict theory.
 IF EXISTS(SELECT FROM examination.active_strict_attempt(authority.learner_id)) THEN RETURN; END IF;
 IF language IS NULL OR language NOT IN ('en-US','pt-BR') THEN RETURN; END IF;
 RETURN QUERY
 SELECT blueprint.id,blueprint.title,program.name,blueprint.duration_seconds,owned.id
 FROM examination.practical_blueprint AS blueprint
 JOIN content.lesson AS lesson ON lesson.edition_id=blueprint.edition_id
 JOIN catalog.program AS program ON program.program_id=lesson.program_id
 LEFT JOIN simulation.attempt AS owned
  ON owned.practical_blueprint_id=blueprint.id
 AND owned.tenant_id=authority.tenant_id AND owned.learner_id=authority.learner_id
 WHERE lesson.locale=language
  AND (owned.id IS NOT NULL OR examination.practical_blueprint_is_eligible(blueprint.id))
 ORDER BY blueprint.title COLLATE "C",blueprint.id;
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

CREATE FUNCTION examination.start_practical_attempt(session_token text,requested_blueprint uuid)
RETURNS TABLE(status text,attempt_id uuid)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE principal_tenant uuid; principal_learner uuid; authority record;
 blueprint examination.practical_blueprint%ROWTYPE; existing_attempt uuid;
 created_attempt uuid; started_clock timestamptz;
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
 PERFORM pg_advisory_xact_lock_shared(examination.learner_policy_key(principal_learner));
 -- SHARE blocks session revocation/deletion for this transaction while staying
 -- compatible with terminal ticket/lease foreign-key KEY SHARE acquisition.
 SELECT * INTO STRICT authority FROM examination.lock_learner_session(session_token,false);
 IF authority.status<>'authenticated'
  OR (authority.tenant_id,authority.learner_id)
     IS DISTINCT FROM (principal_tenant,principal_learner) THEN
  RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN;
 END IF;
 IF EXISTS(SELECT FROM examination.active_strict_attempt(authority.learner_id)) THEN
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

CREATE FUNCTION examination.read_practical_attempt(session_token text,requested_attempt uuid)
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
 IF EXISTS(SELECT FROM examination.active_strict_attempt(authority.learner_id)) THEN RETURN; END IF;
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

CREATE FUNCTION examination.submit_practical_attempt(session_token text,requested_attempt uuid)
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
 IF EXISTS(SELECT FROM examination.active_strict_attempt(authority.learner_id)) THEN RETURN 'restricted'; END IF;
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

REVOKE ALL ON TABLE examination.practical_blueprint FROM PUBLIC;
REVOKE ALL ON FUNCTION examination.pin_practical_blueprint(),
 examination.protect_practical_blueprint(),
 examination.practical_blueprint_is_eligible(uuid),
 examination.protect_practical_attempt(),
 examination.require_timely_practical_seal(),
 examination.require_practical_grade_evidence(),
 examination.list_practical_blueprints(text,text),
 examination.start_practical_attempt(text,uuid),
 examination.read_practical_attempt(text,uuid),
 examination.submit_practical_attempt(text,uuid)
FROM PUBLIC;

COMMIT;
