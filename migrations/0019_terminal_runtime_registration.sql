-- The runtime worker calls this only after inspecting the isolated engine runtime.
CREATE FUNCTION simulation.register_terminal_runtime(
    requested_attempt uuid, requested_host uuid, engine_container text, fingerprint bytea
)
RETURNS TABLE(status text,generation uuid)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog AS $$
DECLARE
    current_state text;
    deadline timestamptz;
    expected bytea;
    registered simulation.terminal_runtime%ROWTYPE;
BEGIN
    IF requested_host IS NULL OR requested_host='00000000-0000-0000-0000-000000000000'::uuid
       OR engine_container IS NULL OR engine_container !~ '^[0-9a-f]{64}$'
       OR octet_length(fingerprint) IS DISTINCT FROM 32 THEN
        RETURN QUERY SELECT 'invalid',NULL::uuid;
        RETURN;
    END IF;

    SELECT a.state,a.expires_at,public.digest(a.specification::text,'sha256')
    INTO current_state,deadline,expected
    FROM simulation.attempt a WHERE a.id=requested_attempt FOR UPDATE;
    IF NOT FOUND OR current_state<>'provisioning' THEN
        RETURN QUERY SELECT 'not_provisioning',NULL::uuid;
        RETURN;
    END IF;
    IF deadline<=clock_timestamp() THEN
        RETURN QUERY SELECT 'expired',NULL::uuid;
        RETURN;
    END IF;
    IF expected<>fingerprint THEN
        RETURN QUERY SELECT 'invalid',NULL::uuid;
        RETURN;
    END IF;
    IF NOT EXISTS(SELECT FROM simulation.terminal_profile p WHERE p.scenario_fingerprint=fingerprint) THEN
        RETURN QUERY SELECT 'not_allowlisted',NULL::uuid;
        RETURN;
    END IF;

    SELECT r.* INTO registered FROM simulation.terminal_runtime r WHERE r.attempt_id=requested_attempt;
    IF FOUND THEN
        IF (registered.host_id,registered.container_id,registered.scenario_fingerprint)=
           (requested_host,engine_container,fingerprint) THEN
            RETURN QUERY SELECT 'registered',registered.generation;
        ELSE
            RETURN QUERY SELECT 'conflict',NULL::uuid;
        END IF;
        RETURN;
    END IF;

    INSERT INTO simulation.terminal_runtime(attempt_id,generation,scenario_fingerprint,host_id,container_id)
    VALUES(requested_attempt,gen_random_uuid(),fingerprint,requested_host,engine_container)
    RETURNING terminal_runtime.generation INTO generation;
    RETURN QUERY SELECT 'registered',generation;
END
$$;
REVOKE ALL ON FUNCTION simulation.register_terminal_runtime(uuid,uuid,text,bytea) FROM PUBLIC;
