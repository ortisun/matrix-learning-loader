BEGIN;

-- Existing capture inserts take submission authority before their foreign-key
-- lock on attempt. Quiesce that edge first so the two ALTERs cannot deadlock a
-- live legacy worker during upgrade.
LOCK TABLE simulation.submission IN ACCESS EXCLUSIVE MODE;
LOCK TABLE simulation.attempt IN ACCESS EXCLUSIVE MODE;

ALTER TABLE simulation.attempt
 ADD COLUMN execution_provider text NOT NULL DEFAULT 'container',
 ADD CONSTRAINT attempt_execution_provider CHECK(execution_provider IN ('container','kind-rbac')),
 ADD CONSTRAINT attempt_execution_provider_document CHECK(
  (execution_provider='kind-rbac')=
  (coalesce(specification->>'format','')='kubernetes-scoped-role/v1')
 ),
 ADD CONSTRAINT supervised_kubernetes_attempt_shape CHECK(
  execution_provider<>'kind-rbac' OR (
   practical_blueprint_id IS NULL AND terminal_io_until IS NULL
   AND state IN ('capturing','assessing','completed','failed','expired')
  )
 );

ALTER TABLE simulation.attempt
 ADD CONSTRAINT attempt_id_execution_provider UNIQUE(id,execution_provider);
ALTER TABLE simulation.submission
 ADD COLUMN execution_provider text NOT NULL DEFAULT 'container'
  CHECK(execution_provider IN ('container','kind-rbac')),
 ADD CONSTRAINT submission_attempt_execution_provider_fkey
  FOREIGN KEY(attempt_id,execution_provider)
  REFERENCES simulation.attempt(id,execution_provider);

-- An operator opts an exact draft revision into supervised execution. The
-- fingerprint prevents a mutable legacy row from inheriting an old grant.
CREATE TABLE simulation.supervised_kubernetes_profile(
 scenario_id uuid PRIMARY KEY REFERENCES simulation.scenario(id) ON DELETE CASCADE,
 scenario_fingerprint bytea NOT NULL CHECK(octet_length(scenario_fingerprint)=32),
 granted_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 granted_by text NOT NULL DEFAULT session_user,
 UNIQUE(scenario_id,scenario_fingerprint)
);

CREATE TABLE simulation.supervised_kubernetes_policy(
 attempt_id uuid PRIMARY KEY REFERENCES simulation.attempt(id) ON DELETE CASCADE,
 policy jsonb NOT NULL CHECK(
  jsonb_typeof(policy)='object'
  AND octet_length(convert_to(policy::text,'UTF8'))<=32768
 ),
 lease_stage text CHECK(lease_stage IN ('capture','grade')),
 lease_id uuid UNIQUE,
 lease_issued_at timestamptz,
 lease_expires_at timestamptz,
 capture_retries smallint NOT NULL DEFAULT 0 CHECK(capture_retries BETWEEN 0 AND 3),
 grade_retries smallint NOT NULL DEFAULT 0 CHECK(grade_retries BETWEEN 0 AND 3),
 next_try timestamptz NOT NULL DEFAULT clock_timestamp(),
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 CHECK(
  (lease_stage IS NULL AND lease_id IS NULL
   AND lease_issued_at IS NULL AND lease_expires_at IS NULL)
  OR
  (lease_stage IS NOT NULL AND lease_id IS NOT NULL
   AND lease_issued_at IS NOT NULL AND lease_expires_at IS NOT NULL
   AND lease_expires_at>lease_issued_at)
 )
);
CREATE INDEX supervised_kubernetes_policy_due
ON simulation.supervised_kubernetes_policy(next_try,attempt_id);

CREATE OR REPLACE VIEW simulation.lesson_lab AS
SELECT e.edition_id,s.id,s.specification->>'title' AS title,
       s.specification->>'instructions' AS instructions,
       encode(public.digest(s.specification::text,'sha256'),'hex') AS scenario_fingerprint
FROM content.approved_edition e
JOIN simulation.scenario s USING(program_id,curriculum_version,objective_id)
WHERE s.approved
 AND coalesce(s.specification->>'format','')<>'kubernetes-scoped-role/v1';

CREATE FUNCTION simulation.valid_supervised_kubernetes_policy(candidate jsonb)
RETURNS boolean LANGUAGE plpgsql IMMUTABLE PARALLEL SAFE
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE rule jsonb; count_items integer; distinct_items integer;
BEGIN
 IF candidate IS NULL OR jsonb_typeof(candidate) IS DISTINCT FROM 'object'
  OR octet_length(convert_to(candidate::text,'UTF8'))>32768
  OR NOT candidate ? 'rules'
  OR (SELECT count(*) FROM jsonb_object_keys(candidate))<>1
  OR jsonb_typeof(candidate->'rules') IS DISTINCT FROM 'array'
  OR jsonb_array_length(candidate->'rules')>8
 THEN RETURN false; END IF;
 FOR rule IN SELECT value FROM jsonb_array_elements(candidate->'rules') LOOP
  IF jsonb_typeof(rule) IS DISTINCT FROM 'object'
   OR NOT rule ?& ARRAY['resources','verbs']
   OR (SELECT count(*) FROM jsonb_object_keys(rule))<>2
   OR jsonb_typeof(rule->'resources') IS DISTINCT FROM 'array'
   OR jsonb_typeof(rule->'verbs') IS DISTINCT FROM 'array'
   OR jsonb_array_length(rule->'resources') NOT BETWEEN 1 AND 3
   OR jsonb_array_length(rule->'verbs') NOT BETWEEN 1 AND 4
  THEN RETURN false; END IF;
  SELECT count(*),count(DISTINCT value::text)
  INTO count_items,distinct_items
  FROM jsonb_array_elements(rule->'resources') entry(value)
  WHERE jsonb_typeof(value)='string'
   AND value#>>'{}' IN ('configmaps','secrets','pods');
  IF count_items<>jsonb_array_length(rule->'resources')
   OR distinct_items<>count_items THEN RETURN false; END IF;
  SELECT count(*),count(DISTINCT value::text)
  INTO count_items,distinct_items
  FROM jsonb_array_elements(rule->'verbs') entry(value)
  WHERE jsonb_typeof(value)='string'
   AND value#>>'{}' IN ('get','list','watch','create');
  IF count_items<>jsonb_array_length(rule->'verbs')
   OR distinct_items<>count_items THEN RETURN false; END IF;
 END LOOP;
 RETURN true;
