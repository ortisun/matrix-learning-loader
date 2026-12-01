CREATE SCHEMA identity;
CREATE TABLE identity.membership (
    tenant_id uuid NOT NULL,
    user_id uuid NOT NULL,
    PRIMARY KEY (tenant_id, user_id)
);
CREATE TABLE identity.session (
    token_hash bytea PRIMARY KEY CHECK (octet_length(token_hash) = 32),
    tenant_id uuid NOT NULL,
    user_id uuid NOT NULL,
    expires_at timestamptz NOT NULL,
    revoked_at timestamptz,
    FOREIGN KEY (tenant_id, user_id) REFERENCES identity.membership ON DELETE CASCADE
);

-- Only the migration owner can read token hashes. Runtime callers see their own scope.
CREATE FUNCTION identity.resolve_session(token text)
RETURNS TABLE (tenant_id uuid, user_id uuid)
LANGUAGE sql STABLE STRICT SECURITY DEFINER
SET search_path = pg_catalog
AS $$
    SELECT s.tenant_id, s.user_id
    FROM identity.session AS s
    WHERE s.token_hash = public.digest(token, 'sha256')
      AND s.expires_at > now() AND s.revoked_at IS NULL
$$;
REVOKE ALL ON FUNCTION identity.resolve_session(text) FROM PUBLIC;
