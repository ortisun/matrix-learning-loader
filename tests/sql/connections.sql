BEGIN;
-- Learner connections (ADR 0029): item ids by pattern, one row per pair in
-- id order, rows only their author sees, and a sources read that needs a
-- valid session.
DO $test$
DECLARE owner record; other record;
BEGIN
 ASSERT has_table_privilege('web_test','workspace.connection','SELECT,INSERT,DELETE')
    AND NOT has_table_privilege('web_test','workspace.connection','UPDATE');
 ASSERT has_function_privilege('web_test','workspace.connection_sources(text,text)','EXECUTE');
 ASSERT NOT has_function_privilege('public','workspace.connection_sources(text,text)','EXECUTE');
 SELECT tenant_id,user_id INTO owner FROM identity.membership LIMIT 1;
 SELECT tenant_id,user_id INTO other FROM identity.membership
  WHERE (tenant_id,user_id)<>(owner.tenant_id,owner.user_id) LIMIT 1;
 INSERT INTO workspace.connection(tenant_id,author_id,source,target)
 VALUES(owner.tenant_id,owner.user_id,'l:aws/security-groups','l:cka/networkpolicy');
 BEGIN
  INSERT INTO workspace.connection(tenant_id,author_id,source,target)
  VALUES(owner.tenant_id,owner.user_id,'l:cka/networkpolicy','l:aws/security-groups');
  RAISE EXCEPTION 'a pair out of id order accepted';
 EXCEPTION WHEN check_violation THEN NULL;
 END;
 BEGIN
  INSERT INTO workspace.connection(tenant_id,author_id,source,target)
  VALUES(owner.tenant_id,owner.user_id,'l:cka/a','x:../etc');
  RAISE EXCEPTION 'an unknown item id accepted';
 EXCEPTION WHEN check_violation THEN NULL;
 END;
 BEGIN
  INSERT INTO workspace.connection(tenant_id,author_id,source,target)
  VALUES(owner.tenant_id,owner.user_id,'l:aws/security-groups','l:cka/networkpolicy');
  RAISE EXCEPTION 'a repeated pair accepted';
 EXCEPTION WHEN unique_violation THEN NULL;
 END;
 ASSERT workspace.connection_sources(repeat('0',64),'pt-BR')->>'status'='unavailable',
  'an unknown session reads nothing';
 ASSERT workspace.connection_sources(NULL,'pt-BR')->>'status'='unavailable';
 PERFORM set_config('test.connection_owner_tenant',owner.tenant_id::text,true);
 PERFORM set_config('test.connection_owner',owner.user_id::text,true);
 PERFORM set_config('test.connection_other_tenant',other.tenant_id::text,true);
 PERFORM set_config('test.connection_other',other.user_id::text,true);
END $test$;

SET LOCAL ROLE web_test;
DO $test$
BEGIN
 PERFORM set_config('learning.tenant',current_setting('test.connection_other_tenant'),true);
 PERFORM set_config('learning.user',current_setting('test.connection_other'),true);
 ASSERT NOT EXISTS(SELECT FROM workspace.connection),'another learner does not see the connection';
 INSERT INTO workspace.connection(source,target) VALUES('l:cka/services','n:00000000-0000-4000-8000-000000000001');
 ASSERT (SELECT author_id FROM workspace.connection)=current_setting('test.connection_other')::uuid,
  'a connection belongs to the learner who made it';
 PERFORM set_config('learning.tenant',current_setting('test.connection_owner_tenant'),true);
 PERFORM set_config('learning.user',current_setting('test.connection_owner'),true);
 ASSERT (SELECT count(*) FROM workspace.connection)=1;
 DELETE FROM workspace.connection WHERE source='l:aws/security-groups';
 ASSERT NOT EXISTS(SELECT FROM workspace.connection),'the author removes a connection';
END $test$;
RESET ROLE;
SELECT set_config('test.owner_token',:'owner_token',true);
DO $test$
DECLARE sources jsonb;
BEGIN
 sources:=workspace.connection_sources(current_setting('test.owner_token'),'pt-BR');
 ASSERT sources->>'status'='ok', sources::text;
 -- The read scoped the transaction to the session's learner.
 INSERT INTO workspace.connection(source,target) VALUES('l:cks/a','l:cks/b');
 sources:=workspace.connection_sources(current_setting('test.owner_token'),'pt-BR');
 ASSERT sources->'connections' @> '[["l:cks/a","l:cks/b"]]'::jsonb, 'the learner''s connections are read back';
 ASSERT jsonb_typeof(sources->'lessons')='array' AND jsonb_typeof(sources->'notes')='array'
    AND jsonb_typeof(sources->'highlights')='array' AND jsonb_typeof(sources->'mistakes')='array'
    AND jsonb_typeof(sources->'drawings')='array' AND jsonb_typeof(sources->'note_links')='array' AND jsonb_typeof(sources->'programs')='object';
 ASSERT workspace.connection_sources(current_setting('test.owner_token'),'fr-FR')->>'status'='unavailable';
END $test$;
ROLLBACK;