EXCEPTION WHEN OTHERS THEN RETURN false;
END
$function$;

CREATE FUNCTION simulation.valid_supervised_kubernetes_scenario(candidate jsonb,expected_objective text)
RETURNS boolean LANGUAGE plpgsql IMMUTABLE PARALLEL SAFE
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE version_value numeric;
BEGIN
 IF candidate IS NULL OR jsonb_typeof(candidate) IS DISTINCT FROM 'object'
  OR octet_length(convert_to(candidate::text,'UTF8'))>131072
  OR NOT candidate ?& ARRAY['format','id','version','objective','title','instructions','source','criteria']
  OR (SELECT count(*) FROM jsonb_object_keys(candidate))<>8
  OR jsonb_typeof(candidate->'format') IS DISTINCT FROM 'string'
  OR candidate->>'format' IS DISTINCT FROM 'kubernetes-scoped-role/v1'
  OR jsonb_typeof(candidate->'id') IS DISTINCT FROM 'string'
  OR length(candidate->>'id') NOT BETWEEN 1 AND 128
  OR candidate->>'id' !~ '^[A-Za-z0-9._-]+$'
  OR jsonb_typeof(candidate->'version') IS DISTINCT FROM 'number'
  OR candidate->>'version' !~ '^[0-9]+$'
  OR jsonb_typeof(candidate->'objective') IS DISTINCT FROM 'string'
  OR candidate->>'objective' IS DISTINCT FROM expected_objective
  OR jsonb_typeof(candidate->'title') IS DISTINCT FROM 'string'
  OR length(candidate->>'title') NOT BETWEEN 1 AND 512
  OR jsonb_typeof(candidate->'instructions') IS DISTINCT FROM 'string'
  OR length(btrim(candidate->>'instructions'))=0
  OR jsonb_typeof(candidate->'source') IS DISTINCT FROM 'string'
  OR candidate->>'source' !~ '^https://[^[:space:]]+$'
  OR jsonb_typeof(candidate->'criteria') IS DISTINCT FROM 'array'
  OR jsonb_array_length(candidate->'criteria') NOT BETWEEN 1 AND 8
 THEN RETURN false; END IF;
 version_value:=(candidate->>'version')::numeric;
 RETURN version_value=trunc(version_value) AND version_value BETWEEN 1 AND 4294967295;
EXCEPTION WHEN numeric_value_out_of_range OR invalid_text_representation THEN RETURN false;
END
$function$;

