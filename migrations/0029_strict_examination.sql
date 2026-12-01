BEGIN;

ALTER TABLE examination.blueprint ADD COLUMN access_profile text NOT NULL
DEFAULT 'timed-practice/1'
CHECK(access_profile IN ('timed-practice/1','strict-theory-closed-book/1'));
ALTER TABLE examination.attempt ADD COLUMN access_profile text NOT NULL
DEFAULT 'timed-practice/1'
CHECK(access_profile IN ('timed-practice/1','strict-theory-closed-book/1'));

CREATE INDEX examination_active_strict_attempt
ON examination.attempt(learner_id,deadline_at,tenant_id,id)
WHERE state='active' AND access_profile='strict-theory-closed-book/1';

CREATE INDEX uncleaned_labs_by_learner
ON simulation.attempt(learner_id) WHERE cleaned_at IS NULL;

CREATE TABLE examination.web_request_permit(
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL,
    learner_id uuid NOT NULL,
    -- Revocation suppresses the response. Retain the short lease even if the
    -- identity row is deleted, so a new exam waits for already admitted work.
    session_hash bytea NOT NULL CHECK(octet_length(session_hash)=32),
    issued_at timestamptz NOT NULL,
    expires_at timestamptz NOT NULL CHECK(expires_at>issued_at)
);
CREATE INDEX examination_web_permit_learner
ON examination.web_request_permit(learner_id,expires_at);
CREATE INDEX examination_web_permit_expiry
ON examination.web_request_permit(expires_at,id);

CREATE FUNCTION examination.learner_policy_key(learner uuid)
RETURNS bigint LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
SET search_path=pg_catalog,pg_temp
RETURN hashtextextended(learner::text,29);

CREATE FUNCTION examination.active_strict_attempt(learner uuid)
RETURNS TABLE(attempt_id uuid,tenant_id uuid)
LANGUAGE sql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
 SELECT a.id,a.tenant_id FROM examination.attempt a
 WHERE a.learner_id=learner AND a.access_profile='strict-theory-closed-book/1'
   AND a.state='active' AND a.deadline_at>clock_timestamp()
 ORDER BY a.deadline_at,a.id LIMIT 1
$f$;

CREATE FUNCTION examination.begin_web_request(session_token text,request_kind text,requested_attempt uuid)
RETURNS TABLE(status text,permit_id uuid,active_attempt_id uuid)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE p_tenant uuid; p_learner uuid; auth record; active record;
        now_at timestamptz; deadline timestamptz; made uuid;
