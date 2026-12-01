BEGIN;

-- This is current authorization for an in-memory retained terminal, not a new
-- writer lease or durable shell state. The broker separately fixes the retention
-- ceiling from the original disconnect and cannot extend it by polling here.
CREATE FUNCTION simulation.read_terminal_retention(
    used_ticket_hash bytea,requested_attempt uuid,requested_generation uuid,requested_host uuid
)
RETURNS TABLE(session_scope text,retention_expires_at timestamptz,authority_time timestamptz)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog AS $function$
DECLARE principal_tenant uuid;principal_learner uuid;principal_session bytea;
        current_timepoint timestamptz;
BEGIN
    IF octet_length(used_ticket_hash) IS DISTINCT FROM 32
       OR requested_attempt IS NULL OR requested_generation IS NULL OR requested_host IS NULL THEN
        RETURN;
    END IF;
    SELECT attempt.tenant_id,attempt.learner_id,ticket.session_hash
    INTO principal_tenant,principal_learner,principal_session
    FROM simulation.terminal_ticket AS ticket
    JOIN simulation.attempt AS attempt ON attempt.id=ticket.attempt_id
    JOIN identity.session AS session ON session.token_hash=ticket.session_hash
      AND session.tenant_id=attempt.tenant_id AND session.user_id=attempt.learner_id
    WHERE ticket.hash=used_ticket_hash AND ticket.attempt_id=requested_attempt
      AND ticket.generation=requested_generation AND ticket.consumed_at IS NOT NULL
      AND ticket.revoked_at IS NULL;
    IF NOT FOUND THEN RETURN; END IF;

    -- Match consume/renew/admit lock order, and take a fresh clock after waits.
    PERFORM pg_advisory_xact_lock_shared(examination.learner_policy_key(principal_learner));
    PERFORM FROM simulation.attempt AS attempt
    WHERE attempt.id=requested_attempt AND attempt.tenant_id=principal_tenant
      AND attempt.learner_id=principal_learner FOR UPDATE;
    IF NOT FOUND OR EXISTS(
        SELECT FROM examination.active_strict_attempt(principal_learner)
    ) THEN RETURN; END IF;
    current_timepoint:=clock_timestamp();

    RETURN QUERY
    SELECT encode(public.digest(
               convert_to('matrix-terminal-retention/session-scope/v1:','UTF8')||ticket.session_hash,
               'sha256'),'hex'),
           least(attempt.expires_at,session.expires_at,current_timepoint+interval '30 seconds'),
           current_timepoint
    FROM simulation.terminal_ticket AS ticket
    JOIN simulation.attempt AS attempt ON attempt.id=ticket.attempt_id
    JOIN simulation.terminal_runtime AS runtime
      ON runtime.attempt_id=attempt.id AND runtime.generation=ticket.generation
    JOIN identity.session AS session ON session.token_hash=ticket.session_hash
    JOIN identity.membership AS membership
      ON membership.tenant_id=session.tenant_id AND membership.user_id=session.user_id
    WHERE ticket.hash=used_ticket_hash AND ticket.attempt_id=requested_attempt
      AND ticket.generation=requested_generation AND ticket.session_hash=principal_session
      AND ticket.consumed_at IS NOT NULL AND ticket.consumed_at<=current_timepoint
      AND ticket.revoked_at IS NULL
      -- Its single-use exchange already happened: ticket.expires_at is not a
      -- retention deadline and must not invalidate a still-authorized session.
      AND attempt.state='ready' AND attempt.expires_at>current_timepoint
      AND attempt.tenant_id=principal_tenant AND attempt.learner_id=principal_learner
      AND runtime.host_id=requested_host
      AND runtime.scenario_fingerprint=public.digest(attempt.specification::text,'sha256')
      AND session.revoked_at IS NULL AND session.expires_at>current_timepoint
      AND session.tenant_id=principal_tenant AND session.user_id=principal_learner;
END
$function$;

-- Releasing authority is permitted even after session revocation. Never renew a
-- lease as part of cleanup, and never remove another connection's replacement.
CREATE FUNCTION simulation.release_terminal_lease(
    requested_attempt uuid,requested_connection uuid,requested_host uuid
)
RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog AS $function$
DECLARE principal_tenant uuid;principal_learner uuid;
BEGIN
    SELECT attempt.tenant_id,attempt.learner_id INTO principal_tenant,principal_learner
    FROM simulation.attempt AS attempt
    JOIN simulation.terminal_lease AS lease ON lease.attempt_id=attempt.id
    JOIN simulation.terminal_runtime AS runtime
      ON runtime.attempt_id=lease.attempt_id AND runtime.generation=lease.generation
    WHERE attempt.id=requested_attempt AND lease.connection_id=requested_connection
      AND runtime.host_id=requested_host;
    IF NOT FOUND THEN RETURN false; END IF;

    PERFORM pg_advisory_xact_lock_shared(examination.learner_policy_key(principal_learner));
    PERFORM FROM simulation.attempt AS attempt
    WHERE attempt.id=requested_attempt AND attempt.tenant_id=principal_tenant
      AND attempt.learner_id=principal_learner FOR UPDATE;
    IF NOT FOUND THEN RETURN false; END IF;

    DELETE FROM simulation.terminal_lease AS lease
    USING simulation.terminal_runtime AS runtime
    WHERE lease.attempt_id=requested_attempt AND lease.connection_id=requested_connection
      AND runtime.attempt_id=lease.attempt_id AND runtime.generation=lease.generation
      AND runtime.host_id=requested_host AND lease.expires_at>clock_timestamp();
    RETURN FOUND;
END
$function$;

REVOKE ALL ON FUNCTION simulation.read_terminal_retention(bytea,uuid,uuid,uuid) FROM PUBLIC;
REVOKE ALL ON FUNCTION simulation.release_terminal_lease(uuid,uuid,uuid) FROM PUBLIC;

COMMIT;
