\set ON_ERROR_STOP on
-- ADR 0027: conversation sessions are private, pin their model, queue one
-- turn at a time, drop recordings once a turn finishes, feed earlier
-- exchanges to the worker and turn a correction into one flashcard.
BEGIN;
SELECT set_config('test.talk_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.talk_other', :'other_token', true) AS other_token \gset

DO $test$
DECLARE
 owner text:=current_setting('test.talk_owner');
 other text:=current_setting('test.talk_other');
 talk uuid:=gen_random_uuid();
 first uuid:=gen_random_uuid();
 second uuid:=gen_random_uuid();
 third uuid:=gen_random_uuid();
 card_id uuid:=gen_random_uuid();
 claimed record;
 reply jsonb:='{"reply":"Nice. What did you change?","reply_translation":"Legal. O que você mudou?",
  "correction":{"original":"I has","corrected":"I have","explanation":"Use have com I."},
  "vocabulary":[{"term":"rollout","meaning":"implantação gradual"}]}';
 plain jsonb:='{"reply":"Great.","reply_translation":"Ótimo.","correction":null,"vocabulary":[]}';
BEGIN
 ASSERT has_function_privilege('web_test','workspace.submit_conversation_turn(text,uuid,uuid,text,text,bytea,boolean)','EXECUTE');
 ASSERT NOT has_function_privilege('web_test','workspace.claim_conversation_turn()','EXECUTE');
 ASSERT NOT has_function_privilege('conversation_worker_test','workspace.read_conversation(text,uuid)','EXECUTE');
 ASSERT NOT has_table_privilege('web_test','workspace.conversation_turn','SELECT');
 SET LOCAL ROLE web_test;
 ASSERT workspace.start_conversation(owner,talk,'job-interview','en-US','en-US','Hi','Oi','conversation-partner')='invalid',
  'the target and native languages differ';
 ASSERT workspace.start_conversation(owner,talk,'job-interview','en-US','pt-BR','Hi','Oi','missing-model')='unavailable';
 ASSERT workspace.start_conversation(owner,talk,'job-interview','en-US','pt-BR','Hi there.','Olá.','conversation-partner')='created';
 ASSERT workspace.start_conversation(owner,talk,'job-interview','en-US','pt-BR','Hi there.','Olá.','conversation-partner')='replayed';
 ASSERT workspace.start_conversation(other,talk,'job-interview','en-US','pt-BR','Hi there.','Olá.','conversation-partner')='conflict';
 ASSERT jsonb_array_length(workspace.conversations(other)->'sessions')=0, 'sessions are private';
 ASSERT workspace.read_conversation(other,talk)->>'status'='not_found';

 ASSERT workspace.submit_conversation_turn(owner,talk,first,'  ',NULL,NULL,false)='invalid';
 ASSERT workspace.submit_conversation_turn(owner,talk,first,NULL,'audio/webm','\x01',false)='invalid',
  'a recording needs consent';
 ASSERT workspace.submit_conversation_turn(owner,talk,first,NULL,'text/plain','\x01',true)='invalid';
 ASSERT workspace.submit_conversation_turn(owner,talk,first,'I has five years with Kubernetes.',NULL,NULL,false)='created';
 ASSERT workspace.submit_conversation_turn(owner,talk,first,'I has five years with Kubernetes.',NULL,NULL,false)='replayed';
 ASSERT workspace.submit_conversation_turn(owner,talk,second,'Another line',NULL,NULL,false)='busy',
  'one turn waits at a time';
 ASSERT workspace.submit_conversation_turn(other,talk,second,'Hijack',NULL,NULL,false)='not_found';
 RESET ROLE;

 SET LOCAL ROLE conversation_worker_test;
 SELECT * INTO STRICT claimed FROM workspace.claim_conversation_turn();
 ASSERT claimed.job->>'turn'=first::text AND claimed.job->>'input_kind'='text' AND claimed.audio IS NULL;
 ASSERT claimed.job->>'scenario'='job-interview' AND claimed.job->>'provider_model'<>'';
 ASSERT jsonb_array_length(claimed.job->'history')=0;
 ASSERT NOT EXISTS(SELECT FROM workspace.claim_conversation_turn()), 'a leased turn is not claimed twice';
 ASSERT NOT workspace.finish_conversation_turn(first,gen_random_uuid(),'completed',
  'I has five years with Kubernetes.',NULL,NULL,reply), 'only the lease holder finishes';
 ASSERT NOT workspace.finish_conversation_turn(first,(claimed.job->>'lease')::uuid,'completed',
  'Something else.',NULL,NULL,reply), 'a typed turn keeps the typed text';
 ASSERT NOT workspace.finish_conversation_turn(first,(claimed.job->>'lease')::uuid,'completed',
  'I has five years with Kubernetes.',NULL,NULL,'{"reply":"x"}'), 'the reply keeps its shape';
 ASSERT workspace.finish_conversation_turn(first,(claimed.job->>'lease')::uuid,'provider_unavailable',NULL,NULL,NULL,NULL);
 SELECT * INTO STRICT claimed FROM workspace.claim_conversation_turn();
 ASSERT workspace.finish_conversation_turn(first,(claimed.job->>'lease')::uuid,'completed',
  'I has five years with Kubernetes.',NULL,NULL,reply);
 RESET ROLE;

 SET LOCAL ROLE web_test;
 ASSERT workspace.read_conversation(owner,talk)->'turns'->0->'reply'->'correction'->>'corrected'='I have';
 ASSERT workspace.submit_conversation_turn(owner,talk,second,NULL,'audio/ogg','\x0102',true)='created';
 RESET ROLE;
 SET LOCAL ROLE conversation_worker_test;
 SELECT * INTO STRICT claimed FROM workspace.claim_conversation_turn();
 ASSERT claimed.audio='\x0102'::bytea AND claimed.job->>'content_type'='audio/ogg';
 ASSERT claimed.job->'history'->0->>'learner'='I has five years with Kubernetes.'
  AND claimed.job->'history'->0->>'partner'='Nice. What did you change?', 'earlier exchanges travel with the job';
 ASSERT NOT workspace.finish_conversation_turn(second,(claimed.job->>'lease')::uuid,'completed',
  'We moved to rollouts.',NULL,NULL,plain), 'a recorded turn carries its timing';
 ASSERT workspace.finish_conversation_turn(second,(claimed.job->>'lease')::uuid,'completed',
  'We moved to rollouts.','[{"word":"We","start":0,"end":0.2}]',2.5,plain);
 RESET ROLE;
 ASSERT (SELECT audio IS NULL AND state='completed' AND speech_seconds=2.5
  FROM workspace.conversation_turn WHERE turn_id=second), 'the audio is dropped once answered';

 SET LOCAL ROLE web_test;
 ASSERT memory.create_conversation_card(owner,second,card_id,'Q','A',90::smallint)='not_found', 'only corrections become cards';
 ASSERT memory.create_conversation_card(other,first,card_id,'Q','A',90::smallint)='not_found';
 ASSERT memory.create_conversation_card(owner,first,card_id,'Fix: I has','I have',50::smallint)='invalid';
 ASSERT memory.create_conversation_card(owner,first,card_id,'Fix: I has','I have',90::smallint)='created';
 ASSERT memory.create_conversation_card(owner,first,card_id,'Fix: I has','I have',90::smallint)='replayed';
 ASSERT memory.create_conversation_card(owner,first,gen_random_uuid(),'Fix: I has','I have',90::smallint)='conflict',
  'one card per correction';
 ASSERT workspace.read_conversation(owner,talk)->'turns'->0->>'card'=card_id::text;

 ASSERT workspace.submit_conversation_turn(owner,talk,third,NULL,'audio/webm','\x03',true)='created';
 ASSERT workspace.end_conversation(owner,talk)='ended';
 ASSERT workspace.end_conversation(owner,talk)='replayed';
 ASSERT workspace.submit_conversation_turn(owner,talk,gen_random_uuid(),'Late',NULL,NULL,false)='ended';
 RESET ROLE;
 ASSERT (SELECT audio IS NULL AND state='failed' FROM workspace.conversation_turn WHERE turn_id=third),
  'ending abandons a waiting recording';

 SET LOCAL ROLE web_test;
 ASSERT workspace.delete_conversation(other,talk)='not_found';
 ASSERT workspace.delete_conversation(owner,talk)='deleted';
 RESET ROLE;
 ASSERT NOT EXISTS(SELECT FROM workspace.conversation_turn WHERE session_id=talk);
 ASSERT NOT EXISTS(SELECT FROM memory.card WHERE id=card_id), 'deleting a session removes its cards';
END
$test$;
ROLLBACK;
