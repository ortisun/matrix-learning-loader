BEGIN;

-- ADR 0027: the conversation partner. A learner role-plays a scenario in a
-- target language; each turn is typed or recorded (with consent to send the
-- recording to whisper-1), and a pinned model replies with a translation, at
-- most one correction and a few useful words. Audio is kept only until the
-- turn finishes.
ALTER TABLE retrieval.generation_model_approval
 DROP CONSTRAINT generation_model_approval_prompt_policy_check,
 ADD CONSTRAINT generation_model_approval_prompt_policy_check
  CHECK(prompt_policy IN ('grounded-draft/1','laboratory-draft/1','essay-grading/1','conversation-partner/1'));

CREATE TABLE workspace.conversation_model (
 model_id text PRIMARY KEY CHECK(length(model_id) BETWEEN 1 AND 128 AND model_id=btrim(model_id)),
 provider text NOT NULL CHECK(provider IN ('ollama','openai')),
 provider_model text NOT NULL,
 provider_digest text NOT NULL CHECK(provider_digest ~ '^[0-9a-f]{64}$'),
 approval_id uuid NOT NULL UNIQUE,
 enabled boolean NOT NULL DEFAULT false,
 FOREIGN KEY(approval_id,provider_model,provider_digest)
  REFERENCES retrieval.generation_model_approval(approval_id,provider_model,provider_digest),
 CHECK(provider<>'openai' OR (
  provider_model ~ '^[a-z0-9][a-z0-9.-]*-[0-9]{4}-[0-9]{2}-[0-9]{2}$'
  AND provider_digest=encode(public.digest('openai-model:'||provider_model,'sha256'),'hex')))
);

CREATE FUNCTION workspace.protect_conversation_model()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
 IF TG_OP='DELETE' THEN
  RAISE EXCEPTION 'conversation model identity is reserved' USING ERRCODE='23514';
 END IF;
 IF TG_OP='UPDATE' AND (NEW.model_id,NEW.provider,NEW.provider_model,NEW.provider_digest,NEW.approval_id)
  IS DISTINCT FROM (OLD.model_id,OLD.provider,OLD.provider_model,OLD.provider_digest,OLD.approval_id) THEN
  RAISE EXCEPTION 'conversation model binding is immutable' USING ERRCODE='23514';
 END IF;
 IF NOT EXISTS(SELECT FROM retrieval.generation_model_approval AS approval
  WHERE approval.approval_id=NEW.approval_id AND approval.prompt_policy='conversation-partner/1') THEN
  RAISE EXCEPTION 'the conversation partner requires a conversation-partner approval'
   USING ERRCODE='23514',CONSTRAINT='conversation_model_policy';
 END IF;
 RETURN NEW;
END
$function$;
CREATE TRIGGER protect_conversation_model BEFORE INSERT OR UPDATE OR DELETE ON workspace.conversation_model
FOR EACH ROW EXECUTE FUNCTION workspace.protect_conversation_model();
REVOKE ALL ON workspace.conversation_model FROM PUBLIC;

-- A session pins its model when it starts. The scenario catalogue lives in
-- learning_domain::conversation; the opening line is stored as shown.
CREATE TABLE workspace.conversation_session (
 session_id uuid PRIMARY KEY,
 tenant_id uuid NOT NULL,
 learner_id uuid NOT NULL,
 scenario text NOT NULL CHECK(scenario ~ '^[a-z0-9-]{1,64}$'),
 target_locale text NOT NULL CHECK(target_locale IN ('en-US','pt-BR')),
 native_locale text NOT NULL CHECK(native_locale IN ('en-US','pt-BR')),
 opening text NOT NULL CHECK(length(btrim(opening)) BETWEEN 1 AND 800),
 opening_translation text NOT NULL CHECK(length(btrim(opening_translation)) BETWEEN 1 AND 1200),
 model_id text NOT NULL REFERENCES workspace.conversation_model(model_id),
 provider text NOT NULL,
 provider_model text NOT NULL,
 provider_digest text NOT NULL,
 started_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 ended_at timestamptz,
 UNIQUE(session_id,tenant_id,learner_id),
 FOREIGN KEY(tenant_id,learner_id) REFERENCES identity.membership(tenant_id,user_id) ON DELETE CASCADE,
 CHECK(target_locale<>native_locale),
 CHECK(ended_at IS NULL OR ended_at>=started_at)
);
CREATE INDEX conversation_session_owner ON workspace.conversation_session(tenant_id,learner_id,started_at DESC);
REVOKE ALL ON workspace.conversation_session FROM PUBLIC;