BEGIN
 IF session_token IS NULL OR octet_length(session_token)<>64 OR session_token!~'^[0-9A-Fa-f]{64}$' THEN
  RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid,NULL::uuid; RETURN;
 END IF;
 SELECT s.tenant_id,s.user_id INTO p_tenant,p_learner FROM identity.session s
 WHERE s.token_hash=public.digest(session_token,'sha256') AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL;
 IF NOT FOUND THEN RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid,NULL::uuid; RETURN; END IF;
 PERFORM pg_advisory_xact_lock_shared(examination.learner_policy_key(p_learner));
 SELECT * INTO STRICT auth FROM examination.lock_learner_session(session_token,false);
 IF auth.status<>'authenticated' OR (auth.tenant_id,auth.learner_id) IS DISTINCT FROM (p_tenant,p_learner) THEN
  RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid,NULL::uuid; RETURN;
 END IF;
 DELETE FROM examination.web_request_permit permit
 WHERE permit.id IN (
  SELECT expired.id FROM examination.web_request_permit expired
  WHERE expired.expires_at<=statement_timestamp()
  ORDER BY expired.expires_at,expired.id LIMIT 32 FOR UPDATE SKIP LOCKED
 );
 SELECT * INTO active FROM examination.active_strict_attempt(auth.learner_id);
 IF request_kind IS NULL OR request_kind NOT IN ('study','resume','attempt') OR (request_kind='attempt' AND requested_attempt IS NULL) THEN
  RETURN QUERY SELECT 'restricted'::text,NULL::uuid,
   CASE WHEN active.tenant_id=auth.tenant_id THEN active.attempt_id ELSE NULL::uuid END; RETURN;
 END IF;
 IF active.attempt_id IS NOT NULL THEN
  IF active.tenant_id<>auth.tenant_id THEN
   RETURN QUERY SELECT 'restricted'::text,NULL::uuid,NULL::uuid; RETURN;
  END IF;
  IF request_kind='study' OR (request_kind='attempt' AND requested_attempt<>active.attempt_id) THEN
   RETURN QUERY SELECT 'restricted'::text,NULL::uuid,active.attempt_id; RETURN;
  END IF;
 END IF;
 now_at:=clock_timestamp();
 IF auth.expires_at<=now_at THEN
  RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid,NULL::uuid;
  RETURN;
 END IF;
 deadline:=now_at+interval '12 seconds';
 INSERT INTO examination.web_request_permit(tenant_id,learner_id,session_hash,issued_at,expires_at)
 VALUES(auth.tenant_id,auth.learner_id,public.digest(session_token,'sha256'),now_at,deadline)
 RETURNING id INTO made;
 IF least(deadline,auth.expires_at)<=clock_timestamp() THEN
  DELETE FROM examination.web_request_permit permit WHERE permit.id=made;
  RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid,NULL::uuid;
  RETURN;
 END IF;
 RETURN QUERY SELECT 'allowed'::text,made,active.attempt_id;
END $f$;

CREATE OR REPLACE FUNCTION examination.save_answer(
 session_token text,requested_attempt uuid,requested_ordinal integer,
 expected_revision integer,selected text,flagged boolean
) RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE guard text; auth record; a examination.attempt%ROWTYPE; i examination.attempt_item%ROWTYPE; outcome text;
BEGIN
 guard:=examination.exam_operation_guard(session_token,requested_attempt,true);
 IF guard='unauthenticated' THEN RETURN 'unauthenticated'; ELSIF guard<>'allowed' THEN RETURN 'restricted'; END IF;
 SELECT * INTO STRICT auth FROM examination.lock_learner_session(session_token,true);
 IF auth.status<>'authenticated' THEN RETURN 'unauthenticated'; END IF;
 IF requested_attempt IS NULL OR requested_ordinal IS NULL OR requested_ordinal NOT BETWEEN 1 AND 50
  OR expected_revision IS NULL OR expected_revision<0 OR flagged IS NULL THEN RETURN 'invalid'; END IF;
 BEGIN
  SELECT x.* INTO a FROM examination.attempt x WHERE x.id=requested_attempt
   AND x.tenant_id=auth.tenant_id AND x.learner_id=auth.learner_id FOR UPDATE;
  IF NOT FOUND THEN outcome:='not_found';
  ELSIF auth.expires_at<=clock_timestamp() THEN RAISE EXCEPTION 'expired' USING ERRCODE='P0028';
  ELSIF a.state='submitted' THEN outcome:='submitted';
  ELSIF a.deadline_at<=clock_timestamp() THEN outcome:='expired';
  ELSE
   SELECT x.* INTO i FROM examination.attempt_item x WHERE x.attempt_id=a.id AND x.ordinal=requested_ordinal FOR UPDATE;
   IF a.deadline_at<=clock_timestamp() THEN outcome:='expired';
   ELSIF NOT FOUND OR (selected IS NOT NULL AND NOT EXISTS(
    SELECT FROM jsonb_array_elements(i.options) e(o) WHERE o->>'id'=selected
   )) THEN outcome:='invalid';
   ELSIF i.selected_option IS NOT DISTINCT FROM selected AND i.flagged=flagged THEN outcome:='replayed';
   ELSIF i.answer_revision<>expected_revision THEN outcome:='stale';
   ELSE
    UPDATE examination.attempt_item x SET selected_option=$5,flagged=$6,answer_revision=x.answer_revision+1
    WHERE x.attempt_id=a.id AND x.ordinal=requested_ordinal;
    IF a.deadline_at<=clock_timestamp() THEN RAISE EXCEPTION 'deadline' USING ERRCODE='P0029'; END IF;
    outcome:='saved';
   END IF;
  END IF;
  IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session s
   WHERE s.token_hash=public.digest(session_token,'sha256') AND s.tenant_id=auth.tenant_id AND s.user_id=auth.learner_id
    AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL)
  THEN RAISE EXCEPTION 'expired' USING ERRCODE='P0028'; END IF;
 EXCEPTION WHEN SQLSTATE 'P0028' THEN RETURN 'unauthenticated'; WHEN SQLSTATE 'P0029' THEN RETURN 'expired'; END;
 RETURN outcome;
