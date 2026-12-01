BEGIN;

-- Take the scenario authority before installing author/hold/event triggers.
-- Live authoring, retirement and qualification all lock the scenario first,
-- so this migration cannot invert their lock order during the queue cutover.
LOCK TABLE simulation.scenario IN ACCESS EXCLUSIVE MODE;

-- Remove every explicit service grant on the pre-queue escape hatches. The
-- deployment must grant claim/finish/fail to the worker role before restarting
-- it. Owners retain an isolated administrative recovery path.
REVOKE EXECUTE ON FUNCTION
 simulation.scenario_qualification_input(uuid),
 simulation.record_scenario_qualification(uuid,text,jsonb)
FROM PUBLIC CASCADE;

DO $revoke_old_worker_api$
DECLARE old_api oid; granted_role name;
BEGIN
 FOREACH old_api IN ARRAY ARRAY[
  'simulation.scenario_qualification_input(uuid)'::regprocedure::oid,
  'simulation.record_scenario_qualification(uuid,text,jsonb)'::regprocedure::oid
 ] LOOP
  FOR granted_role IN
   SELECT role.rolname
   FROM pg_proc AS procedure
   CROSS JOIN LATERAL aclexplode(
    coalesce(procedure.proacl,acldefault('f',procedure.proowner))
   ) AS privilege
   JOIN pg_roles AS role ON role.oid=privilege.grantee
   WHERE procedure.oid=old_api AND privilege.privilege_type='EXECUTE'
    AND privilege.grantee<>procedure.proowner
  LOOP
   EXECUTE format('REVOKE EXECUTE ON FUNCTION %s FROM %I CASCADE',
                  old_api::regprocedure,granted_role);
  END LOOP;
 END LOOP;
END
$revoke_old_worker_api$;

-- Keep the material-digest rule authoritative while allowing the author-event
-- trigger to calculate it from NEW. A STABLE lookup cannot reliably observe a
-- row inserted by its calling command, so both paths share this pure helper.
CREATE FUNCTION simulation.browser_scenario_material_digest_value(
 requested_scenario uuid,requested_program text,requested_curriculum text,
 requested_objective text,requested_code text,requested_revision bigint,
 requested_ttl integer,requested_document jsonb
)
RETURNS text LANGUAGE sql IMMUTABLE STRICT
SET search_path=pg_catalog,pg_temp AS $function$
 SELECT encode(public.digest(convert_to(jsonb_build_object(
  'scenario_id',requested_scenario,'program',requested_program,
  'curriculum',requested_curriculum,'objective',requested_objective,
  'scenario_code',requested_code,'revision',requested_revision,
  'ttl_seconds',requested_ttl,'document',requested_document
 )::text,'UTF8'),'sha256'),'hex')
$function$;

CREATE OR REPLACE FUNCTION simulation.scenario_material_digest(
 requested_scenario uuid
)
RETURNS text LANGUAGE sql STABLE STRICT SECURITY INVOKER
SET search_path=pg_catalog,pg_temp AS $function$
 SELECT simulation.browser_scenario_material_digest_value(
  scenario.id,scenario.program_id,scenario.curriculum_version,
  scenario.objective_id,authored.scenario_code,authored.revision,
  scenario.ttl_seconds,scenario.specification
 )
 FROM simulation.scenario AS scenario
 JOIN simulation.browser_scenario_author_event AS authored
  ON authored.scenario_id=scenario.id
 WHERE scenario.id=requested_scenario
$function$;

