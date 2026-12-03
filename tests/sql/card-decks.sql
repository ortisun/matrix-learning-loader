\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.cd_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.cd_other', :'other_token', true) AS other_token \gset

-- Two cards of the owner in the CKS "setup" domain (one due, one later), one
-- in "runtime", and one of another learner.
DO $test$
DECLARE owner record; other record; setup uuid; runtime uuid;
BEGIN
 ASSERT has_function_privilege('web_test','memory.card_decks(text,text)','EXECUTE');
 INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls)
 VALUES('cks','1.37','setup-1','qa-deck-a',1,'en-US','Deck A','Body',ARRAY['https://kubernetes.io/docs/']),
       ('cks','1.37','runtime-1','qa-deck-b',1,'en-US','Deck B','Body',ARRAY['https://kubernetes.io/docs/']);
 INSERT INTO content.approval(program_id,curriculum_version,lesson_id,locale,revision,rationale)
 SELECT 'cks','1.37',lesson,'en-US',1,'Deck fixture' FROM unnest(ARRAY['qa-deck-a','qa-deck-b']) AS lesson;
 SELECT tenant_id,user_id INTO owner FROM identity.session WHERE token_hash=public.digest(current_setting('test.cd_owner'),'sha256');
 SELECT tenant_id,user_id INTO other FROM identity.session WHERE token_hash=public.digest(current_setting('test.cd_other'),'sha256');
 setup:=(SELECT edition_id FROM content.lesson WHERE lesson_id='qa-deck-a');
 runtime:=(SELECT edition_id FROM content.lesson WHERE lesson_id='qa-deck-b');
 DELETE FROM memory.card WHERE (tenant_id,learner_id)=(owner.tenant_id,owner.user_id);
 INSERT INTO memory.card(id,tenant_id,learner_id,edition_id,question,answer,target,kind,created_at)
 VALUES ('d0000000-0000-4000-8000-000000000001',owner.tenant_id,owner.user_id,setup,'Q1','kubectl get pods',0.9,'command',now()-interval '1 hour'),
        ('d0000000-0000-4000-8000-000000000002',owner.tenant_id,owner.user_id,setup,'Q2','A2',0.9,'basic',now()+interval '2 days'),
        ('d0000000-0000-4000-8000-000000000003',owner.tenant_id,owner.user_id,runtime,'Q3','A3',0.9,'basic',now()-interval '1 hour'),
        ('d0000000-0000-4000-8000-000000000004',other.tenant_id,other.user_id,setup,'Q4','A4',0.9,'basic',now()-interval '1 hour');
 PERFORM set_config('test.cd_program',(SELECT public_id::text FROM catalog.program WHERE program_id='cks'),true);
END $test$;

SET LOCAL ROLE web_test;
DO $test$
DECLARE result jsonb; setup jsonb; key text:=current_setting('test.cd_program')||':setup';
BEGIN
 result:=memory.card_decks(current_setting('test.cd_owner'),'pt-BR');
 ASSERT result->>'status'='ok';
 ASSERT jsonb_array_length(result->'decks')=2,'one deck per domain with cards';
 setup:=(SELECT d FROM jsonb_array_elements(result->'decks') AS x(d) WHERE d->>'key'=key);
 ASSERT setup->>'title'='Configuração do cluster','deck titles follow the language';
 ASSERT (setup->>'due')::int=1 AND (setup->>'total')::int=2,'due and total per deck';
 ASSERT result#>>'{cards,d0000000-0000-4000-8000-000000000001}'=key;
 ASSERT result#>'{cards,d0000000-0000-4000-8000-000000000004}' IS NULL,'other learners'' cards are not listed';
 ASSERT memory.card_decks(current_setting('test.cd_owner'),'fr-FR')->>'status'='invalid';
 ASSERT memory.card_decks('short','en-US')->>'status'='unauthenticated';
END $test$;
RESET ROLE;

DO $test$ BEGIN
 BEGIN
  INSERT INTO memory.card(id,tenant_id,learner_id,edition_id,question,answer,target,kind)
  SELECT gen_random_uuid(),tenant_id,learner_id,edition_id,'Q','A',0.9,'essay' FROM memory.card LIMIT 1;
  RAISE EXCEPTION 'unknown card kind accepted';
 EXCEPTION WHEN check_violation THEN NULL;
 END;
END $test$;
ROLLBACK;