END $f$;

CREATE OR REPLACE FUNCTION examination.prepare_submission(session_token text,requested_attempt uuid)
RETURNS TABLE(status text,inputs jsonb) LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE guard text; auth record; a examination.attempt%ROWTYPE; grading jsonb;
BEGIN
 guard:=examination.exam_operation_guard(session_token,requested_attempt,true);
 IF guard='unauthenticated' THEN RETURN QUERY SELECT 'unauthenticated'::text,NULL::jsonb; RETURN;
 ELSIF guard<>'allowed' THEN RETURN QUERY SELECT 'restricted'::text,NULL::jsonb; RETURN; END IF;
 SELECT * INTO STRICT auth FROM examination.lock_learner_session(session_token,true);
 IF auth.status<>'authenticated' THEN RETURN QUERY SELECT 'unauthenticated'::text,NULL::jsonb; RETURN; END IF;
 BEGIN
  SELECT x.* INTO a FROM examination.attempt x WHERE x.id=requested_attempt
   AND x.tenant_id=auth.tenant_id AND x.learner_id=auth.learner_id FOR UPDATE;
  IF NOT FOUND THEN RETURN QUERY SELECT 'not_found'::text,NULL::jsonb; RETURN; END IF;
  IF auth.expires_at<=clock_timestamp() THEN RAISE EXCEPTION 'expired' USING ERRCODE='P0028'; END IF;
  IF a.state='submitted' THEN RETURN QUERY SELECT 'replayed'::text,NULL::jsonb; RETURN; END IF;
  SELECT jsonb_agg(jsonb_build_object('ordinal',i.ordinal,'prompt_id',i.prompt_id,'stem',i.stem,'options',i.options,
   'correct_option_id',i.correct_option_id,'correct_feedback',i.correct_feedback,
   'incorrect_feedback',i.incorrect_feedback,'selected',i.selected_option) ORDER BY i.ordinal)
  INTO grading FROM examination.attempt_item i WHERE i.attempt_id=a.id;
  UPDATE examination.attempt x SET prepared_xid=pg_current_xact_id() WHERE x.id=a.id;
  IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session s
   WHERE s.token_hash=public.digest(session_token,'sha256') AND s.tenant_id=auth.tenant_id AND s.user_id=auth.learner_id
    AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL)
  THEN RAISE EXCEPTION 'expired' USING ERRCODE='P0028'; END IF;
  RETURN QUERY SELECT 'ready'::text,grading;
 EXCEPTION WHEN SQLSTATE 'P0028' THEN RETURN QUERY SELECT 'unauthenticated'::text,NULL::jsonb; END;
END $f$;