CREATE TABLE workspace.conversation_turn (
 turn_id uuid PRIMARY KEY,
 session_id uuid NOT NULL,
 tenant_id uuid NOT NULL,
 learner_id uuid NOT NULL,
 ordinal smallint NOT NULL CHECK(ordinal BETWEEN 1 AND 30),
 input_kind text NOT NULL CHECK(input_kind IN ('text','voice')),
 typed_text text CHECK(typed_text IS NULL OR length(btrim(typed_text)) BETWEEN 1 AND 2000),
 content_type text CHECK(content_type IS NULL OR content_type IN
  ('audio/webm','audio/ogg','audio/mp4','audio/mpeg','audio/wav','audio/x-wav','audio/x-m4a')),
 audio bytea CHECK(audio IS NULL OR octet_length(audio) BETWEEN 1 AND 10485760),
 consented_at timestamptz,
 state text NOT NULL DEFAULT 'queued' CHECK(state IN ('queued','leased','completed','failed')),
 attempts smallint NOT NULL DEFAULT 0 CHECK(attempts BETWEEN 0 AND 2),
 lease_id uuid,
 lease_expires_at timestamptz,
 learner_text text CHECK(learner_text IS NULL OR length(btrim(learner_text)) BETWEEN 1 AND 2000),
 words jsonb CHECK(words IS NULL OR (jsonb_typeof(words)='array' AND octet_length(words::text)<=524288)),
 speech_seconds real CHECK(speech_seconds IS NULL OR speech_seconds BETWEEN 0 AND 600),
 reply jsonb CHECK(reply IS NULL OR (jsonb_typeof(reply)='object' AND octet_length(reply::text)<=16384)),
 failure text CHECK(failure IS NULL OR failure IN ('provider_unavailable','invalid_output')),
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 finished_at timestamptz,
 UNIQUE(session_id,ordinal),
 UNIQUE(turn_id,tenant_id,learner_id),
 FOREIGN KEY(session_id,tenant_id,learner_id)
  REFERENCES workspace.conversation_session(session_id,tenant_id,learner_id) ON DELETE CASCADE,
 CHECK((input_kind='text')=(typed_text IS NOT NULL)),
 CHECK(input_kind='voice' OR (content_type IS NULL AND consented_at IS NULL AND audio IS NULL)),
 CHECK(input_kind='text' OR (content_type IS NOT NULL AND consented_at IS NOT NULL)),
 CHECK(input_kind='text' OR (state IN ('queued','leased'))=(audio IS NOT NULL)),
 CHECK((state='completed')=(learner_text IS NOT NULL AND reply IS NOT NULL)),
 CHECK((state='failed')=(failure IS NOT NULL)),
 CHECK((state='leased')=(lease_id IS NOT NULL AND lease_expires_at IS NOT NULL))
);
CREATE INDEX conversation_turn_queue ON workspace.conversation_turn(created_at) WHERE state IN ('queued','leased');
REVOKE ALL ON workspace.conversation_turn FROM PUBLIC;

-- Flashcards made from a correction keep the turn as their source.
ALTER TABLE memory.card
 ADD COLUMN conversation_turn_id uuid,
 DROP CONSTRAINT card_exact_source,
 ADD CONSTRAINT card_exact_source CHECK((edition_id IS NOT NULL)::integer+(mistake_entry_id IS NOT NULL)::integer
  +(conversation_turn_id IS NOT NULL)::integer=1),
 ADD CONSTRAINT card_conversation_owner FOREIGN KEY(conversation_turn_id,tenant_id,learner_id)
  REFERENCES workspace.conversation_turn(turn_id,tenant_id,learner_id) ON DELETE CASCADE;
CREATE INDEX card_conversation_cascade ON memory.card(conversation_turn_id,tenant_id,learner_id)
WHERE conversation_turn_id IS NOT NULL;

