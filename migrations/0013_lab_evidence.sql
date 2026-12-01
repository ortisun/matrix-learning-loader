ALTER TABLE simulation.attempt
    DROP CONSTRAINT attempt_state_check,
    ADD COLUMN submission_requested_at timestamptz,
    ADD CONSTRAINT attempt_state_check CHECK (
        state IN ('queued','provisioning','ready','capturing','assessing','completed','expired','failed')
    );

-- One insert-only evidence snapshot per attempt. Runtime roles receive SELECT and INSERT only.
CREATE TABLE simulation.submission (
    attempt_id uuid PRIMARY KEY REFERENCES simulation.attempt(id) ON DELETE CASCADE,
    evidence jsonb NOT NULL,
    sealed_at timestamptz NOT NULL,
    accepted_at timestamptz NOT NULL DEFAULT now()
);
REVOKE UPDATE, DELETE, TRUNCATE ON simulation.submission FROM PUBLIC;

-- Assessments started before evidence snapshots existed have no durable grading input.
-- Requeue them for capture instead of allowing the old live-runtime grader to commit a result.
UPDATE simulation.attempt
SET state='capturing',
    submission_requested_at=clock_timestamp(),
    next_try=least(next_try,now()),
    retries=0
WHERE state='assessing' AND result IS NULL;

ALTER TABLE simulation.attempt ADD CONSTRAINT attempt_capture_has_request CHECK (
    state NOT IN ('capturing','assessing') OR submission_requested_at IS NOT NULL
);

-- The deferred check permits either statement order while requiring the evidence insert and
-- capturing -> assessing transition to commit atomically.
CREATE FUNCTION simulation.require_assessment_evidence()
RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog AS $$
BEGIN
    IF NEW.state='assessing' AND NOT EXISTS (
        SELECT FROM simulation.submission WHERE attempt_id=NEW.id
    ) THEN
        RAISE EXCEPTION 'assessment requires sealed evidence'
            USING ERRCODE='23514', CONSTRAINT='attempt_assessment_has_evidence';
    END IF;
    RETURN NULL;
END;
$$;
REVOKE ALL ON FUNCTION simulation.require_assessment_evidence() FROM PUBLIC;
CREATE CONSTRAINT TRIGGER attempt_assessment_has_evidence
AFTER INSERT OR UPDATE OF state ON simulation.attempt
DEFERRABLE INITIALLY DEFERRED
FOR EACH ROW EXECUTE FUNCTION simulation.require_assessment_evidence();

-- Capturing is active work and therefore counts against the learner's admission quota.
CREATE OR REPLACE FUNCTION simulation.request_lab(request_id uuid, edition uuid, scenario uuid)
RETURNS uuid LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog AS $$
DECLARE
    tenant uuid := nullif(current_setting('learning.tenant',true),'')::uuid;
    learner uuid := nullif(current_setting('learning.user',true),'')::uuid;
    inserted uuid;
BEGIN
    PERFORM pg_advisory_xact_lock(hashtextextended(tenant::text||learner::text,17));
    IF EXISTS(SELECT FROM simulation.my_attempt WHERE id=request_id AND edition_id=edition AND scenario_id=scenario) THEN RETURN request_id; END IF;
    IF (SELECT count(*) FROM simulation.my_attempt WHERE state IN ('queued','provisioning','ready','capturing','assessing') AND expires_at>now())>=2 THEN
        RAISE EXCEPTION 'active laboratory quota reached' USING ERRCODE='P0001';
    END IF;
    INSERT INTO simulation.attempt(id,tenant_id,learner_id,edition_id,scenario_id,specification,expires_at)
    SELECT request_id,tenant,learner,edition,s.id,s.specification,now()+make_interval(secs=>s.ttl_seconds)
    FROM simulation.scenario s JOIN simulation.lesson_lab l ON l.id=s.id
    WHERE s.id=scenario AND l.edition_id=edition RETURNING id INTO inserted;
    RETURN inserted;
END;
$$;

-- Lock exactly one owned attempt. Repeated requests observe the serialized state transition.
CREATE OR REPLACE FUNCTION simulation.submit_lab(attempt_id uuid)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog AS $$
DECLARE
    current_state text;
    deadline timestamptz;
BEGIN
    SELECT state,expires_at INTO current_state,deadline
    FROM simulation.attempt
    WHERE id=attempt_id
      AND tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid
      AND learner_id=nullif(current_setting('learning.user',true),'')::uuid
    FOR UPDATE;
    IF NOT FOUND THEN RETURN false; END IF;
    IF current_state IN ('capturing','completed') THEN RETURN true; END IF;
    IF current_state='assessing' THEN
        RETURN EXISTS (SELECT FROM simulation.submission s WHERE s.attempt_id=$1);
    END IF;
    IF current_state<>'ready' OR deadline<=clock_timestamp() THEN RETURN false; END IF;
    UPDATE simulation.attempt
    SET state='capturing',submission_requested_at=clock_timestamp(),next_try=now(),retries=0
    WHERE id=attempt_id;
    RETURN true;
END;
$$;
