-- Serialize repeated submissions and read the latest state after a concurrent submit.
CREATE OR REPLACE FUNCTION simulation.submit_lab(attempt_id uuid)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog AS $$
DECLARE
    current_state text;
    deadline timestamptz;
BEGIN
    SELECT state, expires_at INTO current_state, deadline FROM simulation.attempt
    WHERE id=attempt_id
      AND tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid
      AND learner_id=nullif(current_setting('learning.user',true),'')::uuid
    FOR UPDATE;
    IF NOT FOUND THEN RETURN false; END IF;
    IF current_state IN ('assessing','completed') THEN RETURN true; END IF;
    IF current_state <> 'ready' OR deadline <= clock_timestamp() THEN RETURN false; END IF;
    UPDATE simulation.attempt SET state='assessing',next_try=now(),retries=0 WHERE id=attempt_id;
    RETURN true;
END;
$$;