CREATE FUNCTION simulation.supervised_kubernetes_u32(candidate jsonb)
RETURNS bigint LANGUAGE plpgsql IMMUTABLE PARALLEL SAFE
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE parsed numeric;
BEGIN
 IF jsonb_typeof(candidate) IS DISTINCT FROM 'number'
  OR candidate#>>'{}' !~ '^[0-9]+$' THEN RETURN NULL; END IF;
 parsed:=(candidate#>>'{}')::numeric;
 IF parsed<>trunc(parsed) OR parsed NOT BETWEEN 0 AND 4294967295 THEN RETURN NULL; END IF;
 RETURN parsed::bigint;
EXCEPTION WHEN numeric_value_out_of_range OR invalid_text_representation THEN RETURN NULL;
END
$function$;

CREATE FUNCTION simulation.valid_supervised_kubernetes_submission(
 candidate jsonb,specification jsonb,policy_document jsonb
)
RETURNS boolean LANGUAGE plpgsql IMMUTABLE PARALLEL SAFE
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE observation jsonb; groups_count integer;
BEGIN
 IF candidate IS NULL OR jsonb_typeof(candidate) IS DISTINCT FROM 'object'
  OR octet_length(convert_to(candidate::text,'UTF8'))>1048576
  OR NOT candidate ?& ARRAY[
   'format','scenario','version','fingerprint','policy_fingerprint',
   'server_version','cluster','subject','role_binding','role_uid',
   'role_revision','observations'
  ]
  OR (SELECT count(*) FROM jsonb_object_keys(candidate))<>12
  OR jsonb_typeof(candidate->'format') IS DISTINCT FROM 'string'
  OR candidate->>'format' IS DISTINCT FROM 'kubernetes-sar/submission-v1'
  OR jsonb_typeof(candidate->'scenario') IS DISTINCT FROM 'string'
  OR candidate->>'scenario' IS DISTINCT FROM specification->>'id'
  OR jsonb_typeof(candidate->'version') IS DISTINCT FROM 'number'
  OR candidate->>'version' IS DISTINCT FROM specification->>'version'
  OR jsonb_typeof(candidate->'fingerprint') IS DISTINCT FROM 'string'
  OR candidate->>'fingerprint' IS DISTINCT FROM
     encode(public.digest(specification::text,'sha256'),'hex')
  OR candidate->>'fingerprint' !~ '^[0-9a-f]{64}$'
  OR jsonb_typeof(candidate->'policy_fingerprint') IS DISTINCT FROM 'string'
  OR candidate->>'policy_fingerprint' IS DISTINCT FROM
     encode(public.digest(policy_document::text,'sha256'),'hex')
  OR candidate->>'policy_fingerprint' !~ '^[0-9a-f]{64}$'
  OR jsonb_typeof(candidate->'server_version') IS DISTINCT FROM 'string'
  OR candidate->>'server_version'<>'v1.37.0'
  OR jsonb_typeof(candidate->'cluster') IS DISTINCT FROM 'string'
  OR candidate->>'cluster' !~ '^matrix-lab-[0-9a-f]{32}$'
  OR jsonb_typeof(candidate->'subject') IS DISTINCT FROM 'object'
  OR NOT candidate->'subject' ?& ARRAY['user','groups']
  OR (SELECT count(*) FROM jsonb_object_keys(candidate->'subject'))<>2
  OR jsonb_typeof(candidate->'subject'->'user') IS DISTINCT FROM 'string'
  OR length(candidate->'subject'->>'user') NOT BETWEEN 1 AND 512
  OR jsonb_typeof(candidate->'subject'->'groups') IS DISTINCT FROM 'array'
  OR jsonb_array_length(candidate->'subject'->'groups') NOT BETWEEN 1 AND 8
  OR jsonb_typeof(candidate->'role_binding') IS DISTINCT FROM 'object'
  OR NOT candidate->'role_binding' ?& ARRAY['uid','revision']
  OR (SELECT count(*) FROM jsonb_object_keys(candidate->'role_binding'))<>2
  OR jsonb_typeof(candidate->'role_binding'->'uid') IS DISTINCT FROM 'string'
  OR length(candidate->'role_binding'->>'uid') NOT BETWEEN 1 AND 128
  OR jsonb_typeof(candidate->'role_binding'->'revision') IS DISTINCT FROM 'string'
  OR length(candidate->'role_binding'->>'revision') NOT BETWEEN 1 AND 128
  OR jsonb_typeof(candidate->'role_uid') IS DISTINCT FROM 'string'
  OR candidate->>'role_uid' !~
     '^[0-9a-f]{8}-[0-9a-f]{4}-[1-5][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$'
  OR jsonb_typeof(candidate->'role_revision') IS DISTINCT FROM 'string'
  OR length(candidate->>'role_revision') NOT BETWEEN 1 AND 128
  OR jsonb_typeof(candidate->'observations') IS DISTINCT FROM 'array'
  OR jsonb_array_length(candidate->'observations') NOT BETWEEN 1 AND 24
 THEN RETURN false; END IF;
 SELECT count(*) INTO groups_count
 FROM jsonb_array_elements(candidate->'subject'->'groups') entry(value)
 WHERE jsonb_typeof(value)='string' AND length(value#>>'{}') BETWEEN 1 AND 256;
 IF groups_count<>jsonb_array_length(candidate->'subject'->'groups') THEN RETURN false; END IF;
 FOR observation IN SELECT value FROM jsonb_array_elements(candidate->'observations') LOOP
  IF jsonb_typeof(observation) IS DISTINCT FROM 'object'
   OR NOT observation ?& ARRAY['scope','resource','verb','allowed']
   OR (SELECT count(*) FROM jsonb_object_keys(observation))<>4
   OR jsonb_typeof(observation->'scope') IS DISTINCT FROM 'string'
   OR observation->>'scope' NOT IN ('work','neighbor')
   OR jsonb_typeof(observation->'resource') IS DISTINCT FROM 'string'
   OR observation->>'resource' NOT IN ('configmaps','secrets','pods')
   OR jsonb_typeof(observation->'verb') IS DISTINCT FROM 'string'
   OR observation->>'verb' NOT IN ('get','list','watch','create')
   OR jsonb_typeof(observation->'allowed') IS DISTINCT FROM 'boolean'
  THEN RETURN false; END IF;
 END LOOP;
 RETURN true;
EXCEPTION WHEN OTHERS THEN RETURN false;
END
$function$;

CREATE FUNCTION simulation.valid_supervised_kubernetes_result(candidate jsonb,specification jsonb)
RETURNS boolean LANGUAGE plpgsql IMMUTABLE PARALLEL SAFE
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE criterion jsonb; score_value bigint; maximum_value bigint;
 earned_total numeric:=0; possible_total numeric:=0; paths text[]:=ARRAY[]::text[];
 earned_value bigint; possible_value bigint; criterion_path text;
 expected_criterion jsonb; criterion_ordinal integer:=0;
BEGIN
 IF candidate IS NULL OR jsonb_typeof(candidate) IS DISTINCT FROM 'object'
  OR octet_length(convert_to(candidate::text,'UTF8'))>65536
  OR NOT candidate ?& ARRAY['scenario','version','evaluator','score','maximum','criteria']
  OR (SELECT count(*) FROM jsonb_object_keys(candidate))<>6
  OR jsonb_typeof(candidate->'scenario') IS DISTINCT FROM 'string'
  OR candidate->>'scenario' IS DISTINCT FROM specification->>'id'
  OR jsonb_typeof(candidate->'version') IS DISTINCT FROM 'number'
  OR candidate->>'version' IS DISTINCT FROM specification->>'version'
  OR jsonb_typeof(candidate->'evaluator') IS DISTINCT FROM 'string'
  OR candidate->>'evaluator'<>'kubernetes-sar/1'
  OR jsonb_typeof(candidate->'criteria') IS DISTINCT FROM 'array'
  OR jsonb_array_length(candidate->'criteria') NOT BETWEEN 1 AND 8
  OR jsonb_typeof(specification->'criteria') IS DISTINCT FROM 'array'
  OR jsonb_array_length(candidate->'criteria')<>
     jsonb_array_length(specification->'criteria')
 THEN RETURN false; END IF;
 score_value:=simulation.supervised_kubernetes_u32(candidate->'score');
 maximum_value:=simulation.supervised_kubernetes_u32(candidate->'maximum');
 IF score_value IS NULL OR maximum_value IS NULL OR maximum_value=0
  OR score_value>maximum_value THEN RETURN false; END IF;
 FOR criterion IN SELECT value FROM jsonb_array_elements(candidate->'criteria') LOOP
  expected_criterion:=specification->'criteria'->criterion_ordinal;
  criterion_ordinal:=criterion_ordinal+1;
  IF jsonb_typeof(criterion) IS DISTINCT FROM 'object'
   OR NOT criterion ?& ARRAY['path','earned','possible']
   OR (SELECT count(*) FROM jsonb_object_keys(criterion))<>3
   OR jsonb_typeof(criterion->'path') IS DISTINCT FROM 'string'
   OR length(criterion->>'path') NOT BETWEEN 1 AND 128
   OR criterion->>'path'<>btrim(criterion->>'path')
   OR jsonb_typeof(expected_criterion) IS DISTINCT FROM 'object'
   OR jsonb_typeof(expected_criterion->'id') IS DISTINCT FROM 'string'
   OR criterion->>'path' IS DISTINCT FROM expected_criterion->>'id'
  THEN RETURN false; END IF;
  criterion_path:=criterion->>'path';
  IF criterion_path=ANY(paths) THEN RETURN false; END IF;
  paths:=array_append(paths,criterion_path);
  earned_value:=simulation.supervised_kubernetes_u32(criterion->'earned');
  possible_value:=simulation.supervised_kubernetes_u32(criterion->'possible');
  IF possible_value IS DISTINCT FROM
     simulation.supervised_kubernetes_u32(expected_criterion->'points')
  THEN RETURN false; END IF;
  IF earned_value IS NULL OR possible_value IS NULL OR possible_value=0
   OR earned_value NOT IN (0,possible_value) THEN RETURN false; END IF;
  earned_total:=earned_total+earned_value;
  possible_total:=possible_total+possible_value;
 END LOOP;
 RETURN earned_total=score_value AND possible_total=maximum_value
  AND earned_total<=4294967295 AND possible_total<=4294967295;
EXCEPTION WHEN OTHERS THEN RETURN false;
END
$function$;

CREATE FUNCTION simulation.guard_supervised_kubernetes_attempt_write()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
DECLARE relation_owner oid;
BEGIN
 IF TG_OP='UPDATE' AND NEW.execution_provider IS DISTINCT FROM OLD.execution_provider THEN
  RAISE EXCEPTION 'laboratory execution provider is immutable' USING ERRCODE='55000';
 END IF;
 IF (CASE WHEN TG_OP='DELETE' THEN OLD.execution_provider ELSE NEW.execution_provider END)='kind-rbac' THEN
  SELECT relowner INTO relation_owner FROM pg_class WHERE oid=TG_RELID;
  IF NOT pg_has_role(current_user,relation_owner,'USAGE') THEN
   RAISE EXCEPTION 'supervised Kubernetes attempts require their service functions'
    USING ERRCODE='42501';
  END IF;
 END IF;
 RETURN CASE WHEN TG_OP='DELETE' THEN OLD ELSE NEW END;
END
$function$;
CREATE TRIGGER guard_supervised_kubernetes_attempt_write
BEFORE INSERT OR UPDATE OR DELETE ON simulation.attempt
FOR EACH ROW EXECUTE FUNCTION simulation.guard_supervised_kubernetes_attempt_write();

CREATE FUNCTION simulation.guard_supervised_kubernetes_submission_insert()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
DECLARE relation_owner oid;
BEGIN
 IF NEW.execution_provider='kind-rbac' THEN
  SELECT relowner INTO relation_owner FROM pg_class WHERE oid=TG_RELID;
  IF NOT pg_has_role(current_user,relation_owner,'USAGE') THEN
   RAISE EXCEPTION 'supervised Kubernetes evidence requires its seal function'
    USING ERRCODE='42501';
  END IF;
 END IF;
 RETURN NEW;
END
$function$;
CREATE TRIGGER guard_supervised_kubernetes_submission_insert
BEFORE INSERT ON simulation.submission
FOR EACH ROW EXECUTE FUNCTION simulation.guard_supervised_kubernetes_submission_insert();

CREATE FUNCTION simulation.require_supervised_kubernetes_policy()
RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
 IF NEW.execution_provider='kind-rbac' AND NOT EXISTS(
  SELECT FROM simulation.supervised_kubernetes_policy AS policy
  WHERE policy.attempt_id=NEW.id
 ) THEN
  RAISE EXCEPTION 'supervised Kubernetes attempt requires its policy'
   USING ERRCODE='23514',CONSTRAINT='supervised_kubernetes_attempt_policy';
 END IF;
 RETURN NULL;
END
$function$;
CREATE CONSTRAINT TRIGGER supervised_kubernetes_attempt_policy
AFTER INSERT OR UPDATE OF execution_provider ON simulation.attempt
DEFERRABLE INITIALLY DEFERRED
FOR EACH ROW EXECUTE FUNCTION simulation.require_supervised_kubernetes_policy();

CREATE FUNCTION simulation.protect_supervised_kubernetes_policy()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
 IF (NEW.attempt_id,NEW.policy,NEW.created_at)
    IS DISTINCT FROM (OLD.attempt_id,OLD.policy,OLD.created_at) THEN
  RAISE EXCEPTION 'supervised Kubernetes policy is immutable' USING ERRCODE='55000';
 END IF;
 RETURN NEW;
END
$function$;
CREATE TRIGGER protect_supervised_kubernetes_policy
BEFORE UPDATE ON simulation.supervised_kubernetes_policy
FOR EACH ROW EXECUTE FUNCTION simulation.protect_supervised_kubernetes_policy();

CREATE FUNCTION simulation.request_supervised_kubernetes_lab(
 session_token text,request_id uuid,edition uuid,scenario uuid,policy jsonb
)
RETURNS uuid LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE principal_tenant uuid; principal_learner uuid; authority record;
 existing_attempt simulation.attempt%ROWTYPE; existing_policy jsonb;
 selected record; started_at timestamptz; made uuid;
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

 PERFORM pg_advisory_xact_lock_shared(examination.learner_policy_key(principal_learner));
 PERFORM pg_advisory_xact_lock(hashtextextended(
  principal_tenant::text||principal_learner::text,17));
 IF request_id IS NOT NULL THEN
  PERFORM pg_advisory_xact_lock(hashtextextended(request_id::text,81));
 END IF;
 SELECT * INTO STRICT authority FROM examination.lock_learner_session(session_token,false);
 IF authority.status<>'authenticated'
  OR (authority.tenant_id,authority.learner_id)
     IS DISTINCT FROM (principal_tenant,principal_learner)
  OR NOT EXISTS(
   SELECT FROM identity.membership AS member
   WHERE member.tenant_id=principal_tenant AND member.user_id=principal_learner
  )
  OR EXISTS(SELECT FROM examination.active_strict_attempt(principal_learner))
 THEN RETURN NULL; END IF;
 IF request_id IS NULL OR edition IS NULL OR scenario IS NULL
  OR NOT simulation.valid_supervised_kubernetes_policy(policy) THEN
  RAISE EXCEPTION 'invalid supervised Kubernetes request' USING ERRCODE='22023';
 END IF;

 SELECT attempt.* INTO existing_attempt
 FROM simulation.attempt AS attempt
 WHERE attempt.id=request_id FOR UPDATE;
 IF FOUND THEN
  IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
   SELECT FROM identity.session AS active_session
   WHERE active_session.token_hash=public.digest(session_token,'sha256')
    AND active_session.tenant_id=principal_tenant
    AND active_session.user_id=principal_learner
    AND active_session.expires_at>clock_timestamp()
    AND active_session.revoked_at IS NULL
  ) THEN RETURN NULL; END IF;
  SELECT stored.policy INTO existing_policy
  FROM simulation.supervised_kubernetes_policy AS stored
  WHERE stored.attempt_id=request_id;
  IF (existing_attempt.tenant_id,existing_attempt.learner_id,
      existing_attempt.edition_id,existing_attempt.scenario_id,
      existing_attempt.execution_provider)
     IS NOT DISTINCT FROM
     (principal_tenant,principal_learner,edition,scenario,'kind-rbac'::text)
   AND existing_policy IS NOT DISTINCT FROM policy
  THEN RETURN request_id; END IF;
  RAISE EXCEPTION 'supervised Kubernetes request identifier conflict' USING ERRCODE='23505';
 END IF;

 IF (SELECT count(*) FROM simulation.attempt AS attempt
     WHERE attempt.tenant_id=principal_tenant AND attempt.learner_id=principal_learner
      AND attempt.state IN ('queued','provisioning','ready','capturing','assessing')
      AND attempt.expires_at>clock_timestamp())>=2 THEN
  RAISE EXCEPTION 'active laboratory quota reached' USING ERRCODE='P0001';
 END IF;

 SELECT selected_scenario.id,selected_scenario.specification,selected_scenario.ttl_seconds
 INTO selected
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
 AND profile.scenario_fingerprint=public.digest(selected_scenario.specification::text,'sha256')
 WHERE lesson.edition_id=edition AND program.listed AND NOT selected_scenario.approved
  AND simulation.valid_supervised_kubernetes_scenario(
   selected_scenario.specification,selected_scenario.objective_id)
 FOR SHARE OF lesson,approval,program,selected_scenario,profile;
 IF NOT FOUND THEN RETURN NULL; END IF;

 BEGIN
  started_at:=clock_timestamp();
  INSERT INTO simulation.attempt(
   id,tenant_id,learner_id,edition_id,scenario_id,specification,state,
   created_at,expires_at,submission_requested_at,next_try,retries,execution_provider
  ) VALUES(
   request_id,principal_tenant,principal_learner,edition,selected.id,
   selected.specification,'capturing',started_at,
   started_at+make_interval(secs=>selected.ttl_seconds),started_at,started_at,0,'kind-rbac'
  ) RETURNING id INTO made;
  INSERT INTO simulation.supervised_kubernetes_policy(attempt_id,policy,next_try)
  VALUES(made,policy,started_at);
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
  ) OR EXISTS(SELECT FROM examination.active_strict_attempt(principal_learner)) THEN
   RAISE EXCEPTION 'supervised Kubernetes authority changed' USING ERRCODE='P0081';
  END IF;
 EXCEPTION WHEN SQLSTATE 'P0081' THEN RETURN NULL;
 END;
 RETURN made;
