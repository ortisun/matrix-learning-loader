CREATE SCHEMA simulation;
CREATE TABLE simulation.scenario (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    program_id text NOT NULL,
    curriculum_version text NOT NULL,
    objective_id text NOT NULL,
    specification jsonb NOT NULL,
    ttl_seconds integer NOT NULL CHECK(ttl_seconds BETWEEN 5 AND 7200),
    approved boolean NOT NULL DEFAULT false,
    FOREIGN KEY (program_id,curriculum_version) REFERENCES curriculum.inventory
);
CREATE VIEW simulation.lesson_lab AS
SELECT e.edition_id,s.id,s.specification->>'title' AS title,s.specification->>'instructions' AS instructions
FROM content.approved_edition e
JOIN simulation.scenario s USING(program_id,curriculum_version,objective_id)
WHERE s.approved;
CREATE TABLE simulation.attempt (
    id uuid PRIMARY KEY,
    tenant_id uuid NOT NULL,
    learner_id uuid NOT NULL,
    edition_id uuid NOT NULL REFERENCES content.lesson(edition_id),
    scenario_id uuid NOT NULL REFERENCES simulation.scenario,
    specification jsonb NOT NULL,
    state text NOT NULL DEFAULT 'queued' CHECK(state IN ('queued','provisioning','ready','assessing','completed','expired','failed')),
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    result jsonb,
    retries integer NOT NULL DEFAULT 0,
    next_try timestamptz NOT NULL DEFAULT now(),
    cleaned_at timestamptz,
    FOREIGN KEY (tenant_id,learner_id) REFERENCES identity.membership ON DELETE CASCADE,
    CHECK((state='completed')=(result IS NOT NULL))
);
CREATE INDEX attempts_pending ON simulation.attempt(next_try,expires_at) WHERE cleaned_at IS NULL;
CREATE INDEX attempts_owned ON simulation.attempt(tenant_id,learner_id);
CREATE VIEW simulation.my_attempt WITH (security_barrier=true) AS
SELECT id,edition_id,scenario_id,state,created_at,expires_at,result,specification->>'title' AS title,
       specification->>'instructions' AS instructions
FROM simulation.attempt
WHERE tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid
  AND learner_id=nullif(current_setting('learning.user',true),'')::uuid;

CREATE FUNCTION simulation.request_lab(request_id uuid, edition uuid, scenario uuid)
RETURNS uuid LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog AS $$
DECLARE
    tenant uuid := nullif(current_setting('learning.tenant',true),'')::uuid;
    learner uuid := nullif(current_setting('learning.user',true),'')::uuid;
    inserted uuid;
BEGIN
    PERFORM pg_advisory_xact_lock(hashtextextended(tenant::text||learner::text,17));
    IF EXISTS(SELECT FROM simulation.my_attempt WHERE id=request_id AND edition_id=edition AND scenario_id=scenario) THEN RETURN request_id; END IF;
    IF (SELECT count(*) FROM simulation.my_attempt WHERE state IN ('queued','provisioning','ready','assessing') AND expires_at>now())>=2 THEN
        RAISE EXCEPTION 'active laboratory quota reached' USING ERRCODE='P0001';
    END IF;
    INSERT INTO simulation.attempt(id,tenant_id,learner_id,edition_id,scenario_id,specification,expires_at)
    SELECT request_id,tenant,learner,edition,s.id,s.specification,now()+make_interval(secs=>s.ttl_seconds)
    FROM simulation.scenario s JOIN simulation.lesson_lab l ON l.id=s.id
    WHERE s.id=scenario AND l.edition_id=edition RETURNING id INTO inserted;
    RETURN inserted;
END;
$$;
REVOKE ALL ON FUNCTION simulation.request_lab(uuid,uuid,uuid) FROM PUBLIC;

CREATE FUNCTION simulation.submit_lab(attempt_id uuid)
RETURNS boolean LANGUAGE sql SECURITY DEFINER SET search_path=pg_catalog AS $$
    WITH changed AS (
        UPDATE simulation.attempt SET state='assessing',next_try=now(),retries=0
        WHERE id=attempt_id AND id IN (SELECT id FROM simulation.my_attempt)
          AND state='ready' AND expires_at>now() RETURNING id
    ) SELECT EXISTS(SELECT FROM changed) OR EXISTS(SELECT FROM simulation.my_attempt WHERE id=attempt_id AND state IN ('assessing','completed'));
$$;
REVOKE ALL ON FUNCTION simulation.submit_lab(uuid) FROM PUBLIC;
