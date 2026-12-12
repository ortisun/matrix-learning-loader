BEGIN;

-- ADR 0032: a graded Kubernetes mock exam keeps its clusters for a review
-- window. The worker sets review_until when it records the grade and
-- review_opened_at once a fresh terminal runtime is registered for it.
ALTER TABLE simulation.attempt
    ADD COLUMN review_until timestamptz,
    ADD COLUMN review_opened_at timestamptz;

-- When terminal access ends for an attempt: its deadline while it is ready,
-- the end of its review window while a graded mock exam is reviewed, and no
-- time otherwise. Capture and submission keep requiring a ready attempt.
CREATE FUNCTION simulation.terminal_deadline(attempt simulation.attempt)
RETURNS timestamptz LANGUAGE sql STABLE SET search_path=pg_catalog AS $function$
    SELECT CASE
        WHEN attempt.state='ready' THEN attempt.expires_at
        WHEN attempt.state='completed' AND attempt.execution_provider='kubernetes-exam'
             AND attempt.cleaned_at IS NULL AND attempt.review_opened_at IS NOT NULL
             AND attempt.review_until>clock_timestamp() THEN attempt.review_until
    END
$function$;
REVOKE ALL ON FUNCTION simulation.terminal_deadline(simulation.attempt) FROM PUBLIC;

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
    IF examination.strict_attempt_restricts(principal_learner,principal_tenant,attempt.id) THEN
        RETURN QUERY SELECT 'restricted'::text,NULL::timestamptz,NULL::timestamptz;
        RETURN;
    END IF;
    current_timepoint := clock_timestamp();
    IF simulation.terminal_deadline(attempt) IS NULL
       OR simulation.terminal_deadline(attempt)<=current_timepoint OR EXISTS (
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
    deadline := least(current_timepoint+interval '30 seconds',caller.expires_at,simulation.terminal_deadline(attempt));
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
    RETURN QUERY SELECT 'issued'::text,deadline,simulation.terminal_deadline(attempt);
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
    IF NOT FOUND OR examination.strict_attempt_restricts(principal_learner,principal_tenant,context_attempt) THEN
        RETURN;
    END IF;
    current_timepoint := clock_timestamp();
    SELECT r.generation,r.container_id,simulation.terminal_deadline(a) AS attempt_deadline,
           s.expires_at AS session_deadline,t.session_hash INTO candidate
    FROM simulation.terminal_ticket t
    JOIN simulation.attempt a ON a.id=t.attempt_id
    JOIN simulation.terminal_runtime r ON r.attempt_id=a.id AND r.generation=t.generation
    JOIN identity.session s ON s.token_hash=t.session_hash
    WHERE t.hash=ticket_hash AND t.attempt_id=context_attempt
      AND t.session_hash=principal_session AND t.origin=request_origin
      AND t.revoked_at IS NULL AND t.consumed_at IS NULL
      AND t.expires_at>current_timepoint AND simulation.terminal_deadline(a)>current_timepoint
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
    IF NOT FOUND OR examination.strict_attempt_restricts(principal_learner,principal_tenant,requested_attempt) THEN
        RETURN;
    END IF;
    current_timepoint := clock_timestamp();
    RETURN QUERY
    UPDATE simulation.terminal_lease l
       SET expires_at=least(current_timepoint+interval '10 seconds',simulation.terminal_deadline(a),s.expires_at)
      FROM simulation.attempt a,simulation.terminal_runtime r,identity.session s
     WHERE l.attempt_id=requested_attempt AND l.connection_id=requested_connection
       AND l.session_hash=principal_session AND l.expires_at>current_timepoint
       AND r.attempt_id=l.attempt_id AND r.generation=l.generation
       AND r.host_id=requested_host
       AND r.scenario_fingerprint=public.digest(a.specification::text,'sha256')
       AND a.id=l.attempt_id AND simulation.terminal_deadline(a)>current_timepoint
       AND a.tenant_id=principal_tenant AND a.learner_id=principal_learner
       AND s.token_hash=principal_session AND s.revoked_at IS NULL AND s.expires_at>current_timepoint
       AND s.tenant_id=principal_tenant AND s.user_id=principal_learner
    RETURNING l.expires_at,current_timepoint;
END
$function$;

-- Register the review's terminal runtime: a new generation for a graded mock
-- exam inside its window, replacing the sealed exam runtime and any ticket
-- or lease issued for it.
CREATE FUNCTION simulation.register_review_runtime(
    requested_attempt uuid, requested_host uuid, engine_container text, fingerprint bytea
)
RETURNS TABLE(status text,generation uuid)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog AS $function$
DECLARE
    target simulation.attempt%ROWTYPE;
    created uuid;
BEGIN
    IF requested_host IS NULL OR requested_host='00000000-0000-0000-0000-000000000000'::uuid
       OR engine_container IS NULL OR engine_container !~ '^[0-9a-f]{64}$'
       OR octet_length(fingerprint) IS DISTINCT FROM 32 THEN
        RETURN QUERY SELECT 'invalid',NULL::uuid;
        RETURN;
    END IF;
    SELECT a.* INTO target FROM simulation.attempt a WHERE a.id=requested_attempt FOR UPDATE;
    IF NOT FOUND OR target.state<>'completed' OR target.execution_provider<>'kubernetes-exam'
       OR target.cleaned_at IS NOT NULL OR target.review_until IS NULL
       OR target.review_until<=clock_timestamp() THEN
        RETURN QUERY SELECT 'not_reviewing',NULL::uuid;
        RETURN;
    END IF;
    IF public.digest(target.specification::text,'sha256')<>fingerprint THEN
        RETURN QUERY SELECT 'invalid',NULL::uuid;
        RETURN;
    END IF;
    IF NOT EXISTS(SELECT FROM simulation.terminal_profile p WHERE p.scenario_fingerprint=fingerprint) THEN
        RETURN QUERY SELECT 'not_allowlisted',NULL::uuid;
        RETURN;
    END IF;
    DELETE FROM simulation.terminal_runtime r WHERE r.attempt_id=requested_attempt;
    INSERT INTO simulation.terminal_runtime(attempt_id,generation,scenario_fingerprint,host_id,container_id)
    VALUES(requested_attempt,gen_random_uuid(),fingerprint,requested_host,engine_container)
    RETURNING terminal_runtime.generation INTO created;
    UPDATE simulation.attempt SET review_opened_at=clock_timestamp() WHERE id=requested_attempt;
    RETURN QUERY SELECT 'registered',created;
END
$function$;
REVOKE ALL ON FUNCTION simulation.register_review_runtime(uuid,uuid,text,bytea) FROM PUBLIC;

-- The learner's review window: when it ends and whether its terminal is
-- open, or no row when the attempt is not theirs or has no window left.
CREATE FUNCTION simulation.my_review_window(session_token text, requested_attempt uuid)
RETURNS TABLE(review_until timestamptz,opened boolean)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path=pg_catalog AS $function$
    SELECT a.review_until,a.review_opened_at IS NOT NULL
    FROM identity.session s
    JOIN simulation.attempt a ON a.tenant_id=s.tenant_id AND a.learner_id=s.user_id
    WHERE s.token_hash=public.digest(session_token,'sha256')
      AND s.revoked_at IS NULL AND s.expires_at>clock_timestamp()
      AND a.id=requested_attempt AND a.state='completed'
      AND a.execution_provider='kubernetes-exam' AND a.cleaned_at IS NULL
      AND a.review_until>clock_timestamp()
$function$;
REVOKE ALL ON FUNCTION simulation.my_review_window(text,uuid) FROM PUBLIC;

-- End the learner's review now: terminal access stops and the worker
-- removes the clusters on its next pass.
CREATE FUNCTION simulation.end_review(session_token text, requested_attempt uuid)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog AS $function$
DECLARE
    caller identity.session%ROWTYPE;
    ended uuid;
BEGIN
    IF session_token IS NULL OR octet_length(session_token)<>64 THEN
        RETURN 'unauthenticated';
    END IF;
    SELECT s.* INTO caller FROM identity.session s
    WHERE s.token_hash=public.digest(session_token,'sha256')
      AND s.revoked_at IS NULL AND s.expires_at>clock_timestamp();
    IF NOT FOUND THEN RETURN 'unauthenticated'; END IF;
    UPDATE simulation.attempt a SET review_until=clock_timestamp(),next_try=now()
    WHERE a.id=requested_attempt AND a.tenant_id=caller.tenant_id AND a.learner_id=caller.user_id
      AND a.state='completed' AND a.review_until>clock_timestamp()
    RETURNING a.id INTO ended;
    IF ended IS NULL THEN RETURN 'not_found'; END IF;
    UPDATE simulation.terminal_ticket t SET revoked_at=clock_timestamp()
    WHERE t.attempt_id=ended AND t.consumed_at IS NULL AND t.revoked_at IS NULL;
    DELETE FROM simulation.terminal_lease l WHERE l.attempt_id=ended;
    RETURN 'ended';
END
$function$;
REVOKE ALL ON FUNCTION simulation.end_review(text,uuid) FROM PUBLIC;

COMMIT;
