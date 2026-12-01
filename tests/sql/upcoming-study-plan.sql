\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.upcoming_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.upcoming_other', :'other_token', true) AS other_token \gset
SELECT set_config('test.upcoming_other_tenant', :'other_tenant_token', true) AS other_tenant_token \gset

DO $test$
DECLARE
 owner_token text:=current_setting('test.upcoming_owner');
 other_token text:=current_setting('test.upcoming_other');
 other_tenant_token text:=current_setting('test.upcoming_other_tenant');
 owner_scope record;other_scope record;other_tenant_scope record;
 program_uuid uuid;reader_edition uuid;other_edition uuid;
 objective_a text;objective_b text;today_objective text;requested_zone text:='America/New_York';
 zone_today date;tomorrow date;target_day date;day_after_target date;
 week integer[]:=ARRAY[10,10,10,10,10,10,10];
 overdue_card uuid:=gen_random_uuid();future_card uuid:=gen_random_uuid();late_card uuid:=gen_random_uuid();
 foreign_card uuid:=gen_random_uuid();other_membership_card uuid:=gen_random_uuid();
 other_version_card uuid:=gen_random_uuid();legacy_plan uuid:=gen_random_uuid();local_plan uuid:=gen_random_uuid();
 strict_attempt uuid;report jsonb;repeat_report jsonb;activities jsonb;days jsonb;
