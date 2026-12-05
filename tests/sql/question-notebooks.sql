\set ON_ERROR_STOP on
-- ADR 0021: private question notebooks with blank answers, confidence marks,
-- grading consistent with the key and the program's wrong-answer penalty.
BEGIN;
SELECT set_config('test.notebook_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.notebook_other', :'other_token', true) AS other_token \gset
SELECT set_config('test.concurso_items', :'concurso_items', true) AS concurso_items \gset

DO $test$
DECLARE
 owner text:=current_setting('test.notebook_owner');
 other text:=current_setting('test.notebook_other');
 program uuid;
 request uuid:=gen_random_uuid();
 retry uuid:=gen_random_uuid();
 bank jsonb;
 notebook jsonb;
 material record;
 wrong_option text;
 recorded integer;
 saved record;
 entry record;
BEGIN
 ASSERT has_function_privilege('web_test',
  'assessment.create_question_notebook(text,uuid,uuid,text,text,text,text,boolean,integer)','EXECUTE');
 ASSERT NOT has_table_privilege('web_test','assessment.question_notebook','SELECT');
 ASSERT NOT has_table_privilege('web_test','assessment.question_notebook_item','SELECT');
 SELECT public_id INTO STRICT program FROM catalog.program WHERE program_id='concurso-analista-ti';
 SET LOCAL ROLE web_test;

 bank:=assessment.question_bank(owner,program,'2026.1','pt-BR');
 ASSERT bank->>'status'='ok' AND bank->>'program'=program::text, bank::text;
 ASSERT bank->>'board'='Cebraspe' AND (bank->>'penalty_percent')::integer=100;
 ASSERT jsonb_array_length(bank->'disciplines')=2;
 ASSERT (SELECT sum((topic->>'items')::integer) FROM jsonb_array_elements(bank->'disciplines') AS d(discipline)
  CROSS JOIN LATERAL jsonb_array_elements(discipline->'topics') AS t(topic))
  =current_setting('test.concurso_items')::integer, bank::text;
 ASSERT bank->'tally'=jsonb_build_object('right',0,'wrong',0,'blank',0);

 ASSERT assessment.create_question_notebook(owner,gen_random_uuid(),program,'2026.1','pt-BR',
  NULL,NULL,false,0)->>'status'='invalid';
 ASSERT assessment.create_question_notebook(owner,gen_random_uuid(),program,'2026.1','en-US',
  NULL,NULL,false,10)->>'status'='empty', 'the items are in Portuguese only';
 ASSERT assessment.create_question_notebook(owner,gen_random_uuid(),program,'2026.1','pt-BR',
  NULL,'no-such-topic',false,10)->>'status'='not_found';
 ASSERT assessment.create_question_notebook(owner,request,program,'2026.1','pt-BR',
  NULL,'processo-administrativo',false,5)->>'status'='created';
 ASSERT assessment.create_question_notebook(owner,request,program,'2026.1','pt-BR',
  NULL,'processo-administrativo',false,5)->>'status'='replayed';
 ASSERT assessment.create_question_notebook(other,request,program,'2026.1','pt-BR',
  NULL,NULL,false,10)->>'status'='conflict';

 notebook:=assessment.read_question_notebook(owner,request);
 ASSERT notebook->>'status'='ok' AND jsonb_array_length(notebook->'items')=5, notebook::text;
 ASSERT notebook->>'title' LIKE 'Processo administrativo federal%';
 ASSERT NOT EXISTS(SELECT FROM jsonb_array_elements(notebook->'items') AS i(item)
  WHERE item->>'correct' IS NOT NULL OR item->>'feedback' IS NOT NULL
   OR jsonb_array_length(item->'references')>0), 'the key stays hidden until the answer';
 ASSERT assessment.read_question_notebook(other,request)->>'status'='not_found';

 SELECT * INTO STRICT material FROM assessment.lock_notebook_item(owner,request,1);
 ASSERT material.status='open' AND material.policy='single-choice-exact/1';
 ASSERT (SELECT status FROM assessment.lock_notebook_item(other,request,1))='not_found';
 SELECT option->>'id' INTO STRICT wrong_option FROM jsonb_array_elements(material.options) AS o(option)
 WHERE option->>'id'<>material.correct_option_id LIMIT 1;
 ASSERT assessment.record_notebook_answer(owner,request,1,material.correct_option_id,'doubt','wrong',
  material.incorrect_feedback)='invalid', 'the outcome must agree with the key';
 ASSERT assessment.record_notebook_answer(owner,request,1,material.correct_option_id,NULL,'right',
  material.correct_feedback)='invalid', 'an answer needs a confidence mark';
 ASSERT assessment.record_notebook_answer(owner,request,1,'no-such-option','doubt','wrong',
  material.incorrect_feedback)='invalid';
 ASSERT assessment.record_notebook_answer(owner,request,1,material.correct_option_id,'doubt','right',
  material.correct_feedback)='recorded';
 ASSERT assessment.record_notebook_answer(owner,request,1,material.correct_option_id,'doubt','right',
  material.correct_feedback)='replayed';
 ASSERT assessment.record_notebook_answer(owner,request,1,wrong_option,'doubt','wrong',
  material.incorrect_feedback)='conflict';
 ASSERT (SELECT status FROM assessment.lock_notebook_item(owner,request,1))='answered';
 ASSERT assessment.record_notebook_answer(other,request,2,NULL,NULL,'blank',NULL)='not_found';
 ASSERT assessment.record_notebook_answer(owner,request,2,NULL,NULL,'blank',NULL)='recorded';

 SELECT * INTO STRICT material FROM assessment.lock_notebook_item(owner,request,3);
 SELECT option->>'id' INTO STRICT wrong_option FROM jsonb_array_elements(material.options) AS o(option)
 WHERE option->>'id'<>material.correct_option_id LIMIT 1;
 ASSERT assessment.record_notebook_answer(owner,request,3,wrong_option,'guess','wrong',
  material.incorrect_feedback)='recorded';

 notebook:=assessment.read_question_notebook(owner,request);
 ASSERT notebook->'items'->0->>'outcome'='right' AND notebook->'items'->0->>'confidence'='doubt'
  AND notebook->'items'->0->>'correct' IS NOT NULL
  AND jsonb_array_length(notebook->'items'->0->'references')>0;
 ASSERT notebook->'items'->1->>'outcome'='blank' AND notebook->'items'->1->>'selected' IS NULL;
 ASSERT notebook->'items'->3->>'correct' IS NULL;

 -- ADR 0024: a wrong answer is saved to the error notebook once; right or
 -- blank answers and other learners' items are not.
 SELECT * INTO STRICT saved FROM workspace.capture_notebook_mistake(owner,request,3);
 ASSERT saved.status='created' AND saved.entry_id IS NOT NULL, saved::text;
 ASSERT (SELECT entry_id FROM workspace.capture_notebook_mistake(owner,request,3))=saved.entry_id;
 ASSERT (SELECT status FROM workspace.capture_notebook_mistake(owner,request,1))='not_found';
 ASSERT (SELECT status FROM workspace.capture_notebook_mistake(owner,request,2))='not_found';
 ASSERT (SELECT status FROM workspace.capture_notebook_mistake(other,request,3))='not_found';
 ASSERT assessment.read_question_notebook(owner,request)->'items'->2->>'mistake'=saved.entry_id::text;
 SELECT * INTO STRICT entry FROM workspace.read_mistake_with_practical(owner,saved.entry_id);
 ASSERT entry.source_kind='notebook' AND entry.source_attempt=request AND entry.source_ordinal=3
  AND entry.question=material.stem AND entry.objective_id='processo-administrativo'
  AND entry.selected_answer IS NOT NULL AND entry.correct_answer IS NOT NULL
  AND cardinality(entry.source_urls)>0, entry::text;

 -- A notebook of mistakes holds exactly the items whose latest answer was wrong.
 ASSERT assessment.create_question_notebook(owner,retry,program,'2026.1','pt-BR',
  'direito-administrativo',NULL,true,30)->>'status'='created';
 notebook:=assessment.read_question_notebook(owner,retry);
 ASSERT jsonb_array_length(notebook->'items')=1
  AND notebook->'items'->0->>'stem'=material.stem, notebook::text;
 ASSERT assessment.create_question_notebook(other,gen_random_uuid(),program,'2026.1','pt-BR',
  NULL,NULL,true,30)->>'status'='empty', 'mistakes are per learner';

 bank:=assessment.question_bank(owner,program,'2026.1','pt-BR');
 ASSERT bank->'tally'=jsonb_build_object('right',1,'wrong',1,'blank',1), bank::text;
 ASSERT bank->'confidence'->1=jsonb_build_object('confidence','doubt','answered',1,'right',1);
 ASSERT bank->'confidence'->2=jsonb_build_object('confidence','guess','answered',1,'right',0);
 ASSERT jsonb_array_length(bank->'notebooks')=2;
 SELECT (topic->>'right')::integer+(topic->>'wrong')::integer+(topic->>'blank')::integer INTO recorded
 FROM jsonb_array_elements(bank->'disciplines') AS d(discipline)
 CROSS JOIN LATERAL jsonb_array_elements(discipline->'topics') AS t(topic)
 WHERE topic->>'objective'='processo-administrativo';
 ASSERT recorded=3;
 ASSERT assessment.question_bank(other,program,'2026.1','pt-BR')->'tally'
  =jsonb_build_object('right',0,'wrong',0,'blank',0), 'answers are private';

 -- A program with true/false items is a concurso track.
 ASSERT workspace.save_track(owner,gen_random_uuid(),program,'2026.1',NULL,NULL)='created';
 ASSERT EXISTS(SELECT FROM jsonb_array_elements(workspace.learner_tracks(owner,'pt-BR')->'tracks') AS t(track)
  WHERE track->>'program'=program::text AND track->>'kind'='concurso'
   AND track->'exam'->>'board'='Cebraspe');
 RESET ROLE;
END
$test$;
ROLLBACK;
