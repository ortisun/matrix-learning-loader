BEGIN;

-- ADR 0026: recordings for the speaking coach. The learner consents to send
-- each recording to the transcription model. The audio is kept only until
-- the transcription finishes (or fails); then only the timed words remain.
CREATE TABLE workspace.speech_recording (
 recording_id uuid PRIMARY KEY,
 tenant_id uuid NOT NULL,
 learner_id uuid NOT NULL,
 title text NOT NULL CHECK(length(btrim(title)) BETWEEN 1 AND 200 AND title=btrim(title)),
 locale text NOT NULL CHECK(locale IN ('en-US','pt-BR')),
 content_type text NOT NULL CHECK(content_type IN
  ('audio/webm','audio/ogg','audio/mp4','audio/mpeg','audio/wav','audio/x-wav','audio/x-m4a')),
 audio bytea CHECK(audio IS NULL OR octet_length(audio) BETWEEN 1 AND 10485760),
 audio_bytes integer NOT NULL CHECK(audio_bytes BETWEEN 1 AND 10485760),
 provider_model text NOT NULL CHECK(provider_model='whisper-1'),
 consented_at timestamptz NOT NULL,
 state text NOT NULL DEFAULT 'queued' CHECK(state IN ('queued','leased','completed','failed')),
 attempts smallint NOT NULL DEFAULT 0 CHECK(attempts BETWEEN 0 AND 2),
 lease_id uuid,
 lease_expires_at timestamptz,
 words jsonb CHECK(words IS NULL OR (jsonb_typeof(words)='array' AND octet_length(words::text)<=2097152)),
 transcript text CHECK(transcript IS NULL OR length(transcript)<=100000),
 duration_seconds real CHECK(duration_seconds IS NULL OR duration_seconds BETWEEN 0 AND 3600),
 failure text CHECK(failure IS NULL OR failure IN ('provider_unavailable','invalid_output')),
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 finished_at timestamptz,
 FOREIGN KEY(tenant_id,learner_id) REFERENCES identity.membership(tenant_id,user_id) ON DELETE CASCADE,
 CHECK((state IN ('queued','leased'))=(audio IS NOT NULL)),
 CHECK((state='completed')=(words IS NOT NULL AND transcript IS NOT NULL AND duration_seconds IS NOT NULL)),
 CHECK((state='failed')=(failure IS NOT NULL)),
 CHECK((state='leased')=(lease_id IS NOT NULL AND lease_expires_at IS NOT NULL))
);
CREATE INDEX speech_recording_owner ON workspace.speech_recording(tenant_id,learner_id,created_at DESC);
CREATE INDEX speech_recording_queue ON workspace.speech_recording(created_at) WHERE state IN ('queued','leased');
REVOKE ALL ON workspace.speech_recording FROM PUBLIC;

-- Queue a recording. The request id makes a repeated upload harmless; a
-- learner has at most one recording waiting at a time.
CREATE FUNCTION workspace.submit_speech_recording(session_token text,request_id uuid,requested_title text,
 requested_locale text,requested_type text,recorded bytea)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; existing workspace.speech_recording%ROWTYPE;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,true);
 IF authority.status='restricted' THEN RETURN 'restricted'; END IF;
 IF authority.status<>'authorized' THEN RETURN 'unauthenticated'; END IF;
 IF request_id IS NULL OR recorded IS NULL OR octet_length(recorded) NOT BETWEEN 1 AND 10485760
  OR requested_title IS NULL OR length(btrim(requested_title)) NOT BETWEEN 1 AND 200
  OR requested_locale IS NULL OR requested_locale NOT IN ('en-US','pt-BR')
  OR requested_type IS NULL OR requested_type NOT IN
   ('audio/webm','audio/ogg','audio/mp4','audio/mpeg','audio/wav','audio/x-wav','audio/x-m4a') THEN
  RETURN 'invalid';
 END IF;
 PERFORM pg_advisory_xact_lock(hashtextextended(authority.learner_id::text,114));
 SELECT * INTO existing FROM workspace.speech_recording AS recording WHERE recording.recording_id=request_id;
 IF FOUND THEN
  RETURN CASE WHEN (existing.tenant_id,existing.learner_id)=(authority.tenant_id,authority.learner_id)
   THEN 'replayed' ELSE 'conflict' END;
 END IF;
 IF EXISTS(SELECT FROM workspace.speech_recording AS waiting
  WHERE (waiting.tenant_id,waiting.learner_id)=(authority.tenant_id,authority.learner_id)
   AND waiting.state IN ('queued','leased')) THEN RETURN 'busy'; END IF;
 INSERT INTO workspace.speech_recording(recording_id,tenant_id,learner_id,title,locale,content_type,audio,
  audio_bytes,provider_model,consented_at)
 VALUES(request_id,authority.tenant_id,authority.learner_id,btrim(requested_title),requested_locale,requested_type,
  recorded,octet_length(recorded),'whisper-1',clock_timestamp());
 RETURN 'created';
END
$function$;

-- The learner's recordings, newest first, without audio.
CREATE FUNCTION workspace.speech_recordings(session_token text)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,false);
 IF authority.status='restricted' THEN RETURN jsonb_build_object('status','restricted'); END IF;
 IF authority.status<>'authorized' THEN RETURN jsonb_build_object('status','unauthenticated'); END IF;
 RETURN jsonb_build_object('status','ok','recordings',(SELECT coalesce(jsonb_agg(jsonb_build_object(
   'recording',recording.recording_id,'title',recording.title,'locale',recording.locale,'state',recording.state,
   'duration_seconds',recording.duration_seconds,'created_at',recording.created_at) ORDER BY recording.created_at DESC),'[]'::jsonb)
  FROM (SELECT * FROM workspace.speech_recording AS own
   WHERE (own.tenant_id,own.learner_id)=(authority.tenant_id,authority.learner_id)
   ORDER BY own.created_at DESC LIMIT 20) AS recording));
