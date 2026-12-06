\set ON_ERROR_STOP on
BEGIN;
-- Standalone notes: tags and titles are validated and the update time moves.
DO $test$
DECLARE owner record; before timestamptz; after timestamptz; fixture uuid:=gen_random_uuid();
BEGIN
 ASSERT has_column_privilege('web_test','workspace.note','tags','INSERT')
    AND has_column_privilege('web_test','workspace.note','title','UPDATE');
 SELECT tenant_id,user_id INTO owner FROM identity.membership LIMIT 1;
 INSERT INTO workspace.note(note_id,tenant_id,author_id,title,body,tags)
 VALUES(fixture,owner.tenant_id,owner.user_id,'Control plane','Only the apiserver talks to etcd.',ARRAY['etcd','control-plane']);
 SELECT updated_at INTO before FROM workspace.note WHERE note_id=fixture;
 PERFORM pg_sleep(0.01);
 UPDATE workspace.note SET body='Changed' WHERE note_id=fixture;
 SELECT updated_at INTO after FROM workspace.note WHERE note_id=fixture;
 ASSERT after>before,'edits move the update time';
 ASSERT (SELECT revision FROM workspace.note WHERE note_id=fixture)=2,'body edits are archived as revisions';
 ASSERT workspace.valid_note_tags(ARRAY['ok','also-ok']);
 ASSERT NOT workspace.valid_note_tags(ARRAY['Bad']);
 ASSERT NOT workspace.valid_note_tags(ARRAY['-bad']);
 ASSERT NOT workspace.valid_note_tags(ARRAY['a b']);
 ASSERT NOT workspace.valid_note_tags(array_fill('x'::text, ARRAY[13]));
 BEGIN
  UPDATE workspace.note SET title=' padded ' WHERE note_id=fixture;
  RAISE EXCEPTION 'untrimmed title accepted';
 EXCEPTION WHEN check_violation THEN NULL;
 END;
 BEGIN
  UPDATE workspace.note SET tags=ARRAY['Bad'] WHERE note_id=fixture;
  RAISE EXCEPTION 'invalid tag accepted';
 EXCEPTION WHEN check_violation THEN NULL;
 END;
END $test$;

-- Notebook drawings (ADR 0028): a title rule, revisions that belong to their
-- drawing, an update time that moves, and rows only their author sees.
DO $test$
DECLARE owner record; other record; fixture uuid:=gen_random_uuid(); before timestamptz;
BEGIN
 ASSERT has_table_privilege('web_test','workspace.drawing','SELECT,INSERT')
    AND has_column_privilege('web_test','workspace.drawing','title','UPDATE')
    AND NOT has_column_privilege('web_test','workspace.drawing','provider','UPDATE')
    AND has_table_privilege('web_test','workspace.drawing_revision','SELECT,INSERT')
    AND NOT has_table_privilege('web_test','workspace.drawing_revision','UPDATE');
 SELECT tenant_id,user_id INTO owner FROM identity.membership LIMIT 1;
 SELECT tenant_id,user_id INTO other FROM identity.membership
  WHERE (tenant_id,user_id)<>(owner.tenant_id,owner.user_id) LIMIT 1;
 INSERT INTO workspace.drawing(tenant_id,author_id,drawing_id,provider,title)
 VALUES(owner.tenant_id,owner.user_id,fixture,'excalidraw','Control plane');
 INSERT INTO workspace.drawing_revision(tenant_id,author_id,drawing_id,revision,document)
 VALUES(owner.tenant_id,owner.user_id,fixture,1,'{"type":"excalidraw"}');
 SELECT updated_at INTO before FROM workspace.drawing WHERE drawing_id=fixture;
 PERFORM pg_sleep(0.01);
 UPDATE workspace.drawing SET title='Control plane v2' WHERE drawing_id=fixture;
 ASSERT (SELECT updated_at FROM workspace.drawing WHERE drawing_id=fixture)>before,'edits move the update time';
 BEGIN
  INSERT INTO workspace.drawing(tenant_id,author_id,drawing_id,provider)
  VALUES(owner.tenant_id,owner.user_id,gen_random_uuid(),'svg');
  RAISE EXCEPTION 'unknown provider accepted';
 EXCEPTION WHEN check_violation THEN NULL;
 END;
 BEGIN
  UPDATE workspace.drawing SET title=' padded ' WHERE drawing_id=fixture;
  RAISE EXCEPTION 'untrimmed title accepted';
 EXCEPTION WHEN check_violation THEN NULL;
 END;
 BEGIN
  INSERT INTO workspace.drawing_revision(tenant_id,author_id,drawing_id,revision,document)
  VALUES(other.tenant_id,other.user_id,fixture,1,'{}');
  RAISE EXCEPTION 'a revision of another learner''s drawing accepted';
 EXCEPTION WHEN foreign_key_violation THEN NULL;
 END;
 PERFORM set_config('test.drawing',fixture::text,true);
 PERFORM set_config('test.drawing_owner_tenant',owner.tenant_id::text,true);
 PERFORM set_config('test.drawing_owner',owner.user_id::text,true);
 PERFORM set_config('test.drawing_other_tenant',other.tenant_id::text,true);
 PERFORM set_config('test.drawing_other',other.user_id::text,true);
END $test$;

SET LOCAL ROLE web_test;
DO $test$
DECLARE fixture uuid:=current_setting('test.drawing')::uuid; mine uuid:=gen_random_uuid();
BEGIN
 PERFORM set_config('learning.tenant',current_setting('test.drawing_other_tenant'),true);
 PERFORM set_config('learning.user',current_setting('test.drawing_other'),true);
 ASSERT NOT EXISTS(SELECT FROM workspace.drawing WHERE drawing_id=fixture),'another learner does not see the drawing';
 ASSERT NOT EXISTS(SELECT FROM workspace.drawing_revision WHERE drawing_id=fixture);
 INSERT INTO workspace.drawing(drawing_id,provider) VALUES(mine,'drawio');
 INSERT INTO workspace.drawing_revision(drawing_id,revision,document) VALUES(mine,1,'<mxGraphModel/>');
 INSERT INTO workspace.drawing(drawing_id,provider) VALUES(gen_random_uuid(),'bpmn');
 BEGIN
  INSERT INTO workspace.drawing(drawing_id,provider) VALUES(gen_random_uuid(),'visio');
  RAISE EXCEPTION 'an unknown provider was accepted';
 EXCEPTION WHEN check_violation THEN NULL;
 END;
 ASSERT (SELECT author_id FROM workspace.drawing WHERE drawing_id=mine)=current_setting('test.drawing_other')::uuid,
  'a drawing belongs to the learner who saved it';
 PERFORM set_config('learning.tenant',current_setting('test.drawing_owner_tenant'),true);
 PERFORM set_config('learning.user',current_setting('test.drawing_owner'),true);
 ASSERT (SELECT title FROM workspace.drawing WHERE drawing_id=fixture)='Control plane v2';
 ASSERT NOT EXISTS(SELECT FROM workspace.drawing WHERE drawing_id=mine);
END $test$;
RESET ROLE;
DO $test$
BEGIN
 DELETE FROM workspace.drawing WHERE drawing_id=current_setting('test.drawing')::uuid;
 ASSERT NOT EXISTS(SELECT FROM workspace.drawing_revision WHERE drawing_id=current_setting('test.drawing')::uuid),
  'revisions go with their drawing';
END $test$;
ROLLBACK;
