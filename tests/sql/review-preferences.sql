\set ON_ERROR_STOP on
-- A learner's review techniques are private, limited to the offered
-- retentions, and the Pomodoro pause cannot precede its start.
BEGIN;
SELECT set_config('test.rp_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.rp_other', :'other_token', true) AS other_token \gset

DO $test$
DECLARE owner record; other record; rejected boolean;
BEGIN
 SELECT tenant_id,user_id INTO owner FROM identity.session
 WHERE token_hash=public.digest(current_setting('test.rp_owner'),'sha256');
 SELECT tenant_id,user_id INTO other FROM identity.session
 WHERE token_hash=public.digest(current_setting('test.rp_other'),'sha256');
 DELETE FROM memory.review_preference;

 SET LOCAL ROLE web_test;
 PERFORM set_config('learning.tenant',owner.tenant_id::text,true);
 PERFORM set_config('learning.user',owner.user_id::text,true);
 INSERT INTO memory.review_preference(desired_retention,interleave,elaboration) VALUES(95,false,true);
 rejected:=false;
 BEGIN
  UPDATE memory.review_preference SET desired_retention=80;
 EXCEPTION WHEN check_violation THEN rejected:=true;
 END;
 ASSERT rejected, 'only 85, 90 or 95 percent retention is allowed';
 rejected:=false;
 BEGIN
  UPDATE memory.review_preference SET pomodoro_started_at=NULL,pomodoro_paused_at=now();
 EXCEPTION WHEN check_violation THEN rejected:=true;
 END;
 ASSERT rejected, 'a paused clock must have started';

 PERFORM set_config('learning.tenant',other.tenant_id::text,true);
 PERFORM set_config('learning.user',other.user_id::text,true);
 ASSERT NOT EXISTS(SELECT FROM memory.review_preference), 'preferences are private';
 UPDATE memory.review_preference SET desired_retention=85;
 RESET ROLE;
 ASSERT (SELECT desired_retention FROM memory.review_preference
  WHERE (tenant_id,learner_id)=(owner.tenant_id,owner.user_id))=95,
  'another learner cannot change them';
 ASSERT NOT has_table_privilege('web_test','memory.review_preference','DELETE');
END $test$;
ROLLBACK;
