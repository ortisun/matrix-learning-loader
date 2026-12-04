\set ON_ERROR_STOP on
-- ADR 0025: essay answers are private, wait one at a time, carry the pinned
-- model and consent, and accept only a grade that matches the rubric under
-- the worker's lease.
BEGIN;
SELECT set_config('test.essay_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.essay_other', :'other_token', true) AS other_token \gset

DO $test$
DECLARE
 owner text:=current_setting('test.essay_owner');
 other text:=current_setting('test.essay_other');
 prompt uuid;
 request uuid:=gen_random_uuid();
 second uuid:=gen_random_uuid();
 listing jsonb;
 essay jsonb;
 job jsonb;
 grade jsonb;
BEGIN
 ASSERT has_function_privilege('web_test','assessment.submit_essay(text,uuid,uuid,text,text)','EXECUTE');
 ASSERT NOT has_function_privilege('web_test','assessment.claim_essay_grading()','EXECUTE');
 ASSERT NOT has_table_privilege('web_test','assessment.essay_answer','SELECT');
 SET LOCAL ROLE web_test;
 listing:=assessment.essay_list(owner,'pt-BR');
 ASSERT listing->>'status'='ok' AND jsonb_array_length(listing->'essays')=1, listing::text;
 prompt:=(listing->'essays'->0->>'prompt')::uuid;
 ASSERT (listing->'essays'->0->>'maximum')::integer=40 AND listing->'essays'->0->'last'='null'::jsonb;
 ASSERT jsonb_array_length(assessment.essay_list(owner,'en-US')->'essays')=0;

 essay:=assessment.read_essay(owner,prompt,'essay-grader');
 ASSERT essay->>'status'='ok' AND essay->'model'->>'provider_model'='local/essay-grader:1', essay::text;
 ASSERT essay->'model'->>'model'='essay-grader';
 ASSERT assessment.read_essay(owner,prompt,'no-such-model')->'model'='null'::jsonb;
 ASSERT assessment.read_essay(owner,gen_random_uuid(),'essay-grader')->>'status'='not_found';

 ASSERT assessment.submit_essay(owner,request,prompt,' ','essay-grader')='invalid';
 ASSERT assessment.submit_essay(owner,request,prompt,'Texto','no-such-model')='unavailable';
 ASSERT assessment.submit_essay(owner,request,prompt,'Minha resposta.','essay-grader')='created';
 ASSERT assessment.submit_essay(owner,request,prompt,'Minha resposta.','essay-grader')='replayed';
 ASSERT assessment.submit_essay(owner,request,prompt,'Outra resposta.','essay-grader')='conflict';
 ASSERT assessment.submit_essay(owner,second,prompt,'Segunda.','essay-grader')='busy',
  'one answer waits at a time';
 ASSERT assessment.submit_essay(other,request,prompt,'Minha resposta.','essay-grader')='conflict';
 ASSERT jsonb_array_length(assessment.read_essay(other,prompt,'essay-grader')->'answers')=0,
  'answers are private';
 RESET ROLE;

 SET LOCAL ROLE essay_grader_test;
 job:=assessment.claim_essay_grading();
 ASSERT job->>'answer_id'=request::text AND job->>'answer'='Minha resposta.'
  AND job->>'provider'='ollama' AND job->'document'->>'id'='governanca-de-dados', job::text;
 ASSERT assessment.claim_essay_grading() IS NULL, 'a leased answer is not claimed twice';
 grade:=jsonb_build_object('criteria',jsonb_build_array(
   jsonb_build_object('id','estrutura','score_tenths',80,'comment','a'),
   jsonb_build_object('id','conceito','score_tenths',70,'comment','b'),
   jsonb_build_object('id','principios','score_tenths',50,'comment','c'),
   jsonb_build_object('id','compartilhamento','score_tenths',100,'comment','d')),
  'summary','e');
 ASSERT NOT assessment.finish_essay_grading(request,gen_random_uuid(),'completed',grade),
  'only the lease holder finishes';
 ASSERT NOT assessment.finish_essay_grading(request,(job->>'lease')::uuid,'completed',
  jsonb_set(grade,'{criteria,0,score_tenths}','101')), 'a score above its criterion is refused';
 ASSERT NOT assessment.finish_essay_grading(request,(job->>'lease')::uuid,'completed',
  jsonb_set(grade,'{criteria,0,id}','"conceito"')), 'criteria keep the rubric order';
 -- A provider failure requeues the answer once, then fails it.
 ASSERT assessment.finish_essay_grading(request,(job->>'lease')::uuid,'provider_unavailable',NULL);
 job:=assessment.claim_essay_grading();
 ASSERT job->>'answer_id'=request::text;
 ASSERT assessment.finish_essay_grading(request,(job->>'lease')::uuid,'completed',grade);
 RESET ROLE;

 SET LOCAL ROLE web_test;
 essay:=assessment.read_essay(owner,prompt,'essay-grader');
 ASSERT essay->'answers'->0->>'state'='completed' AND essay->'answers'->0->'grade'=grade, essay::text;
 ASSERT (assessment.essay_list(owner,'pt-BR')->'essays'->0->'last'->>'score_tenths')::integer=300;
 ASSERT assessment.submit_essay(owner,second,prompt,'Segunda.','essay-grader')='created',
  'a graded answer frees the queue';
 RESET ROLE;
 SET LOCAL ROLE essay_grader_test;
 job:=assessment.claim_essay_grading();
 ASSERT assessment.finish_essay_grading(second,(job->>'lease')::uuid,'provider_unavailable',NULL);
 job:=assessment.claim_essay_grading();
 ASSERT assessment.finish_essay_grading(second,(job->>'lease')::uuid,'provider_unavailable',NULL);
 ASSERT assessment.claim_essay_grading() IS NULL, 'two attempts at most';
 RESET ROLE;
 ASSERT (SELECT state='failed' AND failure='provider_unavailable' FROM assessment.essay_answer
  WHERE answer_id=second);
END
$test$;
ROLLBACK;