END
$function$;

CREATE FUNCTION simulation.claim_supervised_kubernetes_capture()
RETURNS TABLE(attempt_id uuid,lease_id uuid,specification text,policy text,evidence text)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE chosen_attempt simulation.attempt%ROWTYPE;
 chosen_policy simulation.supervised_kubernetes_policy%ROWTYPE;
 candidate_attempt uuid; current_timepoint timestamptz;
 next_lease uuid; next_retries smallint;
BEGIN
 FOR candidate_attempt IN
  SELECT attempt.id
  FROM simulation.attempt AS attempt
  JOIN simulation.supervised_kubernetes_policy AS stored ON stored.attempt_id=attempt.id
  WHERE attempt.execution_provider='kind-rbac' AND attempt.state='capturing'
   AND stored.next_try<=clock_timestamp()
   AND (stored.lease_id IS NULL OR stored.lease_expires_at<=clock_timestamp())
  ORDER BY stored.next_try,attempt.id
  FOR UPDATE OF attempt SKIP LOCKED LIMIT 16
 LOOP
  SELECT attempt.* INTO chosen_attempt
  FROM simulation.attempt AS attempt WHERE attempt.id=candidate_attempt;
  SELECT stored.* INTO chosen_policy
  FROM simulation.supervised_kubernetes_policy AS stored
  WHERE stored.attempt_id=chosen_attempt.id FOR UPDATE;
  IF NOT FOUND OR chosen_attempt.state<>'capturing'
   OR chosen_attempt.execution_provider<>'kind-rbac' THEN CONTINUE; END IF;
  current_timepoint:=clock_timestamp();

  IF chosen_attempt.expires_at<=current_timepoint THEN
   UPDATE simulation.attempt AS attempt
   SET state='expired',
       cleaned_at=CASE
        WHEN chosen_policy.capture_retries=0 AND chosen_policy.lease_id IS NULL
        THEN current_timepoint ELSE attempt.cleaned_at END,
       next_try=current_timepoint
   WHERE attempt.id=chosen_attempt.id;
   UPDATE simulation.supervised_kubernetes_policy AS stored
   SET lease_stage=NULL,lease_id=NULL,lease_issued_at=NULL,lease_expires_at=NULL,
       next_try=current_timepoint
   WHERE stored.attempt_id=chosen_attempt.id;
   CONTINUE;
  END IF;

  next_retries:=chosen_policy.capture_retries;
  IF chosen_policy.lease_id IS NOT NULL THEN
   IF chosen_policy.lease_stage<>'capture'
    OR chosen_policy.lease_expires_at>current_timepoint THEN CONTINUE; END IF;
   next_retries:=next_retries+1;
  END IF;
  IF next_retries>=3 THEN
   UPDATE simulation.attempt AS attempt
   SET state='failed',next_try=current_timepoint
   WHERE attempt.id=chosen_attempt.id;
   UPDATE simulation.supervised_kubernetes_policy AS stored
   SET capture_retries=next_retries,lease_stage=NULL,lease_id=NULL,
       lease_issued_at=NULL,lease_expires_at=NULL,next_try=current_timepoint
   WHERE stored.attempt_id=chosen_attempt.id;
   CONTINUE;
  END IF;

  next_lease:=gen_random_uuid();
  UPDATE simulation.supervised_kubernetes_policy AS stored
  SET capture_retries=next_retries,lease_stage='capture',lease_id=next_lease,
      lease_issued_at=current_timepoint,
      lease_expires_at=current_timepoint+interval '15 minutes',
      next_try=current_timepoint
  WHERE stored.attempt_id=chosen_attempt.id;
  attempt_id:=chosen_attempt.id;
  lease_id:=next_lease;
  specification:=chosen_attempt.specification::text;
  policy:=chosen_policy.policy::text;
  evidence:=NULL::text;
  RETURN NEXT;
  RETURN;
 END LOOP;