BEGIN
 SELECT * INTO STRICT owner_scope FROM identity.resolve_session(owner_token);
 SELECT * INTO STRICT other_scope FROM identity.resolve_session(other_token);
 SELECT * INTO STRICT other_tenant_scope FROM identity.resolve_session(other_tenant_token);
 ASSERT owner_scope.user_id=other_tenant_scope.user_id
  AND owner_scope.tenant_id<>other_tenant_scope.tenant_id;
 SELECT public_id INTO STRICT program_uuid FROM catalog.program WHERE program_id='cks';
 SELECT edition_id INTO STRICT reader_edition FROM content.published_lesson
 WHERE program_id='cks' AND curriculum_version='1.37'
  AND lesson_id='qa-reader' AND locale='pt-BR';
 SELECT objective_id INTO STRICT objective_a FROM curriculum.objective
 WHERE program_id='cks' AND version='1.37' AND objective_id<>'cluster-hardening-1'
 ORDER BY objective_id COLLATE "C" LIMIT 1;
 SELECT objective_id INTO STRICT objective_b FROM curriculum.objective
 WHERE program_id='cks' AND version='1.37'
  AND objective_id NOT IN ('cluster-hardening-1',objective_a)
 ORDER BY objective_id COLLATE "C" LIMIT 1;

 INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,
  title,body,source_urls)
 VALUES('cks','1.37',objective_a,'forecast-a',1,'pt-BR',
  'Atividade futura A','Corpo A',ARRAY['https://example.test/a']);
 INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,
  title,body,source_urls)
 VALUES('cks','1.37',objective_b,'forecast-b',1,'pt-BR',
  'Atividade futura B','Corpo B',ARRAY['https://example.test/b']);
 INSERT INTO content.approval(program_id,curriculum_version,lesson_id,locale,revision,rationale)
 VALUES ('cks','1.37','forecast-a','pt-BR',1,'Forecast fixture'),
        ('cks','1.37','forecast-b','pt-BR',1,'Forecast fixture');

 INSERT INTO curriculum.inventory(program_id,version,document)
 SELECT program_id,'forecast-other-version',jsonb_set(document,'{version}','"forecast-other-version"')
 FROM curriculum.inventory WHERE program_id='cks' AND version='1.37';
 INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,
  title,body,source_urls)
 VALUES('cks','forecast-other-version','cluster-hardening-1','forecast-other',1,'pt-BR',
  'Outra versão','Corpo',ARRAY['https://example.test/other'])
 RETURNING edition_id INTO other_edition;

 zone_today:=(clock_timestamp() AT TIME ZONE requested_zone)::date;
 tomorrow:=zone_today+1;target_day:=zone_today+2;day_after_target:=zone_today+3;
 week[extract(isodow FROM tomorrow)::integer]:=0;
 week[extract(isodow FROM target_day)::integer]:=20;

 INSERT INTO memory.card(id,tenant_id,learner_id,edition_id,question,answer,target,created_at)
 VALUES
  (overdue_card,owner_scope.tenant_id,owner_scope.user_id,reader_edition,
   'Owner overdue','Answer',0.90,clock_timestamp()-interval '10 days'),
  (future_card,owner_scope.tenant_id,owner_scope.user_id,reader_edition,
   'Owner exact future','Answer',0.90,clock_timestamp()-interval '9 days'),
  (late_card,owner_scope.tenant_id,owner_scope.user_id,reader_edition,
   'Owner after target','Answer',0.90,clock_timestamp()-interval '8 days'),
  (foreign_card,other_scope.tenant_id,other_scope.user_id,reader_edition,
   'Foreign learner','Foreign answer',0.90,clock_timestamp()-interval '20 days'),
  (other_membership_card,other_tenant_scope.tenant_id,other_tenant_scope.user_id,reader_edition,
   'Other membership','Other answer',0.90,clock_timestamp()-interval '20 days'),
  (other_version_card,owner_scope.tenant_id,owner_scope.user_id,other_edition,
   'Other curriculum','Other answer',0.90,clock_timestamp()-interval '20 days');
 INSERT INTO memory.review(card_id,sequence,rating,reviewed_at,elapsed_days,target,stability,
  stability_fast,difficulty,interval_days,due_at,scheduler,parameters)
 VALUES
  (future_card,1,3,clock_timestamp(),0,0.90,1,1,5,1,
   target_day::timestamp AT TIME ZONE requested_zone,'fixture',ARRAY[0.1]::real[]),
  (late_card,1,3,clock_timestamp(),0,0.90,1,1,5,1,
   day_after_target::timestamp AT TIME ZONE requested_zone,'fixture',ARRAY[0.1]::real[]);

 SET LOCAL ROLE web_test;
 ASSERT study_planner.read_daily_plan(owner_token,'pt-BR')->'upcoming_inputs'='null'::jsonb;
 ASSERT study_planner.read_daily_plan(other_token,'pt-BR')->'upcoming_inputs'='null'::jsonb;
 ASSERT study_planner.read_daily_plan(other_tenant_token,'pt-BR')->'upcoming_inputs'='null'::jsonb;

 ASSERT study_planner.save_daily_plan(owner_token,program_uuid,'1.37',10,'',0,
  legacy_plan,2,5,'pt-BR')='saved';
 report:=study_planner.read_daily_plan(owner_token,'pt-BR');
 days:=report->'upcoming_inputs'->'days';
 ASSERT report->'calendar'->>'time_zone'='UTC' AND jsonb_array_length(days)=7;
 ASSERT days->0->>'date'=(((clock_timestamp() AT TIME ZONE 'UTC')::date+1)::text)
  AND days->6->>'date'=(((clock_timestamp() AT TIME ZONE 'UTC')::date+7)::text);
 ASSERT NOT EXISTS(SELECT FROM jsonb_array_elements(days) day WHERE (day->>'minutes')::integer<>10),
  'legacy preference must forecast its saved daily minutes without calendar settings';

 ASSERT study_planner.save_calendar(owner_token,requested_zone,week,0)='saved';
 report:=study_planner.read_daily_plan(owner_token,'pt-BR');
 days:=report->'upcoming_inputs'->'days';activities:=report->'upcoming_inputs'->'activities';
 ASSERT report->>'today'=zone_today::text AND jsonb_array_length(days)=7;
 ASSERT days->0->>'date'=tomorrow::text AND days->6->>'date'=(zone_today+7)::text;
 ASSERT days->0->>'minutes'='0' AND days->0->>'due_reviews'='1',
  'tomorrow remains a rest day but receives the owner overdue bucket';
 ASSERT (SELECT value->>'date' FROM jsonb_array_elements(days) value
         WHERE value->>'date'=target_day::text) = target_day::text;
 ASSERT activities IS NOT NULL AND jsonb_array_length(activities)>=3;
 ASSERT NOT EXISTS(SELECT FROM jsonb_array_elements(activities) activity
                   WHERE activity->>'locale'<>'pt-BR');
 repeat_report:=study_planner.read_daily_plan(owner_token,'pt-BR');
 ASSERT repeat_report->'upcoming_inputs'->'activities'=activities,
  'rank preference must be stable across repeated reads';

 ASSERT study_planner.save_calendar_plan(owner_token,program_uuid,'1.37',10,target_day::text,1,
  local_plan,2,5,'pt-BR',1)='saved';
 report:=study_planner.read_daily_plan(owner_token,'pt-BR');
 days:=report->'upcoming_inputs'->'days';activities:=report->'upcoming_inputs'->'activities';
 today_objective:=report->'plan'->'activity'->>'objective';
 ASSERT report->'plan'->>'id'=local_plan::text AND jsonb_array_length(days)=2,
  'target date is inclusive and caps the forecast at local day +2';
 ASSERT days->0->>'date'=tomorrow::text AND days->1->>'date'=target_day::text;
 ASSERT days->0->>'minutes'='0' AND days->0->>'due_reviews'='1';
 ASSERT days->1->>'minutes'='20' AND days->1->>'due_reviews'='1',
  'the latest schedule event must bucket the card on exact local +2';
 ASSERT NOT EXISTS(SELECT FROM jsonb_array_elements(activities) activity
                   WHERE activity->>'objective_id'=today_objective),
  'the active activity objective must not be repeated in the upcoming candidates';
 ASSERT NOT EXISTS(
  SELECT FROM (
   SELECT (activity->>'priority')::bigint priority,
          lag((activity->>'priority')::bigint) OVER(ORDER BY ordinal) prior
   FROM jsonb_array_elements(activities) WITH ORDINALITY item(activity,ordinal)
  ) ranked WHERE prior IS NOT NULL AND priority<=prior
 ), 'upcoming activity priorities must remain strictly ordered';
 repeat_report:=study_planner.read_daily_plan(owner_token,'en-US');
 ASSERT repeat_report->'upcoming_inputs'=report->'upcoming_inputs';
 ASSERT study_planner.read_daily_plan(other_token,'pt-BR')->'upcoming_inputs'='null'::jsonb;
 ASSERT study_planner.read_daily_plan(other_tenant_token,'pt-BR')->'upcoming_inputs'='null'::jsonb;

 SELECT attempt_id INTO STRICT strict_attempt FROM examination.start_attempt(
  owner_token,'90000000-0000-4000-8000-000000000029') WHERE status='created';
 BEGIN
  PERFORM study_planner.read_daily_plan(owner_token,'pt-BR');
  RAISE EXCEPTION 'strict examination allowed the owner forecast';
 EXCEPTION WHEN insufficient_privilege THEN NULL;END;
 BEGIN
  PERFORM study_planner.read_daily_plan(other_tenant_token,'pt-BR');
  RAISE EXCEPTION 'strict examination allowed forecast through another membership';
 EXCEPTION WHEN insufficient_privilege THEN NULL;END;
 RESET ROLE;
END
$test$;
ROLLBACK;
