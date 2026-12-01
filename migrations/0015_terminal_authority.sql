-- Runtime registrations are written by the execution host after verifying engine metadata.
-- Administrators decide which exact scenario definitions may offer a browser terminal.
CREATE TABLE simulation.terminal_profile (
    scenario_fingerprint bytea PRIMARY KEY CHECK(octet_length(scenario_fingerprint)=32)
);

CREATE TABLE simulation.terminal_runtime (
    attempt_id uuid PRIMARY KEY REFERENCES simulation.attempt(id) ON DELETE CASCADE,
    generation uuid NOT NULL UNIQUE,
    scenario_fingerprint bytea NOT NULL REFERENCES simulation.terminal_profile ON DELETE CASCADE,
    host_id uuid NOT NULL,
    container_id text NOT NULL UNIQUE CHECK(container_id ~ '^[0-9a-f]{64}$')
);

CREATE TABLE simulation.terminal_ticket (
    hash bytea PRIMARY KEY CHECK(octet_length(hash)=32),
    attempt_id uuid NOT NULL REFERENCES simulation.attempt(id) ON DELETE CASCADE,
    generation uuid NOT NULL REFERENCES simulation.terminal_runtime(generation) ON DELETE CASCADE,
    session_hash bytea NOT NULL REFERENCES identity.session(token_hash) ON DELETE CASCADE,
    origin text NOT NULL CHECK(length(origin) BETWEEN 1 AND 512),
    issued_at timestamptz NOT NULL,
    expires_at timestamptz NOT NULL,
    consumed_at timestamptz,
    revoked_at timestamptz,
    CHECK(issued_at<expires_at)
);

CREATE INDEX terminal_ticket_attempt ON simulation.terminal_ticket(attempt_id);
CREATE INDEX terminal_ticket_issuance ON simulation.terminal_ticket(session_hash,issued_at);

CREATE TABLE simulation.terminal_lease (
    attempt_id uuid PRIMARY KEY REFERENCES simulation.attempt(id) ON DELETE CASCADE,
    generation uuid NOT NULL REFERENCES simulation.terminal_runtime(generation) ON DELETE CASCADE,
    session_hash bytea NOT NULL REFERENCES identity.session(token_hash) ON DELETE CASCADE,
    connection_id uuid NOT NULL UNIQUE,
    expires_at timestamptz NOT NULL
);

CREATE FUNCTION simulation.issue_terminal_ticket(
    session_token text, requested_attempt uuid, ticket_hash bytea, request_origin text
)
RETURNS TABLE(status text,ticket_expires_at timestamptz,attempt_expires_at timestamptz)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog AS $$
DECLARE
    caller identity.session%ROWTYPE;
    attempt simulation.attempt%ROWTYPE;
    runtime simulation.terminal_runtime%ROWTYPE;
    current_timepoint timestamptz;
    deadline timestamptz;
