\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.card_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.card_other', :'other_token', true) AS other_token \gset
SELECT set_config('test.card_other_tenant', :'other_tenant_token', true) AS other_tenant_token \gset

CREATE FUNCTION pg_temp.pause_mistake_card_fixture()
RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
 IF NEW.id='74000000-0000-4000-8000-000000000004' THEN PERFORM pg_sleep(0.65);END IF;
 RETURN NEW;
END $$;
CREATE TRIGGER pause_mistake_card_fixture BEFORE INSERT ON memory.card
FOR EACH ROW EXECUTE FUNCTION pg_temp.pause_mistake_card_fixture();

DO $test$
DECLARE
 owner_token text:=current_setting('test.card_owner');
 other_token text:=current_setting('test.card_other');
 other_tenant_token text:=current_setting('test.card_other_tenant');
 edition uuid;practice uuid;entry uuid;strict_attempt uuid;
 first_card uuid:='74000000-0000-4000-8000-000000000001';
 second_card uuid:='74000000-0000-4000-8000-000000000002';
 edition_card uuid:='74000000-0000-4000-8000-000000000003';
 expiring_card uuid:='74000000-0000-4000-8000-000000000004';
 expiring_token text:=repeat('74',32);
 captured record;
BEGIN
 SELECT edition_id INTO STRICT edition FROM content.approved_edition
 WHERE lesson_id='qa-reader' AND locale='pt-BR';
 ASSERT has_function_privilege('web_test','memory.create_mistake_card(text,uuid,uuid,text,text,smallint)','EXECUTE');
 ASSERT NOT has_column_privilege('web_test','memory.card','mistake_entry_id','INSERT');

 SET LOCAL ROLE web_test;
 PERFORM set_config('learning.tenant',tenant_id::text,true),set_config('learning.user',user_id::text,true)
 FROM identity.resolve_session(owner_token);
 practice:=assessment.start_attempt(gen_random_uuid(),edition,'qa-practice',1);
 ASSERT assessment.record_response(practice,'{"choice_id":"node"}',
  '{"policy":"single-choice-exact/1","prompt_id":"qa-practice","selected_option_id":"node","correct_option_id":"role","score":0,"maximum":1,"feedback":{"outcome":"incorrect","message":"incorrect-feedback-sentinel"}}');
 SELECT * INTO STRICT captured FROM workspace.capture_mistake(owner_token,'practice',practice,1);
 ASSERT captured.status='created';entry:=captured.entry_id;

 ASSERT memory.create_mistake_card(owner_token,entry,first_card,'Qual princípio revisar?','Privilégio mínimo',90::smallint)='created';
 ASSERT memory.create_mistake_card(owner_token,entry,first_card,'Qual princípio revisar?','Privilégio mínimo',90::smallint)='replayed';
 ASSERT memory.create_mistake_card(owner_token,entry,first_card,'Pergunta alterada','Privilégio mínimo',90::smallint)='conflict';
 ASSERT memory.create_mistake_card(owner_token,entry,second_card,'Como reduzir permissões?','Conceder apenas o necessário',93::smallint)='created';
 ASSERT memory.create_mistake_card(other_token,entry,gen_random_uuid(),'Estrangeira','Não deve existir',90::smallint)='not_found';
 ASSERT NOT EXISTS(SELECT FROM memory.schedule WHERE id=first_card);
 ASSERT memory.create_mistake_card(other_tenant_token,entry,gen_random_uuid(),'Outro tenant','Não deve existir',90::smallint)='not_found';
 ASSERT NOT EXISTS(SELECT FROM memory.schedule WHERE id=first_card);
 PERFORM set_config('learning.tenant',tenant_id::text,true),set_config('learning.user',user_id::text,true)
 FROM identity.resolve_session(owner_token);
 ASSERT (SELECT count(*) FROM memory.card WHERE mistake_entry_id=entry)=2;

 INSERT INTO memory.card(id,edition_id,question,answer,target)
 VALUES(edition_card,edition,'Cartão de edição','Continua válido',0.90);
 BEGIN
  INSERT INTO memory.card(id,mistake_entry_id,question,answer,target)
  VALUES(gen_random_uuid(),entry,'Forjado','Negado',0.90);
  RAISE EXCEPTION 'web role attached a card directly to a mistake';
 EXCEPTION WHEN insufficient_privilege THEN NULL;END;
 RESET ROLE;

 INSERT INTO memory.review(card_id,sequence,rating,elapsed_days,target,stability,stability_fast,difficulty,
  interval_days,due_at,scheduler,parameters)
 VALUES(first_card,1,3,0,0.90,1,1,5,1,clock_timestamp()+interval '1 day','fixture',ARRAY[0.1]::real[]);
 INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at)
 SELECT digest(expiring_token,'sha256'),tenant_id,user_id,clock_timestamp()+interval '0.4 seconds'
 FROM identity.resolve_session(owner_token);

 SET LOCAL ROLE web_test;
 ASSERT memory.create_mistake_card(expiring_token,entry,expiring_card,'Expirou','Não deve existir',90::smallint)='unauthenticated';
 ASSERT NOT EXISTS(SELECT FROM memory.card WHERE id=expiring_card);
 SELECT attempt_id INTO STRICT strict_attempt FROM examination.start_attempt(
  owner_token,'90000000-0000-4000-8000-000000000029') WHERE status='created';
 ASSERT memory.create_mistake_card(owner_token,entry,gen_random_uuid(),'Bloqueada','Bloqueada',90::smallint)='restricted';
 ASSERT memory.create_mistake_card(other_tenant_token,entry,gen_random_uuid(),'Bloqueada','Bloqueada',90::smallint)='restricted';
 RESET ROLE;
 DELETE FROM examination.attempt WHERE id=strict_attempt;

 DELETE FROM workspace.mistake_entry WHERE entry_id=entry;
 ASSERT NOT EXISTS(SELECT FROM memory.card WHERE id IN(first_card,second_card));
 ASSERT NOT EXISTS(SELECT FROM memory.review WHERE card_id=first_card);
 ASSERT EXISTS(SELECT FROM memory.card WHERE id=edition_card AND edition_id=edition AND mistake_entry_id IS NULL);
END
$test$;
ROLLBACK;