-- Start a session with an enabled model. The request id makes a repeated
-- form submission harmless.
CREATE FUNCTION workspace.start_conversation(session_token text,request_id uuid,requested_scenario text,
 requested_target text,requested_native text,requested_opening text,requested_translation text,requested_model text)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; existing workspace.conversation_session%ROWTYPE; model workspace.conversation_model%ROWTYPE;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,true);
 IF authority.status='restricted' THEN RETURN 'restricted'; END IF;
 IF authority.status<>'authorized' THEN RETURN 'unauthenticated'; END IF;
 IF request_id IS NULL OR requested_scenario IS NULL OR requested_scenario !~ '^[a-z0-9-]{1,64}$'
  OR requested_target IS NULL OR requested_target NOT IN ('en-US','pt-BR')
  OR requested_native IS NULL OR requested_native NOT IN ('en-US','pt-BR') OR requested_target=requested_native
  OR requested_opening IS NULL OR length(btrim(requested_opening)) NOT BETWEEN 1 AND 800
  OR requested_translation IS NULL OR length(btrim(requested_translation)) NOT BETWEEN 1 AND 1200 THEN
  RETURN 'invalid';
 END IF;
 PERFORM pg_advisory_xact_lock(hashtextextended(authority.learner_id::text,115));
 SELECT * INTO existing FROM workspace.conversation_session AS session WHERE session.session_id=request_id;
 IF FOUND THEN
  RETURN CASE WHEN (existing.tenant_id,existing.learner_id)=(authority.tenant_id,authority.learner_id)
   AND existing.scenario=requested_scenario THEN 'replayed' ELSE 'conflict' END;
 END IF;
 SELECT * INTO model FROM workspace.conversation_model AS candidate
 WHERE candidate.model_id=requested_model AND candidate.enabled;
 IF NOT FOUND THEN RETURN 'unavailable'; END IF;
 INSERT INTO workspace.conversation_session(session_id,tenant_id,learner_id,scenario,target_locale,native_locale,
  opening,opening_translation,model_id,provider,provider_model,provider_digest)
 VALUES(request_id,authority.tenant_id,authority.learner_id,requested_scenario,requested_target,requested_native,
  btrim(requested_opening),btrim(requested_translation),model.model_id,model.provider,model.provider_model,
  model.provider_digest);
 RETURN 'created';
END
$function$;

-- The learner's sessions, newest first.
CREATE FUNCTION workspace.conversations(session_token text)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,false);
 IF authority.status='restricted' THEN RETURN jsonb_build_object('status','restricted'); END IF;
 IF authority.status<>'authorized' THEN RETURN jsonb_build_object('status','unauthenticated'); END IF;
 RETURN jsonb_build_object('status','ok','sessions',(SELECT coalesce(jsonb_agg(jsonb_build_object(
   'session',session.session_id,'scenario',session.scenario,'target_locale',session.target_locale,
   'started_at',session.started_at,'ended',session.ended_at IS NOT NULL,
   'turns',(SELECT count(*) FROM workspace.conversation_turn AS turn
    WHERE turn.session_id=session.session_id AND turn.state='completed'))
   ORDER BY session.started_at DESC),'[]'::jsonb)
  FROM (SELECT * FROM workspace.conversation_session AS own
   WHERE (own.tenant_id,own.learner_id)=(authority.tenant_id,authority.learner_id)
   ORDER BY own.started_at DESC LIMIT 20) AS session));
END
$function$;

-- One session with its turns, without audio or timed words.
CREATE FUNCTION workspace.read_conversation(session_token text,requested_session uuid)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; answer jsonb;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,false);
 IF authority.status='restricted' THEN RETURN jsonb_build_object('status','restricted'); END IF;
 IF authority.status<>'authorized' THEN RETURN jsonb_build_object('status','unauthenticated'); END IF;
 SELECT jsonb_build_object('status','ok','session',session.session_id,'scenario',session.scenario,
  'target_locale',session.target_locale,'native_locale',session.native_locale,'opening',session.opening,
  'opening_translation',session.opening_translation,'provider_model',session.provider_model,
  'started_at',session.started_at,'ended_at',session.ended_at,
  'turns',(SELECT coalesce(jsonb_agg(jsonb_build_object('turn',turn.turn_id,'ordinal',turn.ordinal,
    'input_kind',turn.input_kind,'state',turn.state,'learner_text',turn.learner_text,
    'speech_seconds',turn.speech_seconds,'reply',turn.reply,'failure',turn.failure,
    'card',(SELECT card.id FROM memory.card AS card WHERE card.conversation_turn_id=turn.turn_id
     AND (card.tenant_id,card.learner_id)=(authority.tenant_id,authority.learner_id) LIMIT 1))
    ORDER BY turn.ordinal),'[]'::jsonb)
   FROM workspace.conversation_turn AS turn WHERE turn.session_id=session.session_id))
 INTO answer FROM workspace.conversation_session AS session
 WHERE session.session_id=requested_session
  AND (session.tenant_id,session.learner_id)=(authority.tenant_id,authority.learner_id);
 RETURN coalesce(answer,jsonb_build_object('status','not_found'));
