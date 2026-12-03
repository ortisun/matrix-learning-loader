BEGIN;

-- ADR 0018: learners run approved kubernetes-task/v1 laboratories on a kind
-- cluster per attempt. The lab worker's --kubernetes-tasks loop provisions,
-- grades and removes them.

LOCK TABLE simulation.submission IN ACCESS EXCLUSIVE MODE;
LOCK TABLE simulation.attempt IN ACCESS EXCLUSIVE MODE;

-- Tasks are graded only from their own cluster; practical blueprints do not
-- use them.
ALTER TABLE simulation.attempt ADD CONSTRAINT kubernetes_task_attempt_shape CHECK(
 execution_provider<>'kubernetes-task' OR practical_blueprint_id IS NULL
);
ALTER TABLE simulation.submission
 DROP CONSTRAINT submission_execution_provider_check,
 ADD CONSTRAINT submission_execution_provider_check
  CHECK(execution_provider IN ('container','kind-rbac','kubernetes-task'));

-- Starting a laboratory chooses the provider that runs its format.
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
  id,tenant_id,learner_id,edition_id,scenario_id,specification,expires_at,
  execution_provider
 )
 SELECT request_id,tenant,learner,edition,selected.id,
        selected.specification,now()+make_interval(secs=>selected.ttl_seconds),
        CASE WHEN selected.specification->>'format'='kubernetes-task/v1'
         THEN 'kubernetes-task' ELSE 'container' END
 FROM simulation.scenario AS selected
 JOIN simulation.lesson_lab AS lab ON lab.id=selected.id
 WHERE selected.id=scenario AND lab.edition_id=edition AND selected.approved
 FOR SHARE OF selected
 RETURNING id INTO inserted;
 RETURN inserted;
END
$function$;

CREATE OR REPLACE VIEW simulation.lesson_lab AS
SELECT e.edition_id,s.id,s.specification->>'title' AS title,
       s.specification->>'instructions' AS instructions,
       encode(public.digest(s.specification::text,'sha256'),'hex') AS scenario_fingerprint
FROM content.approved_edition e
JOIN simulation.scenario s USING(program_id,curriculum_version,objective_id)
WHERE s.approved
 AND coalesce(s.specification->>'format','')<>'kubernetes-scoped-role/v1';

-- A task is only usable through its terminal, so approving a revision also
-- allows terminals for its exact document.
CREATE FUNCTION simulation.allow_kubernetes_task_terminal()
RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
 INSERT INTO simulation.terminal_profile(scenario_fingerprint)
 VALUES (public.digest(convert_to(NEW.specification::text,'UTF8'),'sha256'))
 ON CONFLICT DO NOTHING;
 RETURN NULL;
END
$function$;
REVOKE ALL ON FUNCTION simulation.allow_kubernetes_task_terminal() FROM PUBLIC;

CREATE TRIGGER allow_kubernetes_task_terminal
AFTER INSERT OR UPDATE OF approved ON simulation.scenario
FOR EACH ROW WHEN (NEW.approved AND NEW.specification->>'format'='kubernetes-task/v1')
EXECUTE FUNCTION simulation.allow_kubernetes_task_terminal();

INSERT INTO simulation.terminal_profile(scenario_fingerprint)
SELECT public.digest(convert_to(specification::text,'UTF8'),'sha256')
FROM simulation.scenario
WHERE approved AND specification->>'format'='kubernetes-task/v1'
ON CONFLICT DO NOTHING;

COMMIT;
