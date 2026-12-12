\set ON_ERROR_STOP on
-- ADR 0033: explanations pin an enabled topic-explainer model, stay private,
-- are asked once per lesson edition, style and language, reach the worker
-- with the lesson text, and are stored only in the checked shape.
BEGIN;
SELECT set_config('test.explain_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.explain_other', :'other_token', true) AS other_token \gset

DO $test$
DECLARE
 owner text:=current_setting('test.explain_owner');
 other text:=current_setting('test.explain_other');
 edition uuid; asked record; again record; job jsonb; seen record;
BEGIN
 INSERT INTO retrieval.generation_model_approval(approval_id,provider_model,provider_digest,prompt_policy,
  prompt_sha256,dataset_sha256,capture_sha256,report_sha256,reviewer)
 VALUES ('33330000-0000-4000-8000-000000000033','local/explainer-test:1',repeat('e',64),'topic-explainer/1',
  repeat('1',64),repeat('2',64),repeat('3',64),repeat('4',64),'Synthetic explainer reviewer');
 INSERT INTO workspace.explainer_model VALUES('explainer-test','ollama','local/explainer-test:1',repeat('e',64),
  '33330000-0000-4000-8000-000000000033',true);
 SELECT published.edition_id INTO STRICT edition FROM content.published_lesson AS published
 WHERE published.locale='pt-BR' ORDER BY published.lesson_id LIMIT 1;
 ASSERT (SELECT status FROM workspace.request_explanation(owner,edition,'diagram','missing-model'))='unavailable';
 ASSERT (SELECT status FROM workspace.request_explanation(owner,edition,'poem','explainer-test'))='invalid';
 ASSERT (SELECT status FROM workspace.request_explanation(repeat('0',64),edition,'diagram','explainer-test'))='unauthenticated';
 SELECT * INTO asked FROM workspace.request_explanation(owner,edition,'diagram','explainer-test');
 ASSERT asked.status='ok';
 SELECT * INTO again FROM workspace.request_explanation(owner,edition,'diagram','explainer-test');
 ASSERT again.explanation_id=asked.explanation_id, 'asking again returns the same explanation';
 ASSERT NOT EXISTS(SELECT FROM workspace.read_explanation(other,asked.explanation_id)), 'explanations are private';
 ASSERT (SELECT state FROM workspace.read_explanation(owner,asked.explanation_id))='queued';

 SELECT claimed.job INTO job FROM workspace.claim_explanation() AS claimed
 WHERE claimed.job->>'explanation'=asked.explanation_id::text;
 ASSERT job->>'style'='diagram' AND length(job->>'lesson')>0 AND job->>'locale'='pt-BR'
  AND job->>'provider_model'='local/explainer-test:1', 'the worker receives the lesson and the pinned model';
 ASSERT NOT workspace.finish_explanation(asked.explanation_id,gen_random_uuid(),'completed','{}'::jsonb),
  'a stale lease is refused';
 ASSERT NOT workspace.finish_explanation(asked.explanation_id,(job->>'lease')::uuid,'completed',
  '{"title":"t","paragraphs":["p"],"steps":[{"label":"a","detail":"b"}],"check":"c"}'::jsonb),
  'a diagram needs three steps';
 ASSERT workspace.finish_explanation(asked.explanation_id,(job->>'lease')::uuid,'completed',
  '{"title":"t","paragraphs":["p"],"steps":[{"label":"a","detail":"b"},{"label":"c","detail":"d"},{"label":"e","detail":"f"}],"check":"q"}'::jsonb);
 SELECT * INTO seen FROM workspace.read_explanation(owner,asked.explanation_id);
 ASSERT seen.state='completed' AND seen.result->>'check'='q' AND seen.style='diagram' AND seen.lesson_title<>'';
END
$test$;
ROLLBACK;