CREATE TABLE simulation.browser_scenario_qualification_job (
 scenario_id uuid PRIMARY KEY
  REFERENCES simulation.browser_scenario_author_event(scenario_id),
 material_digest text NOT NULL CHECK(material_digest~'^[0-9a-f]{64}$'),
 state text NOT NULL CHECK(
  state IN ('queued','running','retry','completed','failed','cancelled')
 ),
 attempts smallint NOT NULL DEFAULT 0 CHECK(attempts BETWEEN 0 AND 3),
 next_try_at timestamptz,
 lease_token uuid,
 lease_expires_at timestamptz,
 acknowledged_lease_token uuid,
 finishing_xid xid8,
 error_code text CHECK(
  error_code IS NULL OR error_code IN (
   'provider_failed','provider_timeout','invalid_report'
  )
 ),
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 finished_at timestamptz,
 CHECK(updated_at>=created_at),
 CHECK(finished_at IS NULL OR finished_at>=created_at),
 CHECK(finishing_xid IS NULL OR state='running'),
 CHECK(
  (state='queued' AND attempts=0 AND next_try_at IS NOT NULL
   AND lease_token IS NULL AND lease_expires_at IS NULL
   AND acknowledged_lease_token IS NULL AND finishing_xid IS NULL
   AND error_code IS NULL
   AND finished_at IS NULL)
  OR
  (state='running' AND attempts BETWEEN 1 AND 3 AND next_try_at IS NULL
   AND lease_token IS NOT NULL AND lease_expires_at IS NOT NULL
   AND acknowledged_lease_token IS NULL AND error_code IS NULL
   AND finished_at IS NULL)
  OR
  (state='retry' AND attempts BETWEEN 1 AND 2 AND next_try_at IS NOT NULL
   AND lease_token IS NULL AND lease_expires_at IS NULL
   AND acknowledged_lease_token IS NULL AND finishing_xid IS NULL
   AND error_code IS NOT NULL
   AND finished_at IS NULL)
  OR
  (state='completed' AND next_try_at IS NULL
   AND lease_token IS NULL AND lease_expires_at IS NULL
   AND finishing_xid IS NULL AND error_code IS NULL
   AND finished_at IS NOT NULL)
  OR
  (state='failed' AND attempts=3 AND next_try_at IS NULL
   AND lease_token IS NULL AND lease_expires_at IS NULL
   AND acknowledged_lease_token IS NULL AND finishing_xid IS NULL
   AND error_code IS NOT NULL
   AND finished_at IS NOT NULL)
  OR
  (state='cancelled' AND next_try_at IS NULL
   AND lease_token IS NULL AND lease_expires_at IS NULL
   AND acknowledged_lease_token IS NULL AND finishing_xid IS NULL
   AND error_code IS NULL
   AND finished_at IS NOT NULL)
 )
);

CREATE INDEX browser_scenario_qualification_job_ready
ON simulation.browser_scenario_qualification_job(next_try_at,created_at,scenario_id)
WHERE state IN ('queued','retry');

CREATE INDEX browser_scenario_qualification_job_expired
ON simulation.browser_scenario_qualification_job(lease_expires_at,scenario_id)
WHERE state='running';

CREATE FUNCTION simulation.enqueue_browser_scenario_qualification()
RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE selected simulation.scenario%ROWTYPE; digest text;
BEGIN
 SELECT scenario.* INTO STRICT selected
 FROM simulation.scenario AS scenario WHERE scenario.id=NEW.scenario_id;
 digest:=simulation.browser_scenario_material_digest_value(
  selected.id,selected.program_id,selected.curriculum_version,
  selected.objective_id,NEW.scenario_code,NEW.revision,
  selected.ttl_seconds,selected.specification
 );
 INSERT INTO simulation.browser_scenario_qualification_job(
  scenario_id,material_digest,state,next_try_at
 ) VALUES (NEW.scenario_id,digest,'queued',clock_timestamp())
 ON CONFLICT(scenario_id) DO NOTHING;
 RETURN NULL;
END
$function$;

CREATE TRIGGER enqueue_browser_scenario_qualification
AFTER INSERT ON simulation.browser_scenario_author_event
FOR EACH ROW EXECUTE FUNCTION simulation.enqueue_browser_scenario_qualification();

