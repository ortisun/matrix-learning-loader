-- Local development identities and the dev-only login function. This schema
-- is created by infrastructure/dev/up.sh, never by an application migration.
CREATE SCHEMA IF NOT EXISTS dev;

CREATE TABLE IF NOT EXISTS dev.persona (
    name text PRIMARY KEY,
    label text NOT NULL,
    tenant_id uuid NOT NULL,
    user_id uuid NOT NULL UNIQUE
);

INSERT INTO dev.persona(name,label,tenant_id,user_id) VALUES
    ('aluno','Ana · aluna','00000000-0000-4000-8000-00000000d001','00000000-0000-4000-8000-00000000a001'),
    ('gestor','Gabriel · gestor de catálogo (também aluno)','00000000-0000-4000-8000-00000000d001','00000000-0000-4000-8000-00000000a002'),
    ('revisor','Rita · revisora de conteúdo','00000000-0000-4000-8000-00000000d001','00000000-0000-4000-8000-00000000a003')
ON CONFLICT (name) DO NOTHING;

INSERT INTO identity.membership(tenant_id,user_id)
SELECT tenant_id,user_id FROM dev.persona ON CONFLICT DO NOTHING;
INSERT INTO identity.platform_catalog_manager(tenant_id,user_id)
SELECT tenant_id,user_id FROM dev.persona WHERE name='gestor' ON CONFLICT DO NOTHING;
INSERT INTO identity.platform_content_reviewer(tenant_id,user_id)
SELECT tenant_id,user_id FROM dev.persona WHERE name='revisor' ON CONFLICT DO NOTHING;

CREATE OR REPLACE FUNCTION dev.personas()
RETURNS TABLE(name text,label text)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
    SELECT persona.name,persona.label FROM dev.persona AS persona ORDER BY persona.name
$f$;

-- Returns a fresh 64-hex session token for the persona, valid for 12 hours.
CREATE OR REPLACE FUNCTION dev.issue_session(requested text)
RETURNS text
LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE chosen dev.persona%ROWTYPE; token text;
BEGIN
    SELECT * INTO chosen FROM dev.persona WHERE name=requested;
    IF NOT FOUND THEN RETURN NULL; END IF;
    token:=encode(public.gen_random_bytes(32),'hex');
    INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at)
    VALUES(public.digest(token,'sha256'),chosen.tenant_id,chosen.user_id,now()+interval '12 hours');
    RETURN token;
END
$f$;

REVOKE ALL ON FUNCTION dev.personas(),dev.issue_session(text) FROM PUBLIC;
GRANT USAGE ON SCHEMA dev TO matrix_dev_app;
GRANT EXECUTE ON FUNCTION dev.personas(),dev.issue_session(text) TO matrix_dev_app;