END
$function$;

-- Queue a learner turn: typed text, or a recording the learner consented to
-- send for transcription. One turn waits at a time per session.
CREATE FUNCTION workspace.submit_conversation_turn(session_token text,requested_session uuid,request_id uuid,
 submitted_text text,requested_type text,recorded bytea,consented boolean)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; target workspace.conversation_session%ROWTYPE; existing workspace.conversation_turn%ROWTYPE;
 next_ordinal integer; kind text;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,true);
 IF authority.status='restricted' THEN RETURN 'restricted'; END IF;
 IF authority.status<>'authorized' THEN RETURN 'unauthenticated'; END IF;
 IF request_id IS NULL OR requested_session IS NULL THEN RETURN 'invalid'; END IF;
 IF submitted_text IS NOT NULL AND recorded IS NULL AND requested_type IS NULL THEN
  IF length(btrim(submitted_text)) NOT BETWEEN 1 AND 2000 THEN RETURN 'invalid'; END IF;
  kind:='text';
 ELSIF submitted_text IS NULL AND recorded IS NOT NULL AND consented IS TRUE
  AND octet_length(recorded) BETWEEN 1 AND 10485760 AND requested_type IN
   ('audio/webm','audio/ogg','audio/mp4','audio/mpeg','audio/wav','audio/x-wav','audio/x-m4a') THEN
  kind:='voice';
 ELSE
  RETURN 'invalid';
 END IF;
 PERFORM pg_advisory_xact_lock(hashtextextended(requested_session::text,115));
 SELECT * INTO existing FROM workspace.conversation_turn AS turn WHERE turn.turn_id=request_id;
 IF FOUND THEN
  RETURN CASE WHEN (existing.tenant_id,existing.learner_id)=(authority.tenant_id,authority.learner_id)
   AND existing.session_id=requested_session THEN 'replayed' ELSE 'conflict' END;
 END IF;
 SELECT * INTO target FROM workspace.conversation_session AS session
 WHERE session.session_id=requested_session
  AND (session.tenant_id,session.learner_id)=(authority.tenant_id,authority.learner_id)
 FOR UPDATE;
 IF NOT FOUND THEN RETURN 'not_found'; END IF;
 IF target.ended_at IS NOT NULL THEN RETURN 'ended'; END IF;
 IF EXISTS(SELECT FROM workspace.conversation_turn AS waiting
  WHERE waiting.session_id=requested_session AND waiting.state IN ('queued','leased')) THEN RETURN 'busy'; END IF;
 SELECT coalesce(max(turn.ordinal),0)+1 INTO next_ordinal FROM workspace.conversation_turn AS turn
 WHERE turn.session_id=requested_session;
 IF next_ordinal>30 THEN RETURN 'limit'; END IF;
 INSERT INTO workspace.conversation_turn(turn_id,session_id,tenant_id,learner_id,ordinal,input_kind,typed_text,
  content_type,audio,consented_at)
 VALUES(request_id,requested_session,authority.tenant_id,authority.learner_id,next_ordinal,kind,
  CASE WHEN kind='text' THEN btrim(submitted_text) END,
  CASE WHEN kind='voice' THEN requested_type END,
  CASE WHEN kind='voice' THEN recorded END,
  CASE WHEN kind='voice' THEN clock_timestamp() END);
 RETURN 'created';
END
$function$;

CREATE FUNCTION workspace.end_conversation(session_token text,requested_session uuid)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; target workspace.conversation_session%ROWTYPE;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,true);
 IF authority.status='restricted' THEN RETURN 'restricted'; END IF;
 IF authority.status<>'authorized' THEN RETURN 'unauthenticated'; END IF;
 SELECT * INTO target FROM workspace.conversation_session AS session
 WHERE session.session_id=requested_session
  AND (session.tenant_id,session.learner_id)=(authority.tenant_id,authority.learner_id)
 FOR UPDATE;
 IF NOT FOUND THEN RETURN 'not_found'; END IF;
 IF target.ended_at IS NOT NULL THEN RETURN 'replayed'; END IF;
 -- A turn still waiting is abandoned with its audio.
 UPDATE workspace.conversation_turn SET state='failed',failure='provider_unavailable',audio=NULL,
  lease_id=NULL,lease_expires_at=NULL,finished_at=clock_timestamp()
 WHERE conversation_turn.session_id=requested_session AND conversation_turn.state IN ('queued','leased');
 UPDATE workspace.conversation_session SET ended_at=clock_timestamp()
 WHERE conversation_session.session_id=requested_session;
 RETURN 'ended';
