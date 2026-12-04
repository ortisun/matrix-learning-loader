\set ON_ERROR_STOP on
-- ADR 0020: tracks are private learner goals with replay-safe saves.
BEGIN;
SELECT set_config('test.track_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.track_other', :'other_token', true) AS other_token \gset

DO $test$
DECLARE
 owner text:=current_setting('test.track_owner');
 other text:=current_setting('test.track_other');
 program uuid;
 request uuid:=gen_random_uuid();
 listing jsonb;
BEGIN
 ASSERT has_function_privilege('web_test','workspace.save_track(text,uuid,uuid,text,date,integer)','EXECUTE');
 ASSERT NOT has_table_privilege('web_test','workspace.learner_track','SELECT');
 SELECT public_id INTO STRICT program FROM catalog.program WHERE program_id='cks';
 SET LOCAL ROLE web_test;
 ASSERT workspace.save_track(owner,request,program,'1.37',current_date+23,8)='created';
 ASSERT workspace.save_track(owner,request,program,'1.37',current_date+23,8)='replayed';
 ASSERT workspace.save_track(owner,gen_random_uuid(),program,'1.37',current_date+23,10)='updated',
  'one active track per program and version';
 ASSERT workspace.save_track(owner,gen_random_uuid(),program,'1.37',NULL,0)='invalid';
 ASSERT workspace.save_track(owner,gen_random_uuid(),program,'no-such-version',NULL,NULL)='not_found';
 ASSERT workspace.save_track(other,request,program,'1.37',NULL,NULL)='conflict',
  'another learner cannot reuse a track id';

 listing:=workspace.learner_tracks(owner,'en-US');
 ASSERT listing->>'status'='ok' AND jsonb_array_length(listing->'tracks')=1;
 ASSERT (listing->'tracks'->0->>'days_left')::integer=23
  AND (listing->'tracks'->0->>'weekly_hours')::integer=10
  AND listing->'tracks'->0->>'program'=program::text;
 ASSERT (listing->'tracks'->0->>'lessons')::integer>=(listing->'tracks'->0->>'completed')::integer;
 ASSERT EXISTS(SELECT FROM jsonb_array_elements(listing->'programs') AS choice(value)
  WHERE value->>'program'=program::text AND value->>'version'='1.37');
 ASSERT jsonb_array_length(workspace.learner_tracks(other,'en-US')->'tracks')=0,
  'tracks are private';
 ASSERT workspace.archive_track(other,request)='not_found';
 ASSERT workspace.archive_track(owner,request)='archived';
 ASSERT jsonb_array_length(workspace.learner_tracks(owner,'en-US')->'tracks')=0;
 ASSERT workspace.save_track(owner,gen_random_uuid(),program,'1.37',NULL,NULL)='created',
  'an archived goal can be taken up again';
 RESET ROLE;
END
$test$;
ROLLBACK;