END
$function$;

CREATE FUNCTION workspace.read_speech_recording(session_token text,requested_recording uuid)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; answer jsonb;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,false);
 IF authority.status='restricted' THEN RETURN jsonb_build_object('status','restricted'); END IF;
 IF authority.status<>'authorized' THEN RETURN jsonb_build_object('status','unauthenticated'); END IF;
 SELECT jsonb_build_object('status','ok','recording',recording.recording_id,'title',recording.title,
  'locale',recording.locale,'state',recording.state,'words',recording.words,'transcript',recording.transcript,
  'duration_seconds',recording.duration_seconds,'failure',recording.failure,'provider_model',recording.provider_model,
  'created_at',recording.created_at)
 INTO answer FROM workspace.speech_recording AS recording
 WHERE recording.recording_id=requested_recording
  AND (recording.tenant_id,recording.learner_id)=(authority.tenant_id,authority.learner_id);
 RETURN coalesce(answer,jsonb_build_object('status','not_found'));
END
$function$;

CREATE FUNCTION workspace.delete_speech_recording(session_token text,requested_recording uuid)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,true);
 IF authority.status='restricted' THEN RETURN 'restricted'; END IF;
 IF authority.status<>'authorized' THEN RETURN 'unauthenticated'; END IF;
 DELETE FROM workspace.speech_recording AS recording
 WHERE recording.recording_id=requested_recording
  AND (recording.tenant_id,recording.learner_id)=(authority.tenant_id,authority.learner_id);
 RETURN CASE WHEN FOUND THEN 'deleted' ELSE 'not_found' END;
END
$function$;

-- The worker claims the oldest waiting recording, or one whose lease lapsed.
CREATE FUNCTION workspace.claim_speech_transcription()
RETURNS TABLE(recording_id uuid,lease_id uuid,locale text,content_type text,audio bytea)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE claimed workspace.speech_recording%ROWTYPE; lease uuid:=gen_random_uuid();
BEGIN
 UPDATE workspace.speech_recording AS recording SET state='failed',failure='provider_unavailable',audio=NULL,
  lease_id=NULL,lease_expires_at=NULL,finished_at=clock_timestamp()
 WHERE recording.state='leased' AND recording.lease_expires_at<clock_timestamp() AND recording.attempts>=2;
 SELECT * INTO claimed FROM workspace.speech_recording AS recording
 WHERE (recording.state='queued' OR (recording.state='leased' AND recording.lease_expires_at<clock_timestamp()))
  AND recording.attempts<2
 ORDER BY recording.created_at FOR UPDATE SKIP LOCKED LIMIT 1;
 IF NOT FOUND THEN RETURN; END IF;
 UPDATE workspace.speech_recording SET state='leased',attempts=attempts+1,lease_id=lease,
  lease_expires_at=clock_timestamp()+interval '5 minutes'
 WHERE speech_recording.recording_id=claimed.recording_id;
 RETURN QUERY SELECT claimed.recording_id,lease,claimed.locale,claimed.content_type,claimed.audio;
END
$function$;

-- Record the transcription under its lease and drop the audio. A provider
-- failure is retried once; anything else fails the recording.
CREATE FUNCTION workspace.finish_speech_transcription(requested_recording uuid,requested_lease uuid,
 outcome text,timed_words jsonb,full_text text,duration real)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE target workspace.speech_recording%ROWTYPE;
BEGIN
 SELECT * INTO target FROM workspace.speech_recording AS recording
 WHERE recording.recording_id=requested_recording AND recording.lease_id=requested_lease
  AND recording.state='leased'
 FOR UPDATE;
 IF NOT FOUND THEN RETURN false; END IF;
 IF outcome='completed' THEN
  IF timed_words IS NULL OR jsonb_typeof(timed_words)<>'array' OR full_text IS NULL OR duration IS NULL
   OR duration NOT BETWEEN 0 AND 3600
   OR EXISTS(SELECT FROM jsonb_array_elements(timed_words) AS w(word)
    WHERE jsonb_typeof(word->'word')<>'string' OR jsonb_typeof(word->'start')<>'number'
     OR jsonb_typeof(word->'end')<>'number') THEN
   RETURN false;
  END IF;
  UPDATE workspace.speech_recording SET state='completed',words=timed_words,transcript=full_text,
   duration_seconds=duration,audio=NULL,lease_id=NULL,lease_expires_at=NULL,finished_at=clock_timestamp()
  WHERE speech_recording.recording_id=target.recording_id;
 ELSIF outcome='provider_unavailable' AND target.attempts<2 THEN
  UPDATE workspace.speech_recording SET state='queued',lease_id=NULL,lease_expires_at=NULL
  WHERE speech_recording.recording_id=target.recording_id;
 ELSIF outcome IN ('provider_unavailable','invalid_output') THEN
  UPDATE workspace.speech_recording SET state='failed',failure=outcome,audio=NULL,lease_id=NULL,
   lease_expires_at=NULL,finished_at=clock_timestamp()
  WHERE speech_recording.recording_id=target.recording_id;
 ELSE
  RETURN false;
 END IF;
 RETURN true;
END
$function$;

REVOKE ALL ON FUNCTION
 workspace.submit_speech_recording(text,uuid,text,text,text,bytea),
 workspace.speech_recordings(text),
 workspace.read_speech_recording(text,uuid),
 workspace.delete_speech_recording(text,uuid),
 workspace.claim_speech_transcription(),
 workspace.finish_speech_transcription(uuid,uuid,text,jsonb,text,real)
FROM PUBLIC;

COMMIT;
