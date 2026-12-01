\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.calendar_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.calendar_other', :'other_token', true) AS other_token \gset
SELECT set_config('test.calendar_other_tenant', :'other_tenant_token', true) AS other_tenant_token \gset

CREATE FUNCTION pg_temp.pause_calendar_fixture()
RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF current_setting('test.calendar_pause',true)='on' THEN PERFORM pg_sleep(0.65); END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER pause_calendar_fixture BEFORE UPDATE ON study_planner.calendar_settings
FOR EACH ROW EXECUTE FUNCTION pg_temp.pause_calendar_fixture();

DO $test$
DECLARE
    owner_token text:=current_setting('test.calendar_owner');
    other_token text:=current_setting('test.calendar_other');
    other_tenant_token text:=current_setting('test.calendar_other_tenant');
    expiring_token text:=repeat('38',32);
    owner_scope record;
    program uuid;
    edition uuid;
    first_card uuid:=gen_random_uuid();
    second_card uuid:=gen_random_uuid();
    later_card uuid:=gen_random_uuid();
    legacy_plan uuid:=gen_random_uuid();
    local_plan uuid:=gen_random_uuid();
    strict_attempt uuid;
    week integer[]:=ARRAY[30,35,40,45,50,55,60];
    rest_week integer[];
    requested_zone text;
    zone_today date;
    day_index integer;
    calendar jsonb;
    report jsonb;
    batch jsonb;
    snapshot record;
    now_at timestamptz;
