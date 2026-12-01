BEGIN;

-- The browser shows a learner's recent MCP grants for the exact membership so
-- they can be recognized and revoked. Token material is never returned.
CREATE FUNCTION agent_tools.list_mcp_lesson_grants(session_token text)
RETURNS TABLE(grant_id uuid,program_uuid uuid,program_name text,locale text,
 issued_at timestamptz,expires_at timestamptz,revoked_at timestamptz,active boolean)
LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,false);
 IF authority.status<>'authorized' THEN
  RAISE EXCEPTION 'MCP grant listing is not authorized' USING ERRCODE='42501';
 END IF;
 RETURN QUERY
 SELECT issued.grant_id,issued.program_uuid,program.name,issued.locale,issued.issued_at,
  issued.expires_at,issued.revoked_at,
  issued.revoked_at IS NULL AND issued.expires_at>clock_timestamp()
 FROM agent_tools.mcp_lesson_grant AS issued
 JOIN catalog.program AS program ON program.program_id=issued.program_id
 WHERE (issued.tenant_id,issued.learner_id)=(authority.tenant_id,authority.learner_id)
  AND issued.issued_at>clock_timestamp()-interval '7 days'
 ORDER BY issued.issued_at DESC,issued.grant_id
 LIMIT 50;
 IF authority.expires_at<=clock_timestamp() THEN
  RAISE EXCEPTION 'MCP grant listing is not authorized' USING ERRCODE='42501';
 END IF;
END
$function$;

REVOKE ALL ON FUNCTION agent_tools.list_mcp_lesson_grants(text) FROM PUBLIC;

COMMIT;
