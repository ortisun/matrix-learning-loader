\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.lo_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.lo_other', :'other_token', true) AS other_token \gset

-- Three approved lessons in two CKS domains, a pt-BR translation, a draft and
-- a lesson that exists only in pt-BR. The owner studied one lesson for 95 s.
DO $test$
BEGIN
 ASSERT has_function_privilege('web_test','workspace.lesson_outline(text,uuid)','EXECUTE');
 ASSERT NOT has_function_privilege('public','workspace.lesson_outline(text,uuid)','EXECUTE');
 INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls)
 VALUES('cks','1.37','setup-2','qa-outline-b',1,'en-US','Outline B','Body',ARRAY['https://kubernetes.io/docs/']),
       ('cks','1.37','setup-1','qa-outline-a',1,'en-US','Outline A','Body',ARRAY['https://kubernetes.io/docs/']),
       ('cks','1.37','setup-1','qa-outline-a',1,'pt-BR','Esboço A','Corpo',ARRAY['https://kubernetes.io/docs/']),
       ('cks','1.37','runtime-1','qa-outline-c',1,'en-US','Outline C','Body',ARRAY['https://kubernetes.io/docs/']),
       ('cks','1.37','setup-3','qa-outline-draft',1,'en-US','Outline draft','Body',ARRAY['https://kubernetes.io/docs/']),
       ('cks','1.37','setup-4','qa-outline-pt',1,'pt-BR','Só em português','Corpo',ARRAY['https://kubernetes.io/docs/']);
 INSERT INTO content.approval(program_id,curriculum_version,lesson_id,locale,revision,rationale)
 SELECT 'cks','1.37',lesson,locale,1,'Outline fixture'
 FROM (VALUES ('qa-outline-a','en-US'),('qa-outline-a','pt-BR'),('qa-outline-b','en-US'),
              ('qa-outline-c','en-US'),('qa-outline-pt','pt-BR')) AS approved(lesson,locale);
 INSERT INTO workspace.study_time(tenant_id,learner_id,program_id,curriculum_version,lesson_id,objective_id,study_day,seconds,last_beat_at)
 SELECT s.tenant_id,s.user_id,'cks','1.37','qa-outline-a','setup-1',current_date,95,now()-interval '1 day'
 FROM identity.session s WHERE s.token_hash=public.digest(current_setting('test.lo_owner'),'sha256');
 PERFORM set_config('test.lo_a',(SELECT edition_id::text FROM content.lesson WHERE lesson_id='qa-outline-a' AND locale='en-US'),true);
 PERFORM set_config('test.lo_a_pt',(SELECT edition_id::text FROM content.lesson WHERE lesson_id='qa-outline-a' AND locale='pt-BR'),true);
 PERFORM set_config('test.lo_b',(SELECT edition_id::text FROM content.lesson WHERE lesson_id='qa-outline-b'),true);
 PERFORM set_config('test.lo_draft',(SELECT edition_id::text FROM content.lesson WHERE lesson_id='qa-outline-draft'),true);
END $test$;

SET LOCAL ROLE web_test;
DO $test$
DECLARE owner text:=current_setting('test.lo_owner'); other text:=current_setting('test.lo_other');
 outline jsonb; setup jsonb; lessons jsonb; ids text[]; positions int[];
BEGIN
 outline:=workspace.lesson_outline(owner,current_setting('test.lo_b')::uuid);
 ASSERT outline->>'lesson'='qa-outline-b' AND outline->>'version'='1.37';
 ASSERT outline->>'program_name'<>'' AND outline->>'program'<>'cks','the public program id is exposed, not the internal one';
 SELECT array_agg((module->>'position')::int ORDER BY ordinal) INTO positions
 FROM jsonb_array_elements(outline->'modules') WITH ORDINALITY AS m(module,ordinal);
 ASSERT positions=(SELECT array_agg(p ORDER BY p) FROM unnest(positions) AS p),'modules follow the inventory order';
 ASSERT NOT EXISTS (SELECT FROM jsonb_array_elements(outline->'modules') AS m(module)
                    WHERE jsonb_array_length(coalesce(module->'lessons','[]'))=0),'domains without lessons are left out';
 setup:=(SELECT module FROM jsonb_array_elements(outline->'modules') AS m(module) WHERE module->>'id'='setup');
 ASSERT setup->>'title'='Cluster Setup' AND (setup->>'weight')::int=15,'the inventory title and weight are returned';
 SELECT array_agg(item->>'lesson' ORDER BY ordinal) INTO ids
 FROM jsonb_array_elements(setup->'lessons') WITH ORDINALITY AS l(item,ordinal);
 ASSERT array_position(ids,'qa-outline-a')<array_position(ids,'qa-outline-b'),'lessons follow the objective order';
 ASSERT NOT ids && ARRAY['qa-outline-draft','qa-outline-pt'],'drafts and other languages are left out';
 ASSERT (SELECT (item->>'seconds')::int FROM jsonb_array_elements(setup->'lessons') AS l(item)
         WHERE item->>'lesson'='qa-outline-a')=95,'the learner sees their study time';
 ASSERT (SELECT item->>'edition' FROM jsonb_array_elements(setup->'lessons') AS l(item)
         WHERE item->>'lesson'='qa-outline-a')=current_setting('test.lo_a'),'links point to the published edition';
 ASSERT EXISTS (SELECT FROM jsonb_array_elements(outline->'modules') AS m(module) WHERE module->>'id'='runtime'
                AND module->>'title'='Monitoring, Logging and Runtime Security');

 outline:=workspace.lesson_outline(other,current_setting('test.lo_b')::uuid);
 ASSERT NOT EXISTS (SELECT FROM jsonb_array_elements(outline->'modules') AS m(module),
                    jsonb_array_elements(module->'lessons') AS l(item)
                    WHERE item->>'lesson'='qa-outline-a' AND (item->>'seconds')::int<>0),
  'another learner does not see the owner''s study time';

 outline:=workspace.lesson_outline(owner,current_setting('test.lo_a_pt')::uuid);
 setup:=(SELECT module FROM jsonb_array_elements(outline->'modules') AS m(module) WHERE module->>'id'='setup');
 ASSERT setup->>'title'='Configuração do cluster','titles follow the edition language';
 SELECT array_agg(item->>'lesson') INTO ids FROM jsonb_array_elements(setup->'lessons') AS l(item);
 ASSERT ids @> ARRAY['qa-outline-a','qa-outline-pt'] AND NOT ids && ARRAY['qa-outline-b'],
  'the pt-BR outline lists pt-BR lessons only';

 ASSERT workspace.lesson_outline(owner,current_setting('test.lo_draft')::uuid) IS NULL,'drafts have no outline';
 ASSERT workspace.lesson_outline('short',current_setting('test.lo_b')::uuid) IS NULL;
 ASSERT workspace.lesson_outline(repeat('0',64),current_setting('test.lo_b')::uuid) IS NULL,'unknown sessions are refused';
END $test$;
RESET ROLE;
ROLLBACK;