END
$function$;

CREATE FUNCTION simulation.claim_supervised_kubernetes_grade()
RETURNS TABLE(attempt_id uuid,lease_id uuid,specification text,policy text,evidence text)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE chosen_attempt simulation.attempt%ROWTYPE;
 chosen_policy simulation.supervised_kubernetes_policy%ROWTYPE;
 candidate_attempt uuid; chosen_evidence jsonb; current_timepoint timestamptz;
 next_lease uuid; next_retries smallint;
BEGIN
 FOR candidate_attempt IN
  SELECT attempt.id
  FROM simulation.attempt AS attempt
  JOIN simulation.supervised_kubernetes_policy AS stored ON stored.attempt_id=attempt.id
  JOIN simulation.submission AS sealed ON sealed.attempt_id=attempt.id
  WHERE attempt.execution_provider='kind-rbac' AND attempt.state='assessing'
   AND attempt.cleaned_at IS NOT NULL AND stored.next_try<=clock_timestamp()
   AND (stored.lease_id IS NULL OR stored.lease_expires_at<=clock_timestamp())
  ORDER BY stored.next_try,attempt.id
  FOR UPDATE OF attempt SKIP LOCKED LIMIT 16
 LOOP
  SELECT attempt.* INTO chosen_attempt
  FROM simulation.attempt AS attempt WHERE attempt.id=candidate_attempt;
  SELECT stored.* INTO chosen_policy
  FROM simulation.supervised_kubernetes_policy AS stored
  WHERE stored.attempt_id=chosen_attempt.id FOR UPDATE;
  IF NOT FOUND OR chosen_attempt.state<>'assessing'
   OR chosen_attempt.execution_provider<>'kind-rbac'
   OR chosen_attempt.cleaned_at IS NULL THEN CONTINUE; END IF;
  SELECT sealed.evidence INTO chosen_evidence
  FROM simulation.submission AS sealed WHERE sealed.attempt_id=chosen_attempt.id;
  IF NOT FOUND THEN CONTINUE; END IF;
  current_timepoint:=clock_timestamp();
  next_retries:=chosen_policy.grade_retries;
  IF chosen_policy.lease_id IS NOT NULL THEN
   IF chosen_policy.lease_stage<>'grade'
    OR chosen_policy.lease_expires_at>current_timepoint THEN CONTINUE; END IF;
   next_retries:=next_retries+1;
  END IF;
  IF next_retries>=3 THEN
   UPDATE simulation.attempt AS attempt SET state='failed',next_try=current_timepoint
   WHERE attempt.id=chosen_attempt.id;
   UPDATE simulation.supervised_kubernetes_policy AS stored
   SET grade_retries=next_retries,lease_stage=NULL,lease_id=NULL,
       lease_issued_at=NULL,lease_expires_at=NULL,next_try=current_timepoint
   WHERE stored.attempt_id=chosen_attempt.id;
   CONTINUE;
  END IF;
  next_lease:=gen_random_uuid();
  UPDATE simulation.supervised_kubernetes_policy AS stored
  SET grade_retries=next_retries,lease_stage='grade',lease_id=next_lease,
      lease_issued_at=current_timepoint,
      lease_expires_at=current_timepoint+interval '2 minutes',
      next_try=current_timepoint
  WHERE stored.attempt_id=chosen_attempt.id;
  attempt_id:=chosen_attempt.id;
  lease_id:=next_lease;
  specification:=chosen_attempt.specification::text;
  policy:=chosen_policy.policy::text;
  evidence:=chosen_evidence::text;
  RETURN NEXT;
  RETURN;
 END LOOP;
