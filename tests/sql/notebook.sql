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
ROLLBACK;
