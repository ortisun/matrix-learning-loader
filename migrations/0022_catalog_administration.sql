BEGIN;

-- This is a platform-wide capability attached to one exact tenant membership.
-- Operators grant or revoke it with direct writes; application roles receive no
-- access to this table.
CREATE TABLE identity.platform_catalog_manager (
    tenant_id uuid NOT NULL,
    user_id uuid NOT NULL,
    granted_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    granted_by text NOT NULL DEFAULT session_user
        CHECK(length(btrim(granted_by)) BETWEEN 1 AND 256),
    PRIMARY KEY(tenant_id,user_id),
    FOREIGN KEY(tenant_id,user_id) REFERENCES identity.membership(tenant_id,user_id)
        ON DELETE CASCADE
);

CREATE TABLE catalog.program_creation_audit (
    event_id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    program_id text NOT NULL UNIQUE REFERENCES catalog.program(program_id),
    program_name text NOT NULL,
    actor_tenant_id uuid NOT NULL,
    actor_user_id uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);

CREATE FUNCTION catalog.reject_program_creation_audit_mutation()
RETURNS trigger
LANGUAGE plpgsql
SET search_path=pg_catalog
AS $function$
BEGIN
    RAISE EXCEPTION 'catalog creation audit events are immutable'
        USING ERRCODE='55000';
END
$function$;

CREATE TRIGGER immutable_program_creation_audit
BEFORE UPDATE OR DELETE ON catalog.program_creation_audit
FOR EACH ROW EXECUTE FUNCTION catalog.reject_program_creation_audit_mutation();

-- Default-definer view intentionally exposes only listed catalog fields. The
-- web role can read this view without any privilege on catalog.program.
CREATE VIEW catalog.public_program WITH (security_barrier=true) AS
SELECT program.program_id,program.name,program.public_id
FROM catalog.program program
WHERE program.listed;

CREATE FUNCTION catalog.can_manage_programs(session_token text)
RETURNS boolean
LANGUAGE plpgsql STABLE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
BEGIN
    IF session_token IS NULL OR octet_length(session_token)<>64
       OR session_token !~ '^[0-9A-Fa-f]{64}$' THEN
        RETURN false;
    END IF;
    RETURN EXISTS (
        SELECT FROM identity.session active_session
        JOIN identity.platform_catalog_manager manager
          ON manager.tenant_id=active_session.tenant_id
         AND manager.user_id=active_session.user_id
        WHERE active_session.token_hash=public.digest(session_token,'sha256')
          AND active_session.expires_at>statement_timestamp()
          AND active_session.revoked_at IS NULL
    );
END
$function$;

CREATE FUNCTION catalog.admin_programs(
    session_token text,after_program_id text,page_limit integer
)
RETURNS TABLE(program_id text,name text,listed boolean,public_id uuid)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    actor_tenant uuid;
    actor_user uuid;
    actor_expires_at timestamptz;
BEGIN
    IF session_token IS NULL OR octet_length(session_token)<>64
       OR session_token !~ '^[0-9A-Fa-f]{64}$' THEN
        RAISE EXCEPTION 'catalog management is not authorized' USING ERRCODE='42501';
    END IF;
    SELECT active_session.tenant_id,active_session.user_id,active_session.expires_at
    INTO actor_tenant,actor_user,actor_expires_at
    FROM identity.session active_session
    WHERE active_session.token_hash=public.digest(session_token,'sha256')
      AND active_session.expires_at>clock_timestamp()
      AND active_session.revoked_at IS NULL
    FOR SHARE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'catalog management is not authorized' USING ERRCODE='42501';
    END IF;
    PERFORM FROM identity.platform_catalog_manager manager
    WHERE manager.tenant_id=actor_tenant AND manager.user_id=actor_user
    FOR SHARE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'catalog management is not authorized' USING ERRCODE='42501';
    END IF;
    IF actor_expires_at<=clock_timestamp() THEN
        RAISE EXCEPTION 'catalog management is not authorized' USING ERRCODE='42501';
    END IF;
    IF page_limit IS NULL OR page_limit NOT BETWEEN 1 AND 100 THEN
        RAISE EXCEPTION 'page limit must be 1 to 100' USING ERRCODE='22023';
    END IF;
    RETURN QUERY
    SELECT program.program_id,program.name,program.listed,program.public_id
    FROM catalog.program program
    WHERE after_program_id IS NULL
       OR program.program_id COLLATE "C">after_program_id COLLATE "C"
    ORDER BY program.program_id COLLATE "C"
    LIMIT page_limit;