END
$function$;

CREATE FUNCTION workspace.delete_conversation(session_token text,requested_session uuid)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,true);
 IF authority.status='restricted' THEN RETURN 'restricted'; END IF;
 IF authority.status<>'authorized' THEN RETURN 'unauthenticated'; END IF;
 DELETE FROM workspace.conversation_session AS session
 WHERE session.session_id=requested_session
  AND (session.tenant_id,session.learner_id)=(authority.tenant_id,authority.learner_id);
 RETURN CASE WHEN FOUND THEN 'deleted' ELSE 'not_found' END;
END
$function$;

-- The worker claims the oldest waiting turn, or one whose lease lapsed, with
-- the session's pinned model and the earlier completed exchanges.
CREATE FUNCTION workspace.claim_conversation_turn()
RETURNS TABLE(job jsonb,audio bytea)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE claimed workspace.conversation_turn%ROWTYPE; session workspace.conversation_session%ROWTYPE;
 lease uuid:=gen_random_uuid();
BEGIN
 UPDATE workspace.conversation_turn AS turn SET state='failed',failure='provider_unavailable',audio=NULL,
  lease_id=NULL,lease_expires_at=NULL,finished_at=clock_timestamp()
 WHERE turn.state='leased' AND turn.lease_expires_at<clock_timestamp() AND turn.attempts>=2;
 SELECT * INTO claimed FROM workspace.conversation_turn AS turn
 WHERE (turn.state='queued' OR (turn.state='leased' AND turn.lease_expires_at<clock_timestamp()))
  AND turn.attempts<2
 ORDER BY turn.created_at FOR UPDATE SKIP LOCKED LIMIT 1;
 IF NOT FOUND THEN RETURN; END IF;
 SELECT * INTO STRICT session FROM workspace.conversation_session AS s WHERE s.session_id=claimed.session_id;
 UPDATE workspace.conversation_turn SET state='leased',attempts=attempts+1,lease_id=lease,
  lease_expires_at=clock_timestamp()+interval '5 minutes'
 WHERE conversation_turn.turn_id=claimed.turn_id;
 RETURN QUERY SELECT jsonb_build_object('turn',claimed.turn_id,'lease',lease,'scenario',session.scenario,
  'target_locale',session.target_locale,'input_kind',claimed.input_kind,'typed_text',claimed.typed_text,
  'content_type',claimed.content_type,'provider',session.provider,'provider_model',session.provider_model,
  'provider_digest',session.provider_digest,
  'history',(SELECT coalesce(jsonb_agg(jsonb_build_object('learner',earlier.learner_text,
    'partner',earlier.reply->>'reply') ORDER BY earlier.ordinal),'[]'::jsonb)
   FROM workspace.conversation_turn AS earlier
   WHERE earlier.session_id=claimed.session_id AND earlier.ordinal<claimed.ordinal AND earlier.state='completed')),
  claimed.audio;
END
$function$;

-- Record the turn under its lease and drop the audio. The reply was
-- validated by learning_domain::conversation; this checks its shape again.
CREATE FUNCTION workspace.finish_conversation_turn(requested_turn uuid,requested_lease uuid,outcome text,
 heard text,timed_words jsonb,spoken real,partner jsonb)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE target workspace.conversation_turn%ROWTYPE;
BEGIN
 SELECT * INTO target FROM workspace.conversation_turn AS turn
 WHERE turn.turn_id=requested_turn AND turn.lease_id=requested_lease AND turn.state='leased'
 FOR UPDATE;
 IF NOT FOUND THEN RETURN false; END IF;
 IF outcome='completed' THEN
  IF heard IS NULL OR length(btrim(heard)) NOT BETWEEN 1 AND 2000
   OR (target.input_kind='text' AND heard<>target.typed_text)
   OR (target.input_kind='voice' AND (timed_words IS NULL OR jsonb_typeof(timed_words)<>'array'
    OR spoken IS NULL OR spoken NOT BETWEEN 0 AND 600))
   OR (target.input_kind='text' AND (timed_words IS NOT NULL OR spoken IS NOT NULL))
   OR partner IS NULL OR jsonb_typeof(partner)<>'object'
   OR jsonb_typeof(partner->'reply')<>'string' OR jsonb_typeof(partner->'reply_translation')<>'string'
   OR jsonb_typeof(partner->'vocabulary')<>'array'
   OR NOT (partner ? 'correction') OR jsonb_typeof(partner->'correction') NOT IN ('null','object') THEN
   RETURN false;
  END IF;
  UPDATE workspace.conversation_turn SET state='completed',learner_text=btrim(heard),words=timed_words,
   speech_seconds=spoken,reply=partner,audio=NULL,lease_id=NULL,lease_expires_at=NULL,finished_at=clock_timestamp()
  WHERE conversation_turn.turn_id=target.turn_id;
 ELSIF outcome='provider_unavailable' AND target.attempts<2 THEN
  UPDATE workspace.conversation_turn SET state='queued',lease_id=NULL,lease_expires_at=NULL
  WHERE conversation_turn.turn_id=target.turn_id;
 ELSIF outcome IN ('provider_unavailable','invalid_output') THEN
  UPDATE workspace.conversation_turn SET state='failed',failure=outcome,audio=NULL,lease_id=NULL,
   lease_expires_at=NULL,finished_at=clock_timestamp()
  WHERE conversation_turn.turn_id=target.turn_id;
 ELSE
  RETURN false;
 END IF;
 RETURN true;
