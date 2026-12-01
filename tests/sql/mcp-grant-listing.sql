\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.mgl_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.mgl_other', :'other_token', true) AS other_token \gset

DO $test$ BEGIN
 ASSERT has_function_privilege('web_test','agent_tools.list_mcp_lesson_grants(text)','EXECUTE');
 ASSERT has_function_privilege('web_test','agent_tools.consent_mcp_lessons(text,uuid,text)','EXECUTE');
 ASSERT has_function_privilege('web_test','agent_tools.revoke_mcp_lessons(text,uuid)','EXECUTE');
 ASSERT NOT has_function_privilege('web_test','agent_tools.read_mcp_lesson(text,uuid)','EXECUTE'),
  'the browser role must not read lessons with an MCP grant';
 ASSERT NOT has_table_privilege('web_test','agent_tools.mcp_lesson_grant','SELECT');
END $test$;

SET LOCAL ROLE web_test;
DO $test$
DECLARE
 owner text:=current_setting('test.mgl_owner'); other text:=current_setting('test.mgl_other');
 program uuid:=(SELECT public_id FROM catalog.public_program WHERE program_id='cks');
 issued jsonb; listed record;
BEGIN
 issued:=agent_tools.consent_mcp_lessons(owner,program,'pt-BR');
 ASSERT issued->>'status'='created' AND length(issued->>'token')=64;
 SELECT * INTO STRICT listed FROM agent_tools.list_mcp_lesson_grants(owner)
 WHERE grant_id=(issued->>'grant_id')::uuid;
 ASSERT listed.active AND listed.revoked_at IS NULL AND listed.locale='pt-BR'
  AND listed.program_uuid=program AND listed.expires_at<=listed.issued_at+interval '15 minutes';
 ASSERT NOT EXISTS(SELECT FROM agent_tools.list_mcp_lesson_grants(other)
  WHERE grant_id=(issued->>'grant_id')::uuid),'another learner saw the grant';
 ASSERT agent_tools.revoke_mcp_lessons(other,(issued->>'grant_id')::uuid)='not_found';
 ASSERT agent_tools.revoke_mcp_lessons(owner,(issued->>'grant_id')::uuid)='revoked';
 SELECT * INTO STRICT listed FROM agent_tools.list_mcp_lesson_grants(owner)
 WHERE grant_id=(issued->>'grant_id')::uuid;
 ASSERT NOT listed.active AND listed.revoked_at IS NOT NULL;
 ASSERT (SELECT to_jsonb(row_to_json(x))::text NOT LIKE '%'||(issued->>'token')||'%'
  FROM agent_tools.list_mcp_lesson_grants(owner) x LIMIT 1),'the listing exposed token material';
 BEGIN
  PERFORM agent_tools.list_mcp_lesson_grants('short');
  RAISE EXCEPTION 'unauthenticated listing succeeded' USING ERRCODE='P0189';
 EXCEPTION WHEN insufficient_privilege THEN NULL; END;
END $test$;
RESET ROLE;

ROLLBACK;