BEGIN
    IF session_token IS NULL OR octet_length(session_token) <> 64 THEN
        RETURN QUERY SELECT 'unauthenticated',NULL::timestamptz,NULL::timestamptz;
        RETURN;
    END IF;
    IF octet_length(ticket_hash) IS DISTINCT FROM 32 OR request_origin IS NULL
       OR length(request_origin) NOT BETWEEN 1 AND 512 THEN
        RETURN QUERY SELECT 'invalid',NULL::timestamptz,NULL::timestamptz;
        RETURN;
    END IF;
    SELECT * INTO caller FROM identity.session s
    WHERE s.token_hash=public.digest(session_token,'sha256')
      AND s.revoked_at IS NULL AND s.expires_at>clock_timestamp();
    IF NOT FOUND THEN
        RETURN QUERY SELECT 'unauthenticated',NULL::timestamptz,NULL::timestamptz;
        RETURN;
    END IF;
    -- Rate limit across a learner's attempts and sessions.
    PERFORM pg_advisory_xact_lock(hashtextextended(caller.tenant_id::text||caller.user_id::text,18));
    SELECT a.* INTO attempt FROM simulation.attempt a
    WHERE a.id=requested_attempt AND a.tenant_id=caller.tenant_id AND a.learner_id=caller.user_id FOR UPDATE;
    SELECT s.* INTO caller FROM identity.session s WHERE s.token_hash=caller.token_hash
      AND s.revoked_at IS NULL AND s.expires_at>clock_timestamp();
    IF NOT FOUND THEN
        RETURN QUERY SELECT 'unauthenticated',NULL::timestamptz,NULL::timestamptz;
        RETURN;
    END IF;
    IF attempt.id IS NULL THEN
        RETURN QUERY SELECT 'not_found',NULL::timestamptz,NULL::timestamptz;
        RETURN;
    END IF;
    current_timepoint := clock_timestamp();
    IF attempt.state<>'ready' OR attempt.expires_at<=current_timepoint OR EXISTS(
        SELECT FROM simulation.terminal_lease l WHERE l.attempt_id=attempt.id AND l.expires_at>current_timepoint
    ) THEN
        RETURN QUERY SELECT 'conflict',NULL::timestamptz,NULL::timestamptz;
        RETURN;
    END IF;
    SELECT r.* INTO runtime FROM simulation.terminal_runtime r WHERE r.attempt_id=attempt.id
      AND r.scenario_fingerprint=public.digest(attempt.specification::text,'sha256');
    IF NOT FOUND THEN
        RETURN QUERY SELECT 'unavailable',NULL::timestamptz,NULL::timestamptz;
        RETURN;
    END IF;
    IF (SELECT count(*) FROM simulation.terminal_ticket t JOIN identity.session s ON s.token_hash=t.session_hash
        WHERE s.tenant_id=caller.tenant_id AND s.user_id=caller.user_id
          AND t.issued_at>current_timepoint-interval '1 minute')>=6 THEN
        RETURN QUERY SELECT 'throttled',NULL::timestamptz,NULL::timestamptz;
        RETURN;
    END IF;
    deadline := least(current_timepoint+interval '30 seconds',caller.expires_at,attempt.expires_at);
    IF deadline<=current_timepoint THEN
        RETURN QUERY SELECT 'conflict',NULL::timestamptz,NULL::timestamptz;
        RETURN;
    END IF;
    UPDATE simulation.terminal_ticket SET revoked_at=current_timepoint
    WHERE attempt_id=attempt.id AND session_hash=caller.token_hash AND consumed_at IS NULL AND revoked_at IS NULL;
    INSERT INTO simulation.terminal_ticket(hash,attempt_id,generation,session_hash,origin,issued_at,expires_at)
    VALUES(ticket_hash,attempt.id,runtime.generation,caller.token_hash,request_origin,current_timepoint,deadline);
    RETURN QUERY SELECT 'issued',deadline,attempt.expires_at;
END
$$;

CREATE FUNCTION simulation.consume_terminal_ticket(
    ticket_hash bytea, request_origin text, requested_host uuid, new_connection uuid
)
RETURNS TABLE(attempt_id uuid,generation uuid,container_id text,lease_expires_at timestamptz,
              attempt_expires_at timestamptz,authority_time timestamptz)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog AS $$
DECLARE
    context_attempt uuid;
    current_timepoint timestamptz;
    candidate record;