CREATE OR REPLACE FUNCTION examination.finish_submission(session_token text,requested_attempt uuid,graded_result jsonb)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE guard text; auth record; a examination.attempt%ROWTYPE; outcome text;
BEGIN
 guard:=examination.exam_operation_guard(session_token,requested_attempt,true);
 IF guard='unauthenticated' THEN RETURN 'unauthenticated'; ELSIF guard<>'allowed' THEN RETURN 'restricted'; END IF;
 SELECT * INTO STRICT auth FROM examination.lock_learner_session(session_token,true);
 IF auth.status<>'authenticated' THEN RETURN 'unauthenticated'; END IF;
 BEGIN
  SELECT x.* INTO a FROM examination.attempt x WHERE x.id=requested_attempt
   AND x.tenant_id=auth.tenant_id AND x.learner_id=auth.learner_id FOR UPDATE;
  IF NOT FOUND THEN outcome:='not_found';
  ELSIF auth.expires_at<=clock_timestamp() THEN RAISE EXCEPTION 'expired' USING ERRCODE='P0028';
  ELSIF a.state='submitted' THEN outcome:=CASE WHEN a.result=graded_result THEN 'replayed' ELSE 'conflict' END;
  ELSIF NOT examination.valid_submission_result(a.id,graded_result) THEN outcome:='invalid';
  ELSIF a.prepared_xid IS DISTINCT FROM pg_current_xact_id() THEN outcome:='invalid';
  ELSE UPDATE examination.attempt x SET state='submitted',result=graded_result,submitted_at=clock_timestamp(),prepared_xid=NULL
       WHERE x.id=a.id; outcome:='submitted'; END IF;
  IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session s
   WHERE s.token_hash=public.digest(session_token,'sha256') AND s.tenant_id=auth.tenant_id AND s.user_id=auth.learner_id
    AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL)
  THEN RAISE EXCEPTION 'expired' USING ERRCODE='P0028'; END IF;
 EXCEPTION WHEN SQLSTATE 'P0028' THEN RETURN 'unauthenticated'; END;
 RETURN outcome;
END $f$;

CREATE FUNCTION examination.list_blueprints_with_profile(session_token text,language text)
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
  LEFT JOIN examination.attempt a ON a.blueprint_id=b.id AND a.tenant_id=auth.tenant_id AND a.learner_id=auth.learner_id
  WHERE b.locale=language AND ((b.available AND p.listed) OR a.id IS NOT NULL)
  ORDER BY b.title COLLATE "C",b.id;
 END IF;
 IF auth.expires_at<=clock_timestamp() THEN RAISE EXCEPTION 'examination access is not authorized' USING ERRCODE='42501'; END IF;
END $f$;

CREATE OR REPLACE FUNCTION examination.list_blueprints(session_token text,language text)
RETURNS TABLE(blueprint_id uuid,title text,program_name text,duration_seconds integer,item_count bigint,attempt_id uuid)
LANGUAGE sql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
 SELECT x.blueprint_id,x.title,x.program_name,x.duration_seconds,x.item_count,x.attempt_id
 FROM examination.list_blueprints_with_profile(session_token,language) x
$f$;

CREATE OR REPLACE FUNCTION examination.start_attempt(session_token text,requested_blueprint uuid)
RETURNS TABLE(status text,attempt_id uuid)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE p_tenant uuid; p_learner uuid; initial_profile text; auth record; active record;
 b record; existing uuid; recipe_count integer; first_ordinal integer; last_ordinal integer; valid_count integer;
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
 SELECT a.id INTO existing FROM examination.attempt a WHERE a.blueprint_id=requested_blueprint
  AND a.tenant_id=auth.tenant_id AND a.learner_id=auth.learner_id FOR UPDATE;
 IF FOUND THEN RETURN QUERY SELECT CASE WHEN auth.expires_at>clock_timestamp() THEN 'replayed' ELSE 'unauthenticated' END,existing; RETURN; END IF;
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