END
$function$;

-- A flashcard from the correction of a completed turn. The server builds the
-- card text with learning_domain::conversation::correction_card.
CREATE FUNCTION memory.create_conversation_card(session_token text,requested_turn uuid,requested_card uuid,
 card_question text,card_answer text,desired_retention smallint)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; turn workspace.conversation_turn%ROWTYPE; existing memory.card%ROWTYPE;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,true);
 IF authority.status='restricted' THEN RETURN 'restricted'; END IF;
 IF authority.status<>'authorized' THEN RETURN 'unauthenticated'; END IF;
 IF requested_turn IS NULL OR requested_card IS NULL OR card_question IS NULL OR card_answer IS NULL
  OR desired_retention IS NULL OR desired_retention NOT BETWEEN 70 AND 99
  OR length(btrim(card_question)) NOT BETWEEN 1 AND 8000
  OR length(btrim(card_answer)) NOT BETWEEN 1 AND 32000 THEN RETURN 'invalid'; END IF;
 PERFORM pg_advisory_xact_lock(hashtextextended(requested_card::text,115));
 SELECT * INTO turn FROM workspace.conversation_turn AS candidate
 WHERE candidate.turn_id=requested_turn
  AND (candidate.tenant_id,candidate.learner_id)=(authority.tenant_id,authority.learner_id)
  AND candidate.state='completed' AND jsonb_typeof(candidate.reply->'correction')='object'
 FOR KEY SHARE;
 IF NOT FOUND THEN RETURN 'not_found'; END IF;
 SELECT * INTO existing FROM memory.card AS card WHERE card.id=requested_card;
 IF FOUND THEN
  RETURN CASE WHEN existing.conversation_turn_id=requested_turn
   AND (existing.tenant_id,existing.learner_id)=(authority.tenant_id,authority.learner_id)
   AND existing.question=card_question AND existing.answer=card_answer THEN 'replayed' ELSE 'conflict' END;
 END IF;
 IF EXISTS(SELECT FROM memory.card AS card WHERE card.conversation_turn_id=requested_turn) THEN
  RETURN 'conflict';
 END IF;
 -- Row security hides other learners' cards, so an id taken by someone else
 -- shows up only as a conflict on insert.
 INSERT INTO memory.card(id,tenant_id,learner_id,edition_id,mistake_entry_id,conversation_turn_id,question,answer,target)
 VALUES(requested_card,authority.tenant_id,authority.learner_id,NULL,NULL,requested_turn,card_question,card_answer,
  desired_retention::real/100::real)
 ON CONFLICT(id) DO NOTHING RETURNING id INTO existing.id;
 RETURN CASE WHEN existing.id IS NULL THEN 'conflict' ELSE 'created' END;
END
$function$;

REVOKE ALL ON FUNCTION
 workspace.protect_conversation_model(),
 workspace.start_conversation(text,uuid,text,text,text,text,text,text),
 workspace.conversations(text),
 workspace.read_conversation(text,uuid),
 workspace.submit_conversation_turn(text,uuid,uuid,text,text,bytea,boolean),
 workspace.end_conversation(text,uuid),
 workspace.delete_conversation(text,uuid),
 workspace.claim_conversation_turn(),
 workspace.finish_conversation_turn(uuid,uuid,text,text,jsonb,real,jsonb),
 memory.create_conversation_card(text,uuid,uuid,text,text,smallint)
FROM PUBLIC;

COMMIT;