BEGIN
    SELECT * INTO STRICT owner_scope FROM identity.resolve_session(owner_token);
    SELECT p.public_id INTO STRICT program FROM catalog.program p WHERE p.program_id='cks';
    SELECT edition_id INTO STRICT edition FROM content.published_lesson
    WHERE program_id='cks' AND curriculum_version='1.37' AND lesson_id='qa-reader' AND locale='pt-BR';
    ASSERT NOT has_table_privilege('web_test','study_planner.calendar_settings','SELECT');
    ASSERT NOT has_function_privilege('web_test','study_planner.calendar_snapshot(uuid,uuid,timestamptz)','EXECUTE');

    INSERT INTO memory.card(id,tenant_id,learner_id,edition_id,question,answer,target,created_at)
    VALUES (first_card,owner_scope.tenant_id,owner_scope.user_id,edition,'First calendar card','First answer',0.90,clock_timestamp()-interval '2 days'),
           (second_card,owner_scope.tenant_id,owner_scope.user_id,edition,'Second calendar card','Second answer',0.90,clock_timestamp()-interval '1 day');

    SET LOCAL ROLE web_test;
    calendar:=study_planner.read_calendar(owner_token);
    ASSERT calendar->>'revision'='0' AND calendar->>'time_zone'='UTC'
        AND calendar->'availability'='[30,30,30,30,30,30,30]'::jsonb;
    ASSERT study_planner.save_daily_plan(owner_token,program,'1.37',10,'',0,legacy_plan,2,5,'pt-BR')='saved';
    ASSERT study_planner.read_daily_batch(owner_token,legacy_plan)->>'remaining'='2';
    ASSERT study_planner.save_calendar(owner_token,'+03:00',week,0)='invalid';
    ASSERT study_planner.save_calendar(owner_token,'No_Such/Zone',week,0)='invalid';
    ASSERT study_planner.save_calendar(owner_token,'UTC',ARRAY[30,30,30,30,30,30,9],0)='invalid';
    ASSERT study_planner.save_calendar(owner_token,'UTC',ARRAY[30,30],0)='invalid';
    ASSERT study_planner.save_calendar(owner_token,'UTC','[0:6]={30,30,30,30,30,30,30}'::integer[],0)='invalid';
    ASSERT study_planner.save_calendar(owner_token,'America/New_York',week,0)='saved';
    ASSERT study_planner.save_calendar(owner_token,'America/New_York',week,0)='replayed';
    ASSERT study_planner.save_calendar(owner_token,'UTC',week,0)='conflict';
    ASSERT study_planner.read_daily_batch(owner_token,legacy_plan) IS NULL;
    ASSERT study_planner.authorize_daily_review(owner_token,legacy_plan,first_card,1)='not_found';
    RESET ROLE;

    SET LOCAL TIME ZONE 'Pacific/Auckland';
    SELECT * INTO STRICT snapshot FROM study_planner.calendar_snapshot(owner_scope.tenant_id,
        owner_scope.user_id,'2026-03-08 07:30:00+00');
    ASSERT snapshot.local_date='2026-03-08'::date AND snapshot.available_minutes=60
        AND snapshot.ends_at-snapshot.starts_at=interval '23 hours';
    SELECT * INTO STRICT snapshot FROM study_planner.calendar_snapshot(owner_scope.tenant_id,
        owner_scope.user_id,'2026-11-01 05:30:00+00');
    ASSERT snapshot.local_date='2026-11-01'::date AND snapshot.available_minutes=60
        AND snapshot.ends_at-snapshot.starts_at=interval '25 hours';
    SET LOCAL TIME ZONE 'UTC';

    now_at:=clock_timestamp();
    requested_zone:=CASE WHEN (now_at AT TIME ZONE 'Pacific/Kiritimati')::date<>(now_at AT TIME ZONE 'UTC')::date
        THEN 'Pacific/Kiritimati' ELSE 'Pacific/Pago_Pago' END;
    zone_today:=(now_at AT TIME ZONE requested_zone)::date;
    ASSERT zone_today<>(now_at AT TIME ZONE 'UTC')::date;
    day_index:=extract(isodow FROM zone_today)::integer;
    week[day_index]:=10;

    INSERT INTO memory.review(card_id,sequence,rating,reviewed_at,elapsed_days,target,stability,stability_fast,
       difficulty,interval_days,due_at,scheduler,parameters)
    VALUES(first_card,1,3,clock_timestamp(),0,0.90,1,1,5,1,clock_timestamp()+interval '1 day','fixture',ARRAY[0.1]::real[]);
    INSERT INTO memory.card(id,tenant_id,learner_id,edition_id,question,answer,target,created_at)
    VALUES(later_card,owner_scope.tenant_id,owner_scope.user_id,edition,'Outside calendar quota','Later answer',0.90,clock_timestamp());

    SET LOCAL ROLE web_test;
    ASSERT study_planner.save_calendar(owner_token,requested_zone,week,1)='saved';
    report:=study_planner.read_daily_plan(owner_token,'pt-BR');
    ASSERT report->>'today'=zone_today::text AND report->'calendar'->>'available_minutes'='10';
    ASSERT report->'calendar'->>'time_zone'=requested_zone AND report->'calendar'->>'revision'='2';
    ASSERT jsonb_array_length(report->'calendar'->'week')=7;
    ASSERT report->'calendar'->'week'->(day_index-1)->>'date'=zone_today::text
       AND report->'calendar'->'week'->(day_index-1)->>'weekday'=day_index::text
       AND report->'calendar'->'week'->(day_index-1)->>'is_today'='true';
    ASSERT study_planner.save_daily_plan(owner_token,program,'1.37',10,'',1,gen_random_uuid(),2,5,'pt-BR')='conflict';
    ASSERT study_planner.save_calendar_plan(owner_token,program,'1.37',10,'',1,gen_random_uuid(),2,5,'pt-BR',1)='conflict';
    ASSERT study_planner.save_calendar_plan(owner_token,program,'1.37',12,'',1,gen_random_uuid(),3,6,'pt-BR',2)='invalid';
    ASSERT study_planner.save_calendar_plan(owner_token,program,'1.37',10,(zone_today-1)::text,
        1,gen_random_uuid(),2,5,'pt-BR',2)='invalid';
    ASSERT study_planner.save_calendar_plan(owner_token,program,'1.37',10,zone_today::text,1,local_plan,2,5,'pt-BR',2)='saved';
    report:=study_planner.read_daily_plan(owner_token,'pt-BR');
    ASSERT report->'plan'->>'id'=local_plan::text AND report->'plan'->>'date'=zone_today::text;
    ASSERT report->'plan'->>'assigned'='2' AND report->'plan'->>'completed'='1';
    batch:=study_planner.read_daily_batch(owner_token,local_plan);
    ASSERT batch->>'remaining'='1' AND batch->'card'->>'id'=second_card::text;
    ASSERT study_planner.authorize_daily_review(owner_token,local_plan,later_card,1)='not_found';
    ASSERT study_planner.read_daily_batch(other_token,local_plan) IS NULL;
    ASSERT study_planner.read_calendar(other_token)->>'revision'='0';
    ASSERT study_planner.read_calendar(other_tenant_token)->>'revision'='0';

    rest_week:=week;
    rest_week[day_index]:=0;
    ASSERT study_planner.save_calendar(owner_token,requested_zone,rest_week,2)='saved';
    ASSERT study_planner.read_daily_plan(owner_token,'pt-BR')->'calendar'->>'available_minutes'='0';
    ASSERT study_planner.read_daily_plan(owner_token,'pt-BR')->'plan'='null'::jsonb;
    ASSERT study_planner.read_daily_batch(owner_token,local_plan) IS NULL;
    ASSERT study_planner.authorize_daily_review(owner_token,local_plan,second_card,1)='not_found';
    ASSERT study_planner.save_calendar_plan(owner_token,program,'1.37',10,'',2,gen_random_uuid(),2,5,'pt-BR',3)='unavailable_day';
    ASSERT study_planner.save_calendar_plan(owner_token,program,'1.37',10,zone_today::text,1,local_plan,2,5,'pt-BR',2)='replayed';
    RESET ROLE;

    INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at)
    VALUES(digest(expiring_token,'sha256'),owner_scope.tenant_id,owner_scope.user_id,clock_timestamp()+interval '0.4 seconds');
    PERFORM set_config('test.calendar_pause','on',true);
    SET LOCAL ROLE web_test;
    ASSERT study_planner.save_calendar(expiring_token,requested_zone,week,3)='unauthenticated';
    PERFORM set_config('test.calendar_pause','off',true);
    ASSERT study_planner.read_calendar(owner_token)->>'revision'='3';

    SELECT attempt_id INTO STRICT strict_attempt FROM examination.start_attempt(
        owner_token,'90000000-0000-4000-8000-000000000029') WHERE status='created';
    ASSERT study_planner.save_calendar(owner_token,requested_zone,week,3)='restricted';
    ASSERT study_planner.save_calendar(other_tenant_token,requested_zone,week,0)='restricted';
    BEGIN
        PERFORM study_planner.read_calendar(other_tenant_token);
        RAISE EXCEPTION 'strict examination allowed reading calendar through another membership';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    RESET ROLE;
END $test$;
ROLLBACK;
