BEGIN;

-- Lock order shared with strict examination admission:
-- nonlocking principal discovery -> learner policy -> existing quota -> lab row.
-- The policy key is user-wide, including that user's other tenant memberships.
-- CREATE OR REPLACE preserves the existing HTTP/worker/broker execution grants.

CREATE OR REPLACE FUNCTION simulation.request_lab(request_id uuid, edition uuid, scenario uuid)
RETURNS uuid LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog AS $function$
DECLARE
    tenant uuid := nullif(current_setting('learning.tenant',true),'')::uuid;
    learner uuid := nullif(current_setting('learning.user',true),'')::uuid;
    inserted uuid;
BEGIN
    IF tenant IS NULL OR learner IS NULL OR NOT EXISTS (
        SELECT FROM identity.membership member
        WHERE member.tenant_id=tenant AND member.user_id=learner
    ) THEN
        RAISE EXCEPTION 'laboratory access is not authorized' USING ERRCODE='42501';
    END IF;
    PERFORM pg_advisory_xact_lock_shared(examination.learner_policy_key(learner));
    PERFORM pg_advisory_xact_lock(hashtextextended(tenant::text||learner::text,17));
    IF NOT EXISTS (
        SELECT FROM identity.membership member
        WHERE member.tenant_id=tenant AND member.user_id=learner
    ) OR EXISTS (SELECT FROM examination.active_strict_attempt(learner)) THEN
        RAISE EXCEPTION 'laboratory access is not authorized' USING ERRCODE='42501';
    END IF;
    IF EXISTS (
        SELECT FROM simulation.my_attempt
        WHERE id=request_id AND edition_id=edition AND scenario_id=scenario
    ) THEN RETURN request_id; END IF;
    IF (SELECT count(*) FROM simulation.my_attempt
        WHERE state IN ('queued','provisioning','ready','capturing','assessing')
          AND expires_at>now())>=2 THEN
        RAISE EXCEPTION 'active laboratory quota reached' USING ERRCODE='P0001';
    END IF;
    INSERT INTO simulation.attempt(id,tenant_id,learner_id,edition_id,scenario_id,specification,expires_at)
    SELECT request_id,tenant,learner,edition,s.id,s.specification,now()+make_interval(secs=>s.ttl_seconds)
    FROM simulation.scenario s JOIN simulation.lesson_lab l ON l.id=s.id
    WHERE s.id=scenario AND l.edition_id=edition RETURNING id INTO inserted;
    RETURN inserted;
END
$function$;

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
    IF EXISTS (SELECT FROM examination.active_strict_attempt(principal_learner)) THEN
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
    IF NOT FOUND OR EXISTS (
        SELECT FROM examination.active_strict_attempt(principal_learner)
    ) THEN RETURN; END IF;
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
    IF NOT FOUND OR EXISTS (
        SELECT FROM examination.active_strict_attempt(principal_learner)
    ) THEN RETURN; END IF;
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

-- No new table or helper grants are needed. HTTP keeps request/issue authority;
-- the separate trusted broker keeps consume/renew; runtime registration remains
-- worker-only. SQLSTATE 42501 is the laboratory policy-denial contract.
REVOKE ALL ON FUNCTION simulation.request_lab(uuid,uuid,uuid),
    simulation.issue_terminal_ticket(text,uuid,bytea,text),
    simulation.consume_terminal_ticket(bytea,text,uuid,uuid),
    simulation.renew_terminal_lease(uuid,uuid,uuid)
FROM PUBLIC;

COMMIT;