CREATE FUNCTION examination.finish_web_request(session_token text,permit_id uuid)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE p_tenant uuid; p_learner uuid; auth record; lease_deadline timestamptz; now_at timestamptz;
BEGIN
 IF permit_id IS NULL OR session_token IS NULL OR octet_length(session_token)<>64 OR session_token!~'^[0-9A-Fa-f]{64}$' THEN RETURN false; END IF;
 SELECT s.tenant_id,s.user_id INTO p_tenant,p_learner FROM identity.session s
 WHERE s.token_hash=public.digest(session_token,'sha256') AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL;
 IF NOT FOUND THEN RETURN false; END IF;
 PERFORM pg_advisory_xact_lock_shared(examination.learner_policy_key(p_learner));
 SELECT * INTO STRICT auth FROM examination.lock_learner_session(session_token,false);
 IF auth.status<>'authenticated' OR (auth.tenant_id,auth.learner_id) IS DISTINCT FROM (p_tenant,p_learner) THEN RETURN false; END IF;
 now_at:=clock_timestamp();
 DELETE FROM examination.web_request_permit p
 WHERE p.id=permit_id AND p.session_hash=public.digest(session_token,'sha256')
   AND p.tenant_id=auth.tenant_id AND p.learner_id=auth.learner_id
   AND p.expires_at>now_at AND auth.expires_at>now_at RETURNING p.expires_at INTO lease_deadline;
 RETURN lease_deadline IS NOT NULL AND least(lease_deadline,auth.expires_at)>clock_timestamp();
END $f$;

CREATE OR REPLACE FUNCTION examination.protect_released_blueprint()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $f$
BEGIN
 IF EXISTS(SELECT FROM examination.blueprint_release r WHERE r.blueprint_id=OLD.id) THEN
  IF TG_OP='DELETE' THEN RAISE EXCEPTION 'released examination blueprints cannot be deleted' USING ERRCODE='55000'; END IF;
  IF NEW.id IS DISTINCT FROM OLD.id OR NEW.program_id IS DISTINCT FROM OLD.program_id
   OR NEW.curriculum_version IS DISTINCT FROM OLD.curriculum_version OR NEW.locale IS DISTINCT FROM OLD.locale
   OR NEW.title IS DISTINCT FROM OLD.title OR NEW.duration_seconds IS DISTINCT FROM OLD.duration_seconds
   OR NEW.scoring_policy IS DISTINCT FROM OLD.scoring_policy OR NEW.access_profile IS DISTINCT FROM OLD.access_profile
  THEN RAISE EXCEPTION 'released examination blueprint identity is immutable' USING ERRCODE='55000'; END IF;
 END IF;
 RETURN CASE WHEN TG_OP='DELETE' THEN OLD ELSE NEW END;
END $f$;

CREATE OR REPLACE FUNCTION examination.protect_attempt_snapshot()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $f$
BEGIN
 IF NEW.id IS DISTINCT FROM OLD.id OR NEW.blueprint_id IS DISTINCT FROM OLD.blueprint_id
  OR NEW.tenant_id IS DISTINCT FROM OLD.tenant_id OR NEW.learner_id IS DISTINCT FROM OLD.learner_id
  OR NEW.title IS DISTINCT FROM OLD.title OR NEW.locale IS DISTINCT FROM OLD.locale
  OR NEW.duration_seconds IS DISTINCT FROM OLD.duration_seconds OR NEW.scoring_policy IS DISTINCT FROM OLD.scoring_policy
  OR NEW.access_profile IS DISTINCT FROM OLD.access_profile OR NEW.started_at IS DISTINCT FROM OLD.started_at
  OR NEW.deadline_at IS DISTINCT FROM OLD.deadline_at
 THEN RAISE EXCEPTION 'examination attempt snapshot is immutable' USING ERRCODE='55000'; END IF;
 RETURN NEW;
END $f$;

CREATE FUNCTION examination.exam_operation_guard(token text,requested uuid,write_access boolean)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE p_tenant uuid; p_learner uuid; auth record; active record;
BEGIN
 IF token IS NULL OR octet_length(token)<>64 OR token!~'^[0-9A-Fa-f]{64}$' THEN RETURN 'unauthenticated'; END IF;
 SELECT s.tenant_id,s.user_id INTO p_tenant,p_learner FROM identity.session s
 WHERE s.token_hash=public.digest(token,'sha256') AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL;
 IF NOT FOUND THEN RETURN 'unauthenticated'; END IF;
 PERFORM pg_advisory_xact_lock_shared(examination.learner_policy_key(p_learner));
 SELECT * INTO STRICT auth FROM examination.lock_learner_session(token,write_access);
 IF auth.status<>'authenticated' OR (auth.tenant_id,auth.learner_id) IS DISTINCT FROM (p_tenant,p_learner) THEN
  RETURN 'unauthenticated';
 END IF;
 SELECT * INTO active FROM examination.active_strict_attempt(auth.learner_id);
 IF active.attempt_id IS NOT NULL AND (active.tenant_id<>auth.tenant_id OR active.attempt_id<>requested) THEN
  RETURN 'restricted';
 END IF;
 RETURN 'allowed';