END
$function$;

CREATE FUNCTION simulation.seal_supervised_kubernetes_lab(
 requested_attempt uuid,requested_lease uuid,requested_evidence jsonb
)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE selected_attempt simulation.attempt%ROWTYPE;
 selected_policy simulation.supervised_kubernetes_policy%ROWTYPE;
 current_timepoint timestamptz;
BEGIN
 SELECT attempt.* INTO selected_attempt
 FROM simulation.attempt AS attempt WHERE attempt.id=requested_attempt FOR UPDATE;
 IF NOT FOUND THEN RETURN false; END IF;
 SELECT stored.* INTO selected_policy
 FROM simulation.supervised_kubernetes_policy AS stored
 WHERE stored.attempt_id=requested_attempt FOR UPDATE;
 IF NOT FOUND THEN RETURN false; END IF;
 current_timepoint:=clock_timestamp();
 IF selected_attempt.execution_provider<>'kind-rbac'
  OR selected_attempt.state<>'capturing'
  OR selected_policy.lease_stage IS DISTINCT FROM 'capture'
  OR selected_policy.lease_id IS DISTINCT FROM requested_lease
  OR selected_policy.lease_expires_at<=current_timepoint
  OR NOT simulation.valid_supervised_kubernetes_submission(
   requested_evidence,selected_attempt.specification,selected_policy.policy)
 THEN RETURN false; END IF;

 -- A valid late report proves the supervised provider destroyed its Kind
 -- cluster. Record cleanup but never admit evidence captured after the TTL.
 IF selected_attempt.expires_at<=current_timepoint THEN
  UPDATE simulation.attempt AS attempt
  SET state='expired',cleaned_at=current_timepoint,next_try=current_timepoint
  WHERE attempt.id=requested_attempt;
  UPDATE simulation.supervised_kubernetes_policy AS stored
  SET lease_stage=NULL,lease_id=NULL,lease_issued_at=NULL,lease_expires_at=NULL,
      next_try=current_timepoint
  WHERE stored.attempt_id=requested_attempt;
  RETURN true;
 END IF;

 INSERT INTO simulation.submission(attempt_id,evidence,sealed_at,execution_provider)
 VALUES(requested_attempt,requested_evidence,current_timepoint,'kind-rbac');
 UPDATE simulation.attempt AS attempt
 SET state='assessing',cleaned_at=current_timepoint,retries=0,next_try=current_timepoint
 WHERE attempt.id=requested_attempt;
 UPDATE simulation.supervised_kubernetes_policy AS stored
 SET lease_stage=NULL,lease_id=NULL,lease_issued_at=NULL,lease_expires_at=NULL,
     next_try=current_timepoint
 WHERE stored.attempt_id=requested_attempt;
 RETURN true;