END
$function$;

CREATE FUNCTION catalog.admin_create_program(
    session_token text,program_code text,program_name text
)
RETURNS text
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    actor_tenant uuid;
    actor_user uuid;
    actor_expires_at timestamptz;
    actor_token_hash bytea;
    normalized_name text;
    existing_name text;
    created_code text;
BEGIN
    IF session_token IS NULL OR octet_length(session_token)<>64
       OR session_token !~ '^[0-9A-Fa-f]{64}$' THEN
        RETURN 'unauthenticated';
    END IF;
    actor_token_hash := public.digest(session_token,'sha256');
    SELECT active_session.tenant_id,active_session.user_id,active_session.expires_at
    INTO actor_tenant,actor_user,actor_expires_at
    FROM identity.session active_session
    WHERE active_session.token_hash=actor_token_hash
      AND active_session.expires_at>clock_timestamp()
      AND active_session.revoked_at IS NULL
    FOR UPDATE;
    IF NOT FOUND THEN RETURN 'unauthenticated'; END IF;

    PERFORM FROM identity.platform_catalog_manager manager
    WHERE manager.tenant_id=actor_tenant AND manager.user_id=actor_user
    FOR SHARE;
    IF NOT FOUND THEN RETURN 'forbidden'; END IF;
    IF actor_expires_at<=clock_timestamp() THEN RETURN 'unauthenticated'; END IF;

    -- Unicode space separators around a display name are insignificant.
    normalized_name := btrim(program_name,U&' \00A0\1680\2000\2001\2002\2003\2004\2005\2006\2007\2008\2009\200A\202F\205F\3000');
    IF program_code IS NULL OR length(program_code) NOT BETWEEN 3 AND 64
       OR program_code !~ '^[a-z0-9]+(-[a-z0-9]+)*$'
       OR normalized_name IS NULL OR length(normalized_name) NOT BETWEEN 1 AND 120
       OR normalized_name ~ U&'[[:cntrl:]\2028\2029]' THEN
        RETURN 'invalid';
    END IF;

    -- Supported writers for the same global code serialize without depending on
    -- a unique-index wait. The session and grant row locks above linearize a
    -- concurrent revocation before or after this mutation.
    PERFORM pg_catalog.pg_advisory_xact_lock(
        pg_catalog.hashtextextended(program_code,22)
    );

    INSERT INTO catalog.program(program_id,name,listed)
    VALUES(program_code,normalized_name,false)
    ON CONFLICT(program_id) DO NOTHING
    RETURNING program_id INTO created_code;
    -- An out-of-band catalog writer may have held the code while this session
    -- expired. Never leave our newly inserted row behind in that case.
    IF actor_expires_at<=clock_timestamp() THEN
        IF created_code IS NOT NULL THEN
            DELETE FROM catalog.program program WHERE program.program_id=created_code;
        END IF;
        RETURN 'unauthenticated';
    END IF;
    IF created_code IS NOT NULL THEN
        INSERT INTO catalog.program_creation_audit(
            program_id,program_name,actor_tenant_id,actor_user_id
        ) VALUES (
            created_code,normalized_name,actor_tenant,actor_user
        );
        RETURN 'created';
    END IF;

    SELECT program.name INTO existing_name
    FROM catalog.program program WHERE program.program_id=program_code;
    IF existing_name=normalized_name THEN RETURN 'replayed'; END IF;
    RETURN 'conflict';
END
$function$;

REVOKE ALL ON identity.platform_catalog_manager,
    catalog.program_creation_audit FROM PUBLIC;
REVOKE ALL ON catalog.public_program FROM PUBLIC;
REVOKE ALL ON FUNCTION catalog.reject_program_creation_audit_mutation(),
    catalog.can_manage_programs(text),
    catalog.admin_programs(text,text,integer),
    catalog.admin_create_program(text,text,text)
FROM PUBLIC;

COMMIT;
