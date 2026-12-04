\set ON_ERROR_STOP on
-- ADR 0026: recordings are private, wait one at a time, keep their audio only
-- until transcription finishes, and accept only well-formed word timings
-- under the worker's lease.
BEGIN;
SELECT set_config('test.speech_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.speech_other', :'other_token', true) AS other_token \gset

DO $test$
DECLARE
 owner text:=current_setting('test.speech_owner');
 other text:=current_setting('test.speech_other');
 first uuid:=gen_random_uuid();
 second uuid:=gen_random_uuid();
 claimed record;
 words jsonb:='[{"word":"então","start":0.0,"end":0.3},{"word":"o","start":0.4,"end":0.5}]';
BEGIN
 ASSERT has_function_privilege('web_test','workspace.submit_speech_recording(text,uuid,text,text,text,bytea)','EXECUTE');
 ASSERT NOT has_function_privilege('web_test','workspace.claim_speech_transcription()','EXECUTE');
 ASSERT NOT has_table_privilege('web_test','workspace.speech_recording','SELECT');
 SET LOCAL ROLE web_test;
 ASSERT workspace.submit_speech_recording(owner,first,'Fala','pt-BR','text/plain','\x01')='invalid';
 ASSERT workspace.submit_speech_recording(owner,first,' ','pt-BR','audio/webm','\x01')='invalid';
 ASSERT workspace.submit_speech_recording(owner,first,'Fala','pt-BR','audio/webm','\x0102')='created';
 ASSERT workspace.submit_speech_recording(owner,first,'Fala','pt-BR','audio/webm','\x0102')='replayed';
 ASSERT workspace.submit_speech_recording(owner,second,'Outra','pt-BR','audio/webm','\x03')='busy',
  'one recording waits at a time';
 ASSERT workspace.submit_speech_recording(other,first,'Fala','pt-BR','audio/webm','\x01')='conflict';
 ASSERT jsonb_array_length(workspace.speech_recordings(other)->'recordings')=0, 'recordings are private';
 ASSERT workspace.read_speech_recording(other,first)->>'status'='not_found';
 ASSERT workspace.speech_recordings(owner)->'recordings'->0->>'state'='queued';
 ASSERT NOT (workspace.speech_recordings(owner)->'recordings'->0 ? 'audio'), 'listings never carry audio';
 RESET ROLE;

 SET LOCAL ROLE speech_worker_test;
 SELECT * INTO STRICT claimed FROM workspace.claim_speech_transcription();
 ASSERT claimed.recording_id=first AND claimed.audio='\x0102'::bytea AND claimed.locale='pt-BR';
 ASSERT NOT EXISTS(SELECT FROM workspace.claim_speech_transcription()), 'a leased recording is not claimed twice';
 ASSERT NOT workspace.finish_speech_transcription(first,gen_random_uuid(),'completed',words,'então o',1.0),
  'only the lease holder finishes';
 ASSERT NOT workspace.finish_speech_transcription(first,claimed.lease_id,'completed',
  '[{"word":"então","start":"0"}]',text 'então',1.0), 'word timings must be numbers';
 ASSERT workspace.finish_speech_transcription(first,claimed.lease_id,'provider_unavailable',NULL,NULL,NULL);
 SELECT * INTO STRICT claimed FROM workspace.claim_speech_transcription();
 ASSERT workspace.finish_speech_transcription(first,claimed.lease_id,'completed',words,'então o',1.0);
 RESET ROLE;
 ASSERT (SELECT audio IS NULL AND state='completed' FROM workspace.speech_recording WHERE recording_id=first),
  'the audio is dropped once transcribed';

 SET LOCAL ROLE web_test;
 ASSERT workspace.read_speech_recording(owner,first)->'words'=words;
 ASSERT workspace.submit_speech_recording(owner,second,'Outra','en-US','audio/ogg','\x03')='created';
 RESET ROLE;
 SET LOCAL ROLE speech_worker_test;
 SELECT * INTO STRICT claimed FROM workspace.claim_speech_transcription();
 ASSERT workspace.finish_speech_transcription(second,claimed.lease_id,'invalid_output',NULL,NULL,NULL);
 RESET ROLE;
 ASSERT (SELECT audio IS NULL AND state='failed' AND failure='invalid_output'
  FROM workspace.speech_recording WHERE recording_id=second), 'a failed recording drops its audio too';

 SET LOCAL ROLE web_test;
 ASSERT workspace.delete_speech_recording(other,first)='not_found';
 ASSERT workspace.delete_speech_recording(owner,first)='deleted';
 ASSERT workspace.read_speech_recording(owner,first)->>'status'='not_found';
 RESET ROLE;
END
$test$;
ROLLBACK;