BEGIN
    SELECT t.attempt_id INTO context_attempt FROM simulation.terminal_ticket t WHERE t.hash=ticket_hash;
    PERFORM FROM simulation.attempt a WHERE a.id=context_attempt FOR UPDATE;
    IF NOT FOUND THEN RETURN; END IF;
    current_timepoint := clock_timestamp();
    SELECT r.generation,r.container_id,a.expires_at AS attempt_deadline,s.expires_at AS session_deadline,
           t.session_hash INTO candidate
    FROM simulation.terminal_ticket t
    JOIN simulation.attempt a ON a.id=t.attempt_id
    JOIN simulation.terminal_runtime r ON r.attempt_id=a.id AND r.generation=t.generation
    JOIN identity.session s ON s.token_hash=t.session_hash
    WHERE t.hash=ticket_hash AND t.origin=request_origin AND t.revoked_at IS NULL AND t.consumed_at IS NULL
      AND t.expires_at>current_timepoint AND a.state='ready' AND a.expires_at>current_timepoint
      AND r.host_id=requested_host AND r.scenario_fingerprint=public.digest(a.specification::text,'sha256')
      AND s.revoked_at IS NULL AND s.expires_at>current_timepoint
      AND s.tenant_id=a.tenant_id AND s.user_id=a.learner_id;
    IF NOT FOUND OR EXISTS(SELECT FROM simulation.terminal_lease l
                            WHERE l.attempt_id=context_attempt AND l.expires_at>current_timepoint) THEN
        RETURN;
    END IF;
    lease_expires_at := least(current_timepoint+interval '10 seconds',candidate.attempt_deadline,candidate.session_deadline);
    UPDATE simulation.terminal_ticket t SET consumed_at=current_timepoint WHERE t.hash=ticket_hash;
    DELETE FROM simulation.terminal_lease l WHERE l.attempt_id=context_attempt;
    INSERT INTO simulation.terminal_lease(attempt_id,generation,session_hash,connection_id,expires_at)
    VALUES(context_attempt,candidate.generation,candidate.session_hash,new_connection,lease_expires_at);
    RETURN QUERY SELECT context_attempt,candidate.generation,candidate.container_id,lease_expires_at,
                        candidate.attempt_deadline,current_timepoint;
END
$$;

CREATE FUNCTION simulation.renew_terminal_lease(requested_attempt uuid, requested_connection uuid, requested_host uuid)
RETURNS TABLE(lease_expires_at timestamptz,authority_time timestamptz)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog AS $$
DECLARE
    current_timepoint timestamptz;
BEGIN
    PERFORM FROM simulation.attempt a WHERE a.id=requested_attempt FOR UPDATE;
    IF NOT FOUND THEN RETURN; END IF;
    current_timepoint := clock_timestamp();
    RETURN QUERY
    UPDATE simulation.terminal_lease l
       SET expires_at=least(current_timepoint+interval '10 seconds',a.expires_at,s.expires_at)
      FROM simulation.attempt a, simulation.terminal_runtime r, identity.session s
     WHERE l.attempt_id=requested_attempt AND l.connection_id=requested_connection
       AND l.expires_at>current_timepoint AND r.attempt_id=l.attempt_id AND r.generation=l.generation
       AND r.host_id=requested_host AND r.scenario_fingerprint=public.digest(a.specification::text,'sha256')
       AND a.id=l.attempt_id AND a.state='ready' AND a.expires_at>current_timepoint
       AND s.token_hash=l.session_hash AND s.revoked_at IS NULL AND s.expires_at>current_timepoint
       AND s.tenant_id=a.tenant_id AND s.user_id=a.learner_id
    RETURNING l.expires_at,current_timepoint;
END
$$;

CREATE FUNCTION simulation.revoke_terminal_access()
RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog AS $$
BEGIN
    UPDATE simulation.terminal_ticket SET revoked_at=clock_timestamp()
    WHERE attempt_id=NEW.id AND consumed_at IS NULL AND revoked_at IS NULL;
    DELETE FROM simulation.terminal_lease WHERE attempt_id=NEW.id;
    RETURN NULL;
END
$$;

CREATE TRIGGER revoke_terminal_access
AFTER UPDATE OF state ON simulation.attempt
FOR EACH ROW WHEN (OLD.state='ready' AND NEW.state<>'ready')
EXECUTE FUNCTION simulation.revoke_terminal_access();

REVOKE ALL ON simulation.terminal_profile,simulation.terminal_runtime,simulation.terminal_ticket,simulation.terminal_lease FROM PUBLIC;
REVOKE ALL ON FUNCTION simulation.issue_terminal_ticket(text,uuid,bytea,text) FROM PUBLIC;
REVOKE ALL ON FUNCTION simulation.consume_terminal_ticket(bytea,text,uuid,uuid) FROM PUBLIC;
REVOKE ALL ON FUNCTION simulation.renew_terminal_lease(uuid,uuid,uuid) FROM PUBLIC;
REVOKE ALL ON FUNCTION simulation.revoke_terminal_access() FROM PUBLIC;