END $f$;

CREATE OR REPLACE FUNCTION examination.read_attempt(session_token text,requested_attempt uuid)
RETURNS TABLE(title text,locale text,remaining_seconds integer,state text,items jsonb,result jsonb)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE guard text; auth record; chosen examination.attempt%ROWTYPE; visible_state text; remaining integer; visible_items jsonb;
BEGIN
 guard:=examination.exam_operation_guard(session_token,requested_attempt,false);
 IF guard='unauthenticated' THEN RAISE EXCEPTION 'examination access is not authorized' USING ERRCODE='42501'; END IF;
 IF guard<>'allowed' THEN RETURN; END IF;
 SELECT * INTO STRICT auth FROM examination.lock_learner_session(session_token,false);
 IF auth.status<>'authenticated' THEN RAISE EXCEPTION 'examination access is not authorized' USING ERRCODE='42501'; END IF;
 SELECT a.* INTO chosen FROM examination.attempt a WHERE a.id=requested_attempt AND a.tenant_id=auth.tenant_id AND a.learner_id=auth.learner_id;
 IF NOT FOUND THEN RETURN; END IF;
 visible_state:=CASE WHEN chosen.state='submitted' THEN 'submitted' WHEN chosen.deadline_at<=clock_timestamp() THEN 'expired' ELSE 'active' END;
 remaining:=greatest(0,ceil(extract(epoch FROM chosen.deadline_at-clock_timestamp()))::integer);
 SELECT jsonb_agg(jsonb_build_object('ordinal',i.ordinal,'stem',i.stem,'options',i.options,'selected',i.selected_option,
  'flagged',i.flagged,'revision',i.answer_revision) ORDER BY i.ordinal) INTO visible_items
 FROM examination.attempt_item i WHERE i.attempt_id=chosen.id;
 RETURN QUERY SELECT chosen.title,chosen.locale,remaining,visible_state,visible_items,
  CASE WHEN visible_state='submitted' THEN chosen.result ELSE NULL::jsonb END;
 IF auth.expires_at<=clock_timestamp() THEN RAISE EXCEPTION 'examination access is not authorized' USING ERRCODE='42501'; END IF;
END $f$;

CREATE FUNCTION examination.read_attempt_with_profile(session_token text,requested_attempt uuid)
RETURNS TABLE(title text,locale text,remaining_seconds integer,state text,items jsonb,result jsonb,access_profile text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE viewed record; profile text;
BEGIN
 SELECT * INTO viewed FROM examination.read_attempt(session_token,requested_attempt);
 IF NOT FOUND THEN RETURN; END IF;
 SELECT a.access_profile INTO profile FROM examination.attempt a WHERE a.id=requested_attempt;
 RETURN QUERY SELECT viewed.title,viewed.locale,viewed.remaining_seconds,viewed.state,viewed.items,viewed.result,profile;
END $f$;

REVOKE ALL ON examination.web_request_permit FROM PUBLIC;
REVOKE ALL ON FUNCTION examination.learner_policy_key(uuid),examination.active_strict_attempt(uuid),
 examination.begin_web_request(text,text,uuid),examination.finish_web_request(text,uuid),
 examination.list_blueprints_with_profile(text,text),examination.read_attempt_with_profile(text,uuid),
 examination.exam_operation_guard(text,uuid,boolean) FROM PUBLIC;

COMMIT;
