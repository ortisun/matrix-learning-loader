\set ON_ERROR_STOP on
-- ADR 0022: the coach reads only the learner's own evidence, splits review
-- sessions, keeps decisions and hidden facts, and forgets them when off.
BEGIN;
SELECT set_config('test.coach_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.coach_other', :'other_token', true) AS other_token \gset
SELECT set_config('test.licitacoes_items', :'licitacoes_items', true) AS licitacoes_items \gset

DO $test$
DECLARE
 owner text:=encode(gen_random_bytes(32),'hex');
 member uuid:=gen_random_uuid();
 other text:=current_setting('test.coach_other');
 authority record;
 card uuid:=gen_random_uuid();
 started timestamptz:=date_trunc('minute',clock_timestamp())-interval '2 days';
 program uuid;
 notebook uuid:=gen_random_uuid();
 material record;
 wrong_option text;
 overview jsonb;
 topic jsonb;
 key text;
BEGIN
 ASSERT has_function_privilege('web_test','workspace.agents_overview(text,text)','EXECUTE');
 ASSERT NOT has_table_privilege('web_test','workspace.coach_decision','SELECT');
 -- A fresh learner in the owner's tenant, so no earlier fixture adds evidence.
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(current_setting('test.coach_owner'),false);
 INSERT INTO identity.membership(tenant_id,user_id) VALUES(authority.tenant_id,member);
 INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at)
 VALUES(digest(owner,'sha256'),authority.tenant_id,member,clock_timestamp()+interval '1 hour');
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(owner,false);
 ASSERT authority.status='authorized' AND authority.learner_id=member;
 SELECT public_id INTO STRICT program FROM catalog.program WHERE program_id='concurso-analista-ti';

 -- One review session: 30 recalled reviews in the first 40 minutes, then
 -- 25 reviews of which 12 are recalled.
 INSERT INTO memory.card(id,tenant_id,learner_id,edition_id,question,answer,target)
 SELECT card,authority.tenant_id,authority.learner_id,edition_id,'Coach fixture','Answer',0.9
 FROM content.lesson LIMIT 1;
 INSERT INTO memory.review(card_id,sequence,rating,reviewed_at,elapsed_days,target,stability,
  stability_fast,difficulty,interval_days,due_at,scheduler,parameters)
 SELECT card,n,CASE WHEN n<=30 OR n%2=0 THEN 3 ELSE 1 END,
  started+CASE WHEN n<=30 THEN n-1 ELSE n+10 END*interval '1 minute',
  0,0.9,1,1,5,1,started+interval '1 day','fixture',ARRAY[0.1]::real[]
 FROM generate_series(1,55) AS n;

 SET LOCAL ROLE web_test;
 overview:=workspace.agents_overview(owner,'pt-BR');
 ASSERT overview->>'status'='ok' AND (overview->>'coach_enabled')::boolean, overview::text;
 ASSERT overview->'evidence'->'early'=jsonb_build_object('reviews',30,'recalled',30), overview::text;
 ASSERT overview->'evidence'->'late'=jsonb_build_object('reviews',25,'recalled',12), overview::text;
 ASSERT (SELECT sum((value->>'reviews')::integer) FROM jsonb_array_elements(overview->'evidence'->'hours') AS h(value))=55;
 ASSERT overview->'evidence'->'image'=jsonb_build_object('reviews',0,'recalled',0)
  AND (overview->'evidence'->'text'->>'reviews')::integer=55;
 ASSERT jsonb_array_length(overview->'evidence'->'mistakes')=0;

 -- Three wrong answers on one topic within 14 days.
 ASSERT assessment.create_question_notebook(owner,notebook,program,'2026.1','pt-BR',
  NULL,'licitacoes',false,10)->>'status'='created';
 FOR ordinal IN 1..3 LOOP
  SELECT * INTO STRICT material FROM assessment.lock_notebook_item(owner,notebook,ordinal);
  SELECT option->>'id' INTO STRICT wrong_option FROM jsonb_array_elements(material.options) AS o(option)
  WHERE option->>'id'<>material.correct_option_id LIMIT 1;
  ASSERT assessment.record_notebook_answer(owner,notebook,ordinal,wrong_option,'guess','wrong',
   material.incorrect_feedback)='recorded';
 END LOOP;
 overview:=workspace.agents_overview(owner,'pt-BR');
 topic:=overview->'evidence'->'mistakes'->0;
 ASSERT topic->>'program'=program::text AND topic->>'objective'='licitacoes'
  AND (topic->>'wrong')::integer=3 AND (topic->>'items')::integer=current_setting('test.licitacoes_items')::integer,
  topic::text;
 ASSERT topic->>'title' LIKE 'Licitações%';
 ASSERT jsonb_array_length(workspace.agents_overview(other,'pt-BR')->'evidence'->'mistakes')=0,
  'evidence is private';

 key:=format('repeated-mistakes:%s:2026.1:licitacoes',program);
 ASSERT workspace.decide_coach_insight(owner,'repeated-mistakes:bad','applied')='invalid';
 ASSERT workspace.decide_coach_insight(owner,key,'maybe')='invalid';
 ASSERT workspace.decide_coach_insight(owner,key,'dismissed')='recorded';
 ASSERT workspace.decide_coach_insight(owner,key,'applied')='recorded', 'a later decision replaces it';
 overview:=workspace.agents_overview(owner,'pt-BR');
 ASSERT overview->'decisions'->0->>'key'=key AND overview->'decisions'->0->>'decision'='applied';
 ASSERT EXISTS(SELECT FROM jsonb_array_elements(overview->'activity') AS a(event)
  WHERE event->>'kind'='coach' AND event->>'subject' LIKE 'Licitações%');
 ASSERT EXISTS(SELECT FROM jsonb_array_elements(overview->'activity') AS a(event)
  WHERE event->>'kind'='notebook');
 ASSERT jsonb_array_length(workspace.agents_overview(other,'pt-BR')->'decisions')=0;

 ASSERT workspace.set_coach_fact_hidden(owner,'session-length',true)='recorded';
 ASSERT workspace.set_coach_fact_hidden(owner,'session-length',true)='recorded';
 ASSERT workspace.set_coach_fact_hidden(owner,'favourite-colour',true)='invalid';
 ASSERT workspace.agents_overview(owner,'pt-BR')->'hidden_facts'='["session-length"]'::jsonb;
 ASSERT workspace.set_coach_fact_hidden(owner,'session-length',false)='recorded';
 ASSERT workspace.set_coach_fact_hidden(owner,'images',true)='recorded';

 -- Switching the coach off stops reading evidence and forgets decisions.
 ASSERT workspace.set_coach_enabled(owner,false)='recorded';
 overview:=workspace.agents_overview(owner,'pt-BR');
 ASSERT NOT (overview->>'coach_enabled')::boolean AND overview->'evidence'='{}'::jsonb
  AND jsonb_array_length(overview->'decisions')=0
  AND jsonb_array_length(overview->'hidden_facts')=0, overview::text;
 ASSERT workspace.set_coach_enabled(owner,true)='recorded';
 ASSERT (workspace.agents_overview(owner,'pt-BR')->'evidence'->'late'->>'reviews')::integer=25;
 RESET ROLE;
END
$test$;
ROLLBACK;