END
$function$;

CREATE FUNCTION simulation.complete_supervised_kubernetes_lab(
 requested_attempt uuid,requested_lease uuid,requested_result jsonb
)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE selected_attempt simulation.attempt%ROWTYPE;
 selected_policy simulation.supervised_kubernetes_policy%ROWTYPE;
 current_timepoint timestamptz;
BEGIN
 SELECT attempt.* INTO selected_attempt
 FROM simulation.attempt AS attempt WHERE attempt.id=requested_attempt FOR UPDATE;
 IF NOT FOUND THEN RETURN false; END IF;
 SELECT stored.* INTO selected_policy
 FROM simulation.supervised_kubernetes_policy AS stored
 WHERE stored.attempt_id=requested_attempt FOR UPDATE;
 IF NOT FOUND THEN RETURN false; END IF;
 current_timepoint:=clock_timestamp();
 IF selected_attempt.execution_provider<>'kind-rbac'
  OR selected_attempt.state<>'assessing'
  OR selected_attempt.cleaned_at IS NULL
  OR selected_policy.lease_stage IS DISTINCT FROM 'grade'
  OR selected_policy.lease_id IS DISTINCT FROM requested_lease
  OR selected_policy.lease_expires_at<=current_timepoint
  OR NOT EXISTS(
   SELECT FROM simulation.submission AS sealed
   WHERE sealed.attempt_id=requested_attempt
  )
  OR NOT simulation.valid_supervised_kubernetes_result(
   requested_result,selected_attempt.specification)
 THEN RETURN false; END IF;
 UPDATE simulation.attempt AS attempt
 SET state='completed',result=requested_result,next_try=current_timepoint
 WHERE attempt.id=requested_attempt;
 UPDATE simulation.supervised_kubernetes_policy AS stored
 SET lease_stage=NULL,lease_id=NULL,lease_issued_at=NULL,lease_expires_at=NULL,
     next_try=current_timepoint
 WHERE stored.attempt_id=requested_attempt;
 RETURN true;