-- Backfill only the same private inputs which 0078 considers eligible: a new
-- unreviewed draft or an active legacy hold. Qualified and withdrawn rows do
-- not acquire work merely because the queue was introduced.
INSERT INTO simulation.browser_scenario_qualification_job(
 scenario_id,material_digest,state,next_try_at
)
SELECT authored.scenario_id,input.material_digest,'queued',clock_timestamp()
FROM simulation.browser_scenario_author_event AS authored
CROSS JOIN LATERAL simulation.scenario_qualification_input(
 authored.scenario_id
) AS input
ON CONFLICT(scenario_id) DO NOTHING;

-- All provider failures, including lease timeout and rejected output, use one
-- bounded transition. The caller holds the job row before invoking it.
CREATE FUNCTION simulation.transition_scenario_qualification_failure(
 requested_scenario uuid,requested_error text,failed_at timestamptz
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE outcome text;
BEGIN
 IF requested_error NOT IN (
  'provider_failed','provider_timeout','invalid_report'
 ) OR failed_at IS NULL THEN RETURN NULL; END IF;
 UPDATE simulation.browser_scenario_qualification_job AS job SET
  state=CASE WHEN job.attempts>=3 THEN 'failed' ELSE 'retry' END,
  next_try_at=CASE job.attempts
   WHEN 1 THEN failed_at+interval '15 seconds'
   WHEN 2 THEN failed_at+interval '30 seconds'
   ELSE NULL
  END,
  lease_token=NULL,lease_expires_at=NULL,finishing_xid=NULL,
  acknowledged_lease_token=NULL,error_code=requested_error,
  updated_at=failed_at,
  finished_at=CASE WHEN job.attempts>=3 THEN failed_at ELSE NULL END
 WHERE job.scenario_id=requested_scenario AND job.state='running'
 RETURNING job.state INTO outcome;
 RETURN outcome;
END
$function$;

-- The author trigger inserts scenario then audit then job. Qualification and
-- retirement likewise hold scenario before touching the job, preserving one
-- lock order across every mutating path.
CREATE FUNCTION simulation.complete_scenario_qualification_job()
RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
 completed_at timestamptz:=clock_timestamp();
 queue_owner oid;
 owner_session boolean;
BEGIN
 SELECT relation.relowner,
        pg_has_role(session_user,relation.relowner,'USAGE')
 INTO STRICT queue_owner,owner_session
 FROM pg_class AS relation
 WHERE relation.oid='simulation.browser_scenario_qualification_job'::regclass;
 IF NOT owner_session AND NOT EXISTS(
  SELECT FROM simulation.browser_scenario_qualification_job AS job
  WHERE job.scenario_id=NEW.scenario_id AND job.state='running'
   AND job.material_digest=NEW.scenario_material_digest
   AND job.finishing_xid=pg_current_xact_id_if_assigned()
 ) THEN
  RAISE EXCEPTION 'scenario qualification requires its queue lease'
   USING ERRCODE='23514',CONSTRAINT='scenario_qualification_queue_lease';
 END IF;
 IF EXISTS(
  SELECT FROM simulation.browser_scenario_qualification_job AS job
  WHERE job.scenario_id=NEW.scenario_id AND job.state='cancelled'
   AND job.material_digest=NEW.scenario_material_digest
 ) THEN
  RAISE EXCEPTION 'cancelled scenario qualification cannot be completed'
   USING ERRCODE='23514',CONSTRAINT='scenario_qualification_not_cancelled';
 END IF;
 UPDATE simulation.browser_scenario_qualification_job AS job SET
  state='completed',next_try_at=NULL,
  acknowledged_lease_token=CASE
   WHEN job.state='running' THEN job.lease_token
   ELSE job.acknowledged_lease_token
  END,
  lease_token=NULL,lease_expires_at=NULL,finishing_xid=NULL,error_code=NULL,
  updated_at=completed_at,finished_at=completed_at
 WHERE job.scenario_id=NEW.scenario_id
  AND job.material_digest=NEW.scenario_material_digest
  AND job.state<>'completed';
 RETURN NULL;
END
$function$;

CREATE TRIGGER complete_scenario_qualification_job
AFTER INSERT ON simulation.browser_scenario_qualification_event
FOR EACH ROW EXECUTE FUNCTION simulation.complete_scenario_qualification_job();

CREATE FUNCTION simulation.cancel_held_scenario_qualification_job()
RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE cancelled_at timestamptz:=clock_timestamp();
BEGIN
 UPDATE simulation.browser_scenario_qualification_job AS job SET
  state='cancelled',next_try_at=NULL,lease_token=NULL,lease_expires_at=NULL,
  finishing_xid=NULL,
  acknowledged_lease_token=NULL,error_code=NULL,
  updated_at=cancelled_at,finished_at=cancelled_at
 WHERE job.scenario_id=NEW.scenario_id
  AND job.state NOT IN ('completed','cancelled');
 RETURN NULL;
END
$function$;

CREATE TRIGGER cancel_held_scenario_qualification_job
AFTER UPDATE OF cancelled_at ON simulation.browser_scenario_qualification_hold
FOR EACH ROW WHEN (OLD.cancelled_at IS NULL AND NEW.cancelled_at IS NOT NULL)
EXECUTE FUNCTION simulation.cancel_held_scenario_qualification_job();

CREATE FUNCTION simulation.cancel_draft_scenario_qualification_job()
RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE cancelled_at timestamptz:=clock_timestamp();
BEGIN
 UPDATE simulation.browser_scenario_qualification_job AS job SET
  state='cancelled',next_try_at=NULL,lease_token=NULL,lease_expires_at=NULL,
  finishing_xid=NULL,
  acknowledged_lease_token=NULL,error_code=NULL,
  updated_at=cancelled_at,finished_at=cancelled_at
 WHERE job.scenario_id=NEW.id
  AND job.state IN ('queued','running','retry','failed');
 RETURN NULL;
END
$function$;

CREATE TRIGGER cancel_draft_scenario_qualification_job
AFTER UPDATE OF approved ON simulation.scenario
FOR EACH ROW WHEN (NOT NEW.approved)
EXECUTE FUNCTION simulation.cancel_draft_scenario_qualification_job();

CREATE FUNCTION simulation.claim_scenario_qualification(requested_scenario uuid)
RETURNS TABLE(scenario_id uuid,lease_token uuid,document text)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
 expired record;
 selected simulation.browser_scenario_qualification_job%ROWTYPE;
 input record;
 scan_at timestamptz;
 claim_at timestamptz;
 token uuid;
BEGIN
 scan_at:=clock_timestamp();
 -- Reclaim a bounded batch. Each row is rechecked against a fresh clock after
 -- SKIP LOCKED has acquired it; attempt three becomes terminal failed.
 FOR expired IN
  SELECT job.scenario_id,job.lease_expires_at
  FROM simulation.browser_scenario_qualification_job AS job
  WHERE job.state='running' AND job.lease_expires_at<=scan_at
   AND (requested_scenario IS NULL OR job.scenario_id=requested_scenario)
  ORDER BY CASE WHEN requested_scenario IS NOT NULL
                 AND job.scenario_id=requested_scenario THEN 0 ELSE 1 END,
           job.lease_expires_at,job.scenario_id
  FOR UPDATE SKIP LOCKED LIMIT 64
 LOOP
  claim_at:=clock_timestamp();
  IF expired.lease_expires_at<=claim_at THEN
   PERFORM simulation.transition_scenario_qualification_failure(
    expired.scenario_id,'provider_timeout',claim_at
   );
  END IF;
 END LOOP;

 scan_at:=clock_timestamp();
 SELECT job.* INTO selected
 FROM simulation.browser_scenario_qualification_job AS job
 WHERE (requested_scenario IS NULL OR job.scenario_id=requested_scenario)
  AND job.state IN ('queued','retry')
  AND job.next_try_at<=scan_at AND job.attempts<3
 ORDER BY job.next_try_at,job.created_at,job.scenario_id
 FOR UPDATE SKIP LOCKED LIMIT 1;
 IF NOT FOUND THEN RETURN; END IF;
 claim_at:=clock_timestamp();
 IF selected.state NOT IN ('queued','retry')
  OR selected.next_try_at>claim_at OR selected.attempts>=3
 THEN RETURN; END IF;

 SELECT candidate.* INTO input
 FROM simulation.scenario_qualification_input(selected.scenario_id) AS candidate;
 IF NOT FOUND OR input.material_digest IS DISTINCT FROM selected.material_digest THEN
  UPDATE simulation.browser_scenario_qualification_job AS job SET
   state='cancelled',next_try_at=NULL,lease_token=NULL,lease_expires_at=NULL,
   finishing_xid=NULL,
   acknowledged_lease_token=NULL,error_code=NULL,
   updated_at=claim_at,finished_at=claim_at
  WHERE job.scenario_id=selected.scenario_id;
  RETURN;
 END IF;

 claim_at:=clock_timestamp();
 token:=gen_random_uuid();
 UPDATE simulation.browser_scenario_qualification_job AS job SET
  state='running',attempts=job.attempts+1,next_try_at=NULL,
  lease_token=token,lease_expires_at=claim_at+interval '6 minutes',
  acknowledged_lease_token=NULL,finishing_xid=NULL,error_code=NULL,
  updated_at=claim_at,finished_at=NULL
 WHERE job.scenario_id=selected.scenario_id;
 RETURN QUERY SELECT selected.scenario_id,token,input.document;
END
$function$;

CREATE FUNCTION simulation.finish_scenario_qualification(
 requested_scenario uuid,requested_lease uuid,requested_report jsonb
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
 selected_scenario simulation.scenario%ROWTYPE;
 selected_job simulation.browser_scenario_qualification_job%ROWTYPE;
 input record;
 now_at timestamptz;
 record_outcome text;
 timed_out boolean:=false;
BEGIN
 IF requested_scenario IS NULL OR requested_lease IS NULL
  OR requested_report IS NULL
  OR jsonb_typeof(requested_report) IS DISTINCT FROM 'object'
 THEN RETURN 'invalid'; END IF;

 -- Scenario before job is the global mutation order. Retirement and an admin
 -- qualification therefore cannot cross a worker acknowledgement.
 SELECT scenario.* INTO selected_scenario
 FROM simulation.scenario AS scenario
 JOIN simulation.browser_scenario_author_event AS authored
  ON authored.scenario_id=scenario.id
 WHERE scenario.id=requested_scenario FOR UPDATE OF scenario;
 IF NOT FOUND THEN RETURN 'lost'; END IF;
 SELECT job.* INTO selected_job
 FROM simulation.browser_scenario_qualification_job AS job
 WHERE job.scenario_id=requested_scenario FOR UPDATE;
 IF NOT FOUND THEN RETURN 'lost'; END IF;

 -- An exact acknowledgement retry is stable even after lease expiry and never
 -- mutates the already-completed evidence or job.
 IF selected_job.state='completed' THEN
  IF selected_job.acknowledged_lease_token=requested_lease AND EXISTS(
   SELECT FROM simulation.browser_scenario_qualification_event AS qualification
   WHERE qualification.scenario_id=requested_scenario
    AND qualification.contract='container-artifact-integrity/v1'
    AND qualification.scenario_material_digest=selected_job.material_digest
    AND qualification.report=requested_report
  ) THEN RETURN 'replayed';
  ELSIF selected_job.acknowledged_lease_token=requested_lease THEN RETURN 'invalid';
  ELSE RETURN 'lost';
  END IF;
 END IF;
 IF selected_job.state='cancelled' THEN RETURN 'cancelled'; END IF;
 IF selected_job.state<>'running'
  OR selected_job.lease_token IS DISTINCT FROM requested_lease
 THEN RETURN 'lost'; END IF;

 now_at:=clock_timestamp();
 IF selected_job.lease_expires_at<=now_at THEN
  PERFORM simulation.transition_scenario_qualification_failure(
   requested_scenario,'provider_timeout',now_at
  );
  RETURN 'lost';
 END IF;
 SELECT candidate.* INTO input
 FROM simulation.scenario_qualification_input(requested_scenario) AS candidate;
 IF NOT FOUND OR input.material_digest IS DISTINCT FROM selected_job.material_digest THEN
  UPDATE simulation.browser_scenario_qualification_job AS job SET
   state='cancelled',next_try_at=NULL,lease_token=NULL,lease_expires_at=NULL,
   finishing_xid=NULL,
   acknowledged_lease_token=NULL,error_code=NULL,
   updated_at=now_at,finished_at=now_at
  WHERE job.scenario_id=requested_scenario;
  RETURN 'cancelled';
 END IF;
 IF NOT simulation.valid_scenario_qualification_report(
  selected_scenario.specification,requested_report
 ) THEN
  PERFORM simulation.transition_scenario_qualification_failure(
   requested_scenario,'invalid_report',clock_timestamp()
  );
  RETURN 'invalid';
 END IF;

 -- The subtransaction makes the final lease check authoritative. If database
 -- validation or event triggers run beyond the lease, their writes roll back
 -- before this transaction records a timeout transition.
 IF selected_job.lease_expires_at<=clock_timestamp() THEN
  PERFORM simulation.transition_scenario_qualification_failure(
   requested_scenario,'provider_timeout',clock_timestamp()
  );
  RETURN 'lost';
 END IF;
 BEGIN
  UPDATE simulation.browser_scenario_qualification_job AS job
  SET finishing_xid=pg_current_xact_id()
  WHERE job.scenario_id=requested_scenario AND job.state='running'
   AND job.lease_token=requested_lease;
  record_outcome:=simulation.record_scenario_qualification(
   requested_scenario,selected_job.material_digest,requested_report
  );
  UPDATE simulation.browser_scenario_qualification_job AS job
  SET finishing_xid=NULL
  WHERE job.scenario_id=requested_scenario AND job.state='running'
   AND job.finishing_xid=pg_current_xact_id_if_assigned();
  IF selected_job.lease_expires_at<=clock_timestamp() THEN
   RAISE EXCEPTION 'scenario qualification lease expired'
    USING ERRCODE='P0079';
  END IF;
 EXCEPTION WHEN SQLSTATE 'P0079' THEN timed_out:=true;
 END;
 IF timed_out THEN
  PERFORM simulation.transition_scenario_qualification_failure(
   requested_scenario,'provider_timeout',clock_timestamp()
  );
  RETURN 'lost';
 END IF;
 IF record_outcome='created' THEN RETURN 'completed'; END IF;
 IF record_outcome='replayed' THEN
  now_at:=clock_timestamp();
  UPDATE simulation.browser_scenario_qualification_job AS job SET
   state='completed',next_try_at=NULL,lease_token=NULL,lease_expires_at=NULL,
   finishing_xid=NULL,
   acknowledged_lease_token=requested_lease,error_code=NULL,
   updated_at=now_at,finished_at=now_at
  WHERE job.scenario_id=requested_scenario;
  RETURN 'replayed';
 END IF;
 PERFORM simulation.transition_scenario_qualification_failure(
  requested_scenario,'invalid_report',clock_timestamp()
 );
 RETURN 'invalid';
END
$function$;

CREATE FUNCTION simulation.fail_scenario_qualification(
 requested_scenario uuid,requested_lease uuid,requested_error text
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
 selected_scenario uuid;
 selected_job simulation.browser_scenario_qualification_job%ROWTYPE;
 input record;
 now_at timestamptz;
 outcome text;
BEGIN
 IF requested_scenario IS NULL OR requested_lease IS NULL
  OR requested_error IS NULL OR requested_error NOT IN (
   'provider_failed','provider_timeout','invalid_report'
  ) THEN RETURN 'invalid'; END IF;

 SELECT scenario.id INTO selected_scenario
 FROM simulation.scenario AS scenario
 JOIN simulation.browser_scenario_author_event AS authored
  ON authored.scenario_id=scenario.id
 WHERE scenario.id=requested_scenario FOR UPDATE OF scenario;
 IF NOT FOUND THEN RETURN 'lost'; END IF;
 SELECT job.* INTO selected_job
 FROM simulation.browser_scenario_qualification_job AS job
 WHERE job.scenario_id=requested_scenario FOR UPDATE;
 IF NOT FOUND THEN RETURN 'lost'; END IF;
 IF selected_job.state='cancelled' THEN RETURN 'cancelled'; END IF;
 IF selected_job.state<>'running'
  OR selected_job.lease_token IS DISTINCT FROM requested_lease
 THEN RETURN 'lost'; END IF;

 now_at:=clock_timestamp();
 IF selected_job.lease_expires_at<=now_at THEN
  PERFORM simulation.transition_scenario_qualification_failure(
   requested_scenario,'provider_timeout',now_at
  );
  RETURN 'lost';
 END IF;
 SELECT candidate.* INTO input
 FROM simulation.scenario_qualification_input(requested_scenario) AS candidate;
 IF NOT FOUND OR input.material_digest IS DISTINCT FROM selected_job.material_digest THEN
  UPDATE simulation.browser_scenario_qualification_job AS job SET
   state='cancelled',next_try_at=NULL,lease_token=NULL,lease_expires_at=NULL,
   finishing_xid=NULL,
   acknowledged_lease_token=NULL,error_code=NULL,
   updated_at=now_at,finished_at=now_at
  WHERE job.scenario_id=requested_scenario;
  RETURN 'cancelled';
 END IF;
 now_at:=clock_timestamp();
 IF selected_job.lease_expires_at<=now_at THEN
  PERFORM simulation.transition_scenario_qualification_failure(
   requested_scenario,'provider_timeout',now_at
  );
  RETURN 'lost';
 END IF;
 outcome:=simulation.transition_scenario_qualification_failure(
  requested_scenario,requested_error,now_at
 );
 IF outcome='retry' THEN RETURN 'retry'; END IF;
 IF outcome='failed' THEN RETURN 'failed'; END IF;
 RETURN 'lost';
END
$function$;

-- Operator-only recovery for an exhausted job. It cannot revive a withdrawn,
-- cancelled, approved or otherwise ineligible revision.
CREATE FUNCTION simulation.retry_scenario_qualification(requested_scenario uuid)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
 selected_scenario uuid;
 selected_job simulation.browser_scenario_qualification_job%ROWTYPE;
 input record;
 retry_at timestamptz;
BEGIN
 IF requested_scenario IS NULL THEN RETURN 'invalid'; END IF;
 SELECT scenario.id INTO selected_scenario
 FROM simulation.scenario AS scenario
 JOIN simulation.browser_scenario_author_event AS authored
  ON authored.scenario_id=scenario.id
 WHERE scenario.id=requested_scenario FOR UPDATE OF scenario;
 IF NOT FOUND THEN RETURN 'not_found'; END IF;
 SELECT job.* INTO selected_job
 FROM simulation.browser_scenario_qualification_job AS job
 WHERE job.scenario_id=requested_scenario FOR UPDATE;
 IF NOT FOUND OR selected_job.state<>'failed' THEN RETURN 'not_found'; END IF;
 SELECT candidate.* INTO input
 FROM simulation.scenario_qualification_input(requested_scenario) AS candidate;
 IF NOT FOUND OR input.material_digest IS DISTINCT FROM selected_job.material_digest
 THEN RETURN 'not_found'; END IF;
 retry_at:=clock_timestamp();
 UPDATE simulation.browser_scenario_qualification_job AS job SET
  state='queued',attempts=0,next_try_at=retry_at,
  lease_token=NULL,lease_expires_at=NULL,acknowledged_lease_token=NULL,
  finishing_xid=NULL,
  error_code=NULL,updated_at=retry_at,finished_at=NULL
 WHERE job.scenario_id=requested_scenario;
 RETURN 'queued';
END
$function$;

CREATE OR REPLACE FUNCTION simulation.visible_scenario_qualification_status(
 session_token text,requested_scenario uuid
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
 manager record;
 reviewer record;
 result text;
 authority_expires_at timestamptz;
BEGIN
 SELECT * INTO STRICT manager
 FROM identity.lock_platform_catalog_manager(session_token,false);
 IF manager.status='authorized' THEN
  authority_expires_at:=manager.expires_at;
 ELSE
  SELECT * INTO STRICT reviewer
  FROM identity.lock_platform_content_reviewer(session_token,false);
  IF reviewer.status<>'authorized' THEN RETURN NULL; END IF;
  authority_expires_at:=reviewer.expires_at;
 END IF;
 SELECT CASE
  WHEN review.scenario_id IS NOT NULL AND NOT scenario.approved
   AND hold.scenario_id IS NULL THEN 'withdrawn'
  WHEN qualification.scenario_id IS NOT NULL THEN 'passed'
  WHEN job.state='running' THEN 'running'
  WHEN job.state='retry' THEN 'retrying'
  WHEN job.state='failed' THEN 'failed'
  WHEN job.state='cancelled' THEN 'cancelled'
  WHEN hold.scenario_id IS NOT NULL THEN 'legacy_hold'
  ELSE 'pending'
 END INTO result
 FROM simulation.scenario AS scenario
 JOIN simulation.browser_scenario_author_event AS authored
  ON authored.scenario_id=scenario.id
 LEFT JOIN simulation.browser_scenario_review_event AS review
  ON review.scenario_id=scenario.id
 LEFT JOIN simulation.browser_scenario_qualification_hold AS hold
  ON hold.scenario_id=scenario.id
 AND hold.review_event_id=review.event_id
 AND hold.scenario_material_digest=review.material_digest
 AND hold.cancelled_at IS NULL
 LEFT JOIN simulation.browser_scenario_qualification_event AS qualification
  ON qualification.scenario_id=scenario.id
 AND qualification.contract='container-artifact-integrity/v1'
 AND qualification.scenario_material_digest=
     simulation.scenario_material_digest(scenario.id)
 LEFT JOIN simulation.browser_scenario_qualification_job AS job
  ON job.scenario_id=scenario.id AND job.material_digest=
     simulation.scenario_material_digest(scenario.id)
 WHERE scenario.id=requested_scenario;
 IF authority_expires_at<=clock_timestamp() THEN RETURN NULL; END IF;
 RETURN result;
END
$function$;

REVOKE ALL ON simulation.browser_scenario_qualification_job FROM PUBLIC;
REVOKE ALL ON FUNCTION
 simulation.browser_scenario_material_digest_value(
  uuid,text,text,text,text,bigint,integer,jsonb
 ),
 simulation.enqueue_browser_scenario_qualification(),
 simulation.transition_scenario_qualification_failure(uuid,text,timestamptz),
 simulation.complete_scenario_qualification_job(),
 simulation.cancel_held_scenario_qualification_job(),
 simulation.cancel_draft_scenario_qualification_job(),
 simulation.claim_scenario_qualification(uuid),
 simulation.finish_scenario_qualification(uuid,uuid,jsonb),
 simulation.fail_scenario_qualification(uuid,uuid,text),
 simulation.retry_scenario_qualification(uuid),
 simulation.scenario_qualification_input(uuid),
 simulation.record_scenario_qualification(uuid,text,jsonb)
FROM PUBLIC;

COMMIT;
