\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.hd_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.hd_other', :'other_token', true) AS other_token \gset

-- The owner studied two CKS lessons: 95 s today and yesterday on one, 30 s on
-- another five days ago, and 70 s on the first lesson ten days ago.
DO $test$
DECLARE owner record;
BEGIN
 ASSERT has_function_privilege('web_test','workspace.home_dashboard(text,text)','EXECUTE');
 ASSERT NOT has_function_privilege('public','workspace.home_dashboard(text,text)','EXECUTE');
 ASSERT NOT has_function_privilege('web_test','workspace.home_programs(uuid,uuid)','EXECUTE');
 INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls)
 VALUES('cks','1.37','setup-1','qa-home-a',1,'en-US','Home A','Body',ARRAY['https://kubernetes.io/docs/']),
       ('cks','1.37','runtime-1','qa-home-b',1,'en-US','Home B','Body',ARRAY['https://kubernetes.io/docs/']);
 INSERT INTO content.approval(program_id,curriculum_version,lesson_id,locale,revision,rationale)
 SELECT 'cks','1.37',lesson,'en-US',1,'Home fixture' FROM unnest(ARRAY['qa-home-a','qa-home-b']) AS lesson;
 SELECT s.tenant_id,s.user_id INTO owner FROM identity.session s
 WHERE s.token_hash=public.digest(current_setting('test.hd_owner'),'sha256');
 DELETE FROM workspace.study_time WHERE (tenant_id,learner_id)=(owner.tenant_id,owner.user_id);
 -- Without a study plan, the most recently studied program is the focus.
 DELETE FROM study_planner.preference WHERE (tenant_id,learner_id)=(owner.tenant_id,owner.user_id);
 INSERT INTO workspace.study_time(tenant_id,learner_id,program_id,curriculum_version,lesson_id,objective_id,study_day,seconds,last_beat_at)
 VALUES (owner.tenant_id,owner.user_id,'cks','1.37','qa-home-a','setup-1',current_date,95,now()-interval '1 minute'),
        (owner.tenant_id,owner.user_id,'cks','1.37','qa-home-a','setup-1',current_date-1,95,now()-interval '1 day'),
        (owner.tenant_id,owner.user_id,'cks','1.37','qa-home-b','runtime-1',current_date-5,30,now()-interval '5 days'),
        (owner.tenant_id,owner.user_id,'cks','1.37','qa-home-a','setup-1',current_date-10,70,now()-interval '10 days'),
        (owner.tenant_id,owner.user_id,'cks','1.37','qa-home-a','setup-1',current_date-11,70,now()-interval '11 days'),
        (owner.tenant_id,owner.user_id,'cks','1.37','qa-home-a','setup-1',current_date-12,70,now()-interval '12 days');
END $test$;

SET LOCAL ROLE web_test;
DO $test$
DECLARE home jsonb; other jsonb; track jsonb; setup jsonb;
BEGIN
 home:=workspace.home_dashboard(current_setting('test.hd_owner'),'en-US');
 ASSERT home->>'status'='ok';
 ASSERT (home->'study'->>'today')::int=95,'today counts only today';
 ASSERT (home->'study'->>'last_30')::int=95+95+30+70*3,'thirty-day total';
 ASSERT (home->'study'->>'streak')::int=2,'today and yesterday form the current streak';
 ASSERT (home->'study'->>'best_streak')::int=3,'a 30-second day breaks nothing but does not count';
 ASSERT (home->'study'->>'active_days')::int=5;
 ASSERT jsonb_array_length(home->'study'->'days')=6,'every day with study time is listed';
 track:=home->'tracks'->0;
 ASSERT track->>'name'<>'' AND (track->>'focus')::boolean,'the studied program is the focus';
 ASSERT (track->>'started')::int=1,'only lessons with a minute of study count as started';
 ASSERT track->'last'->>'title'='Home A','the last lesson opened is suggested';
 ASSERT home->'resume'->>'title'='Home A' AND (home->'resume'->>'seconds')::int=400;
 setup:=(SELECT d FROM jsonb_array_elements(home->'domains') AS x(d) WHERE d->>'id'='setup');
 ASSERT setup->>'title'='Cluster Setup' AND (setup->>'weight')::int=15 AND (setup->>'started')::int>=1;
 ASSERT workspace.home_dashboard(current_setting('test.hd_owner'),'fr-FR')->>'status'='invalid';
 ASSERT workspace.home_dashboard('short','en-US')->>'status'='unauthenticated';

 other:=workspace.home_dashboard(current_setting('test.hd_other'),'en-US');
 ASSERT NOT EXISTS (SELECT FROM jsonb_array_elements(other->'tracks') AS t(x) WHERE x->'last'->>'title'='Home A'),
  'another learner sees nothing of the owner';
 ASSERT other->'resume' IS NULL OR other->'resume'='null'::jsonb OR other->'resume'->>'title'<>'Home A';
END $test$;
RESET ROLE;
ROLLBACK;