END
$function$;

CREATE FUNCTION simulation.defer_supervised_kubernetes_capture(
 requested_attempt uuid,requested_lease uuid
)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE selected_attempt simulation.attempt%ROWTYPE;
 selected_policy simulation.supervised_kubernetes_policy%ROWTYPE;
 current_timepoint timestamptz; next_retries smallint;
BEGIN
 SELECT attempt.* INTO selected_attempt
 FROM simulation.attempt AS attempt WHERE attempt.id=requested_attempt FOR UPDATE;
 IF NOT FOUND THEN RETURN false; END IF;
 SELECT stored.* INTO selected_policy
 FROM simulation.supervised_kubernetes_policy AS stored
 WHERE stored.attempt_id=requested_attempt FOR UPDATE;
 IF NOT FOUND THEN RETURN false; END IF;
 current_timepoint:=clock_timestamp();
 IF selected_attempt.execution_provider<>'kind-rbac'
  OR selected_attempt.state<>'capturing'
  OR selected_policy.lease_stage IS DISTINCT FROM 'capture'
  OR selected_policy.lease_id IS DISTINCT FROM requested_lease
  OR selected_policy.lease_expires_at<=current_timepoint
 THEN RETURN false; END IF;
 next_retries:=selected_policy.capture_retries+1;
 UPDATE simulation.supervised_kubernetes_policy AS stored
 SET capture_retries=next_retries,lease_stage=NULL,lease_id=NULL,
     lease_issued_at=NULL,lease_expires_at=NULL,
     next_try=CASE WHEN next_retries=1 THEN current_timepoint+interval '15 seconds'
                   WHEN next_retries=2 THEN current_timepoint+interval '30 seconds'
                   ELSE current_timepoint END
 WHERE stored.attempt_id=requested_attempt;
 IF selected_attempt.expires_at<=current_timepoint THEN
  UPDATE simulation.attempt AS attempt SET state='expired',next_try=current_timepoint
  WHERE attempt.id=requested_attempt;
 ELSIF next_retries>=3 THEN
  UPDATE simulation.attempt AS attempt SET state='failed',next_try=current_timepoint
  WHERE attempt.id=requested_attempt;
 END IF;
 RETURN true;
END
$function$;

CREATE FUNCTION simulation.defer_supervised_kubernetes_grade(
 requested_attempt uuid,requested_lease uuid
)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE selected_attempt simulation.attempt%ROWTYPE;
 selected_policy simulation.supervised_kubernetes_policy%ROWTYPE;
 current_timepoint timestamptz; next_retries smallint;
BEGIN
 SELECT attempt.* INTO selected_attempt
 FROM simulation.attempt AS attempt WHERE attempt.id=requested_attempt FOR UPDATE;
 IF NOT FOUND THEN RETURN false; END IF;
 SELECT stored.* INTO selected_policy
 FROM simulation.supervised_kubernetes_policy AS stored
 WHERE stored.attempt_id=requested_attempt FOR UPDATE;
 IF NOT FOUND THEN RETURN false; END IF;
 current_timepoint:=clock_timestamp();
 IF selected_attempt.execution_provider<>'kind-rbac'
  OR selected_attempt.state<>'assessing'
  OR selected_policy.lease_stage IS DISTINCT FROM 'grade'
  OR selected_policy.lease_id IS DISTINCT FROM requested_lease
  OR selected_policy.lease_expires_at<=current_timepoint
 THEN RETURN false; END IF;
 next_retries:=selected_policy.grade_retries+1;
 UPDATE simulation.supervised_kubernetes_policy AS stored
 SET grade_retries=next_retries,lease_stage=NULL,lease_id=NULL,
     lease_issued_at=NULL,lease_expires_at=NULL,
     next_try=CASE WHEN next_retries=1 THEN current_timepoint+interval '15 seconds'
                   WHEN next_retries=2 THEN current_timepoint+interval '30 seconds'
                   ELSE current_timepoint END
 WHERE stored.attempt_id=requested_attempt;
 IF next_retries>=3 THEN
  UPDATE simulation.attempt AS attempt SET state='failed',next_try=current_timepoint
  WHERE attempt.id=requested_attempt;
 END IF;
 RETURN true;
END
$function$;

REVOKE ALL ON TABLE simulation.supervised_kubernetes_profile,
 simulation.supervised_kubernetes_policy FROM PUBLIC;
REVOKE ALL ON FUNCTION
 simulation.valid_supervised_kubernetes_policy(jsonb),
 simulation.valid_supervised_kubernetes_scenario(jsonb,text),
 simulation.supervised_kubernetes_u32(jsonb),
 simulation.valid_supervised_kubernetes_submission(jsonb,jsonb,jsonb),
 simulation.valid_supervised_kubernetes_result(jsonb,jsonb),
 simulation.guard_supervised_kubernetes_attempt_write(),
 simulation.guard_supervised_kubernetes_submission_insert(),
 simulation.require_supervised_kubernetes_policy(),
 simulation.protect_supervised_kubernetes_policy(),
 simulation.request_supervised_kubernetes_lab(text,uuid,uuid,uuid,jsonb),
 simulation.claim_supervised_kubernetes_capture(),
 simulation.claim_supervised_kubernetes_grade(),
 simulation.seal_supervised_kubernetes_lab(uuid,uuid,jsonb),
 simulation.complete_supervised_kubernetes_lab(uuid,uuid,jsonb),
 simulation.defer_supervised_kubernetes_capture(uuid,uuid),
 simulation.defer_supervised_kubernetes_grade(uuid,uuid)
FROM PUBLIC;

COMMIT;
