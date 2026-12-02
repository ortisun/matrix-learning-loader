-- Local development roles. Not least privilege: both roles receive every
-- application privilege so the server, workers and catalog CLI share one
-- login. They are not superusers, so row-level security still applies.
-- Never use this file outside a local development database.
SELECT format('CREATE ROLE %I LOGIN PASSWORD %L', role, :'pw')
FROM unnest(ARRAY['matrix_dev_app','matrix_dev_reviewer']) AS role
WHERE NOT EXISTS (SELECT FROM pg_roles WHERE rolname=role)
\gexec

-- The password in .state is authoritative: reapply it so a lost or
-- regenerated state directory still matches the kept database volume.
SELECT format('ALTER ROLE %I PASSWORD %L', role, :'pw')
FROM unnest(ARRAY['matrix_dev_app','matrix_dev_reviewer']) AS role
\gexec

SELECT format('GRANT USAGE ON SCHEMA %1$I TO matrix_dev_app,matrix_dev_reviewer;
GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA %1$I TO matrix_dev_app,matrix_dev_reviewer;
GRANT SELECT,INSERT,UPDATE,DELETE ON ALL TABLES IN SCHEMA %1$I TO matrix_dev_app,matrix_dev_reviewer;
GRANT USAGE,SELECT ON ALL SEQUENCES IN SCHEMA %1$I TO matrix_dev_app,matrix_dev_reviewer;', nspname)
FROM pg_namespace
WHERE nspname NOT LIKE 'pg\_%' AND nspname NOT IN ('information_schema','cron')
\gexec
