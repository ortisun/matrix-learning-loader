BEGIN;

CREATE TABLE workspace.mistake_entry(
 entry_id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
 tenant_id uuid NOT NULL,learner_id uuid NOT NULL,
 source_kind text NOT NULL CHECK(source_kind IN ('practice','exam')),
 practice_attempt uuid REFERENCES assessment.response(attempt_id) ON DELETE CASCADE,
 exam_attempt uuid,
 source_ordinal integer NOT NULL CHECK(source_ordinal BETWEEN 1 AND 50),
 source_item_uuid uuid NOT NULL,source_locale text NOT NULL CHECK(source_locale IN ('en-US','pt-BR')),
 question text NOT NULL,selected_answer text NOT NULL,correct_answer text NOT NULL,
 feedback text,source_urls text[] NOT NULL DEFAULT ARRAY[]::text[],
 program_id text NOT NULL,curriculum_version text NOT NULL,objective_id text,
 item_id text NOT NULL,item_revision integer NOT NULL CHECK(item_revision>0),
 category text NOT NULL DEFAULT 'unclassified' CHECK(category IN
  ('unclassified','concept','interpretation','procedure','attention','other')),
 note text NOT NULL DEFAULT '' CHECK(length(note)<=4000),
 revision integer NOT NULL DEFAULT 1 CHECK(revision>0),
 saved_at timestamptz NOT NULL DEFAULT clock_timestamp(),evidence_at timestamptz NOT NULL,
 FOREIGN KEY(tenant_id,learner_id) REFERENCES identity.membership ON DELETE CASCADE,
 FOREIGN KEY(exam_attempt,source_ordinal) REFERENCES examination.attempt_item(attempt_id,ordinal) ON DELETE CASCADE,
 CHECK((source_kind='practice' AND practice_attempt IS NOT NULL AND exam_attempt IS NULL AND source_ordinal=1)
    OR (source_kind='exam' AND practice_attempt IS NULL AND exam_attempt IS NOT NULL))
);
CREATE UNIQUE INDEX one_practice_mistake ON workspace.mistake_entry(practice_attempt)
WHERE source_kind='practice';
CREATE UNIQUE INDEX one_exam_item_mistake ON workspace.mistake_entry(exam_attempt,source_ordinal)
WHERE source_kind='exam';
CREATE INDEX mistakes_by_owner ON workspace.mistake_entry(tenant_id,learner_id,saved_at DESC,entry_id DESC);

ALTER TABLE workspace.mistake_entry ENABLE ROW LEVEL SECURITY;
ALTER TABLE workspace.mistake_entry FORCE ROW LEVEL SECURITY;
CREATE POLICY own_mistake_entry ON workspace.mistake_entry USING(
 tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid
 AND learner_id=nullif(current_setting('learning.user',true),'')::uuid
);

CREATE FUNCTION workspace.protect_mistake_evidence()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $f$
BEGIN
 IF NEW.entry_id IS DISTINCT FROM OLD.entry_id OR NEW.tenant_id IS DISTINCT FROM OLD.tenant_id
  OR NEW.learner_id IS DISTINCT FROM OLD.learner_id OR NEW.source_kind IS DISTINCT FROM OLD.source_kind
  OR NEW.practice_attempt IS DISTINCT FROM OLD.practice_attempt OR NEW.exam_attempt IS DISTINCT FROM OLD.exam_attempt
  OR NEW.source_ordinal IS DISTINCT FROM OLD.source_ordinal OR NEW.source_item_uuid IS DISTINCT FROM OLD.source_item_uuid
  OR NEW.source_locale IS DISTINCT FROM OLD.source_locale OR NEW.question IS DISTINCT FROM OLD.question
  OR NEW.selected_answer IS DISTINCT FROM OLD.selected_answer OR NEW.correct_answer IS DISTINCT FROM OLD.correct_answer
  OR NEW.feedback IS DISTINCT FROM OLD.feedback OR NEW.source_urls IS DISTINCT FROM OLD.source_urls
  OR NEW.program_id IS DISTINCT FROM OLD.program_id OR NEW.curriculum_version IS DISTINCT FROM OLD.curriculum_version
  OR NEW.objective_id IS DISTINCT FROM OLD.objective_id OR NEW.item_id IS DISTINCT FROM OLD.item_id
  OR NEW.item_revision IS DISTINCT FROM OLD.item_revision OR NEW.saved_at IS DISTINCT FROM OLD.saved_at
  OR NEW.evidence_at IS DISTINCT FROM OLD.evidence_at THEN
  RAISE EXCEPTION 'mistake evidence is immutable' USING ERRCODE='55000';
 END IF;
 RETURN NEW;
END $f$;
CREATE TRIGGER protect_mistake_evidence BEFORE UPDATE ON workspace.mistake_entry
FOR EACH ROW EXECUTE FUNCTION workspace.protect_mistake_evidence();

CREATE FUNCTION workspace.mistake_authority(session_token text,write_access boolean)
RETURNS TABLE(status text,tenant_id uuid,learner_id uuid,expires_at timestamptz)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE p_tenant uuid;p_learner uuid;auth record;
BEGIN
 IF session_token IS NULL OR octet_length(session_token)<>64 OR session_token!~'^[0-9A-Fa-f]{64}$' THEN
  RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid,NULL::uuid,NULL::timestamptz;RETURN;
 END IF;
 SELECT s.tenant_id,s.user_id INTO p_tenant,p_learner FROM identity.session s
 WHERE s.token_hash=public.digest(session_token,'sha256') AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL;
 IF NOT FOUND THEN RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid,NULL::uuid,NULL::timestamptz;RETURN;END IF;
 PERFORM pg_advisory_xact_lock_shared(examination.learner_policy_key(p_learner));
 SELECT * INTO STRICT auth FROM examination.lock_learner_session(session_token,write_access);
 IF auth.status<>'authenticated' OR (auth.tenant_id,auth.learner_id) IS DISTINCT FROM (p_tenant,p_learner) THEN
  RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid,NULL::uuid,NULL::timestamptz;RETURN;
 END IF;
 IF EXISTS(SELECT FROM examination.active_strict_attempt(auth.learner_id)) THEN
  RETURN QUERY SELECT 'restricted'::text,auth.tenant_id,auth.learner_id,auth.expires_at;RETURN;
 END IF;
 -- Derive the transaction-local RLS scope from the verified session even when
 -- the migration owner runs with FORCE RLS and lacks BYPASSRLS.
 PERFORM set_config('learning.tenant',auth.tenant_id::text,true),
         set_config('learning.user',auth.learner_id::text,true);
 RETURN QUERY SELECT 'authorized'::text,auth.tenant_id,auth.learner_id,auth.expires_at;
END $f$;

CREATE FUNCTION workspace.capture_mistake(session_token text,source_kind text,source_attempt uuid,source_ordinal integer)
RETURNS TABLE(status text,entry_id uuid)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE auth record;existing uuid;made uuid;captured record;
BEGIN
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,true);
 IF auth.status='unauthenticated' THEN RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid;RETURN;
 ELSIF auth.status='restricted' THEN RETURN QUERY SELECT 'restricted'::text,NULL::uuid;RETURN;END IF;
 IF source_kind IS NULL OR source_kind NOT IN ('practice','exam') OR source_attempt IS NULL
  OR source_ordinal IS NULL OR source_ordinal NOT BETWEEN 1 AND 50
  OR (source_kind='practice' AND source_ordinal<>1) THEN
  RETURN QUERY SELECT 'invalid'::text,NULL::uuid;RETURN;
 END IF;
 PERFORM pg_advisory_xact_lock(hashtextextended(source_kind||':'||source_attempt::text||':'||source_ordinal::text,32));
 IF auth.expires_at<=clock_timestamp() THEN RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid;RETURN;END IF;
 SELECT e.entry_id INTO existing FROM workspace.mistake_entry e
 WHERE e.tenant_id=auth.tenant_id AND e.learner_id=auth.learner_id
  AND (($2='practice' AND e.practice_attempt=$3)
    OR ($2='exam' AND e.exam_attempt=$3 AND e.source_ordinal=$4));
 IF FOUND THEN
  IF auth.expires_at<=clock_timestamp() THEN RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid;
  ELSE RETURN QUERY SELECT 'replayed'::text,existing;END IF;RETURN;
 END IF;

 IF source_kind='practice' THEN
  SELECT a.id AS attempt_id,a.locale,i.item_uuid,i.stem,i.options,i.authoritative_references,
   a.program_id,a.curriculum_version,a.objective_id,a.item_id,a.revision,r.responded_at,
   r.result->>'selected_option_id' AS selected_id,r.result->>'correct_option_id' AS correct_id,
   r.result->'feedback'->>'message' AS feedback,NULL::text AS selected_answer,NULL::text AS correct_answer
  INTO captured
  FROM assessment.attempt a JOIN assessment.response r ON r.attempt_id=a.id
  JOIN assessment.item_version i USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
  WHERE a.id=source_attempt AND a.tenant_id=auth.tenant_id AND a.learner_id=auth.learner_id
   AND jsonb_typeof(r.result)='object' AND r.result->>'policy'='single-choice-exact/1'
   AND r.result->>'score'='0' AND r.result->>'maximum'='1'
   AND r.result->>'prompt_id'=a.item_id
   AND r.answer->>'choice_id'=r.result->>'selected_option_id'
   AND jsonb_typeof(r.result->'selected_option_id')='string'
   AND jsonb_typeof(r.result->'correct_option_id')='string'
   AND r.result->'feedback'->>'outcome'='incorrect'
  FOR SHARE OF a,r,i;
  IF NOT FOUND THEN RETURN QUERY SELECT 'not_found'::text,NULL::uuid;RETURN;END IF;
  SELECT option->>'text' INTO captured.selected_answer
  FROM jsonb_array_elements(captured.options) x(option) WHERE option->>'id'=captured.selected_id;
  SELECT option->>'text' INTO captured.correct_answer
  FROM jsonb_array_elements(captured.options) x(option) WHERE option->>'id'=captured.correct_id;
  IF captured.selected_answer IS NULL OR captured.correct_answer IS NULL
   OR captured.selected_id=captured.correct_id OR captured.feedback IS NULL THEN
   RETURN QUERY SELECT 'not_found'::text,NULL::uuid;RETURN;
  END IF;
  INSERT INTO workspace.mistake_entry(tenant_id,learner_id,source_kind,practice_attempt,source_ordinal,
   source_item_uuid,source_locale,question,selected_answer,correct_answer,feedback,source_urls,
   program_id,curriculum_version,objective_id,item_id,item_revision,evidence_at)
  VALUES(auth.tenant_id,auth.learner_id,'practice',source_attempt,1,captured.item_uuid,captured.locale,
   captured.stem,captured.selected_answer,captured.correct_answer,captured.feedback,captured.authoritative_references,
   captured.program_id,captured.curriculum_version,captured.objective_id,captured.item_id,captured.revision,captured.responded_at)
  RETURNING mistake_entry.entry_id INTO made;
 ELSE
  SELECT a.id AS attempt_id,a.locale,s.item_uuid,s.stem,result.result_item,
   v.authoritative_references,b.program_id,b.curriculum_version,v.objective_id,
   s.prompt_id AS item_id,s.prompt_revision AS revision,
   a.submitted_at
  INTO captured
  FROM examination.attempt a JOIN examination.attempt_item s ON s.attempt_id=a.id AND s.ordinal=source_ordinal
  JOIN examination.blueprint b ON b.id=a.blueprint_id
  CROSS JOIN LATERAL(SELECT value AS result_item FROM jsonb_array_elements(
   CASE WHEN jsonb_typeof(a.result->'items')='array' THEN a.result->'items' ELSE '[]'::jsonb END
  ) value WHERE value->>'ordinal'=source_ordinal::text LIMIT 1) result
  LEFT JOIN assessment.item_version v ON v.item_uuid=s.item_uuid
  WHERE a.id=source_attempt AND a.tenant_id=auth.tenant_id AND a.learner_id=auth.learner_id
   AND a.state='submitted' AND result.result_item->>'earned'='0'
   AND jsonb_typeof(result.result_item->'selected')='string'
   AND jsonb_typeof(result.result_item->'correct')='string'
  FOR SHARE OF a,s;
  IF NOT FOUND THEN RETURN QUERY SELECT 'not_found'::text,NULL::uuid;RETURN;END IF;
  INSERT INTO workspace.mistake_entry(tenant_id,learner_id,source_kind,exam_attempt,source_ordinal,
   source_item_uuid,source_locale,question,selected_answer,correct_answer,feedback,source_urls,
   program_id,curriculum_version,objective_id,item_id,item_revision,evidence_at)
  VALUES(auth.tenant_id,auth.learner_id,'exam',source_attempt,source_ordinal,captured.item_uuid,captured.locale,
   captured.stem,captured.result_item->>'selected',captured.result_item->>'correct',
   CASE WHEN jsonb_typeof(captured.result_item->'feedback')='string' THEN captured.result_item->>'feedback' ELSE NULL END,
   coalesce(captured.authoritative_references,ARRAY[]::text[]),captured.program_id,captured.curriculum_version,
   captured.objective_id,captured.item_id,captured.revision,captured.submitted_at)
  RETURNING mistake_entry.entry_id INTO made;
 END IF;
 IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session s
  WHERE s.token_hash=public.digest(session_token,'sha256') AND s.tenant_id=auth.tenant_id
   AND s.user_id=auth.learner_id AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL)
 THEN RAISE EXCEPTION 'expired' USING ERRCODE='P0032';END IF;
 RETURN QUERY SELECT 'created'::text,made;
EXCEPTION WHEN SQLSTATE 'P0032' THEN
 RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid;
END $f$;

CREATE FUNCTION workspace.list_mistakes(session_token text,after_entry_id uuid)
RETURNS TABLE(entry_id uuid,source_kind text,question text,category text,saved_at timestamptz)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE auth record;cursor_time timestamptz;
BEGIN
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,false);
 IF auth.status<>'authorized' THEN RAISE EXCEPTION 'error notebook access is not authorized' USING ERRCODE='42501';END IF;
 IF after_entry_id IS NOT NULL THEN
  SELECT e.saved_at INTO cursor_time FROM workspace.mistake_entry e
  WHERE e.entry_id=after_entry_id AND e.tenant_id=auth.tenant_id AND e.learner_id=auth.learner_id;
  IF NOT FOUND THEN RETURN;END IF;
 END IF;
 RETURN QUERY SELECT e.entry_id,e.source_kind,e.question,e.category,e.saved_at
 FROM workspace.mistake_entry e
 WHERE e.tenant_id=auth.tenant_id AND e.learner_id=auth.learner_id
  AND (after_entry_id IS NULL OR (e.saved_at,e.entry_id)<(cursor_time,after_entry_id))
 ORDER BY e.saved_at DESC,e.entry_id DESC LIMIT 31;
 IF auth.expires_at<=clock_timestamp() THEN RAISE EXCEPTION 'error notebook access is not authorized' USING ERRCODE='42501';END IF;
END $f$;

CREATE FUNCTION workspace.read_mistake(session_token text,requested_entry uuid)
RETURNS TABLE(entry_id uuid,source_kind text,source_attempt uuid,source_ordinal integer,source_locale text,
 question text,selected_answer text,correct_answer text,feedback text,source_urls text[],program_id text,
 curriculum_version text,objective_id text,item_id text,item_revision integer,category text,note text,
 revision integer,saved_at timestamptz,evidence_at timestamptz)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE auth record;
BEGIN
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,false);
 IF auth.status<>'authorized' THEN RAISE EXCEPTION 'error notebook access is not authorized' USING ERRCODE='42501';END IF;
 RETURN QUERY SELECT e.entry_id,e.source_kind,coalesce(e.practice_attempt,e.exam_attempt),e.source_ordinal,e.source_locale,
  e.question,e.selected_answer,e.correct_answer,e.feedback,e.source_urls,e.program_id,e.curriculum_version,
  e.objective_id,e.item_id,e.item_revision,e.category,e.note,e.revision,e.saved_at,e.evidence_at
 FROM workspace.mistake_entry e WHERE e.entry_id=requested_entry
  AND e.tenant_id=auth.tenant_id AND e.learner_id=auth.learner_id;
 IF auth.expires_at<=clock_timestamp() THEN RAISE EXCEPTION 'error notebook access is not authorized' USING ERRCODE='42501';END IF;
END $f$;

CREATE FUNCTION workspace.save_mistake(session_token text,requested_entry uuid,expected_revision integer,
 requested_category text,requested_note text)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE auth record;stored workspace.mistake_entry%ROWTYPE;outcome text;
BEGIN
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,true);
 IF auth.status='unauthenticated' THEN RETURN 'unauthenticated';ELSIF auth.status='restricted' THEN RETURN 'restricted';END IF;
 IF requested_entry IS NULL OR expected_revision IS NULL OR expected_revision<1
  OR requested_category IS NULL OR requested_category NOT IN
   ('unclassified','concept','interpretation','procedure','attention','other')
  OR requested_note IS NULL OR length(requested_note)>4000 THEN RETURN 'invalid';END IF;
 BEGIN
  SELECT e.* INTO stored FROM workspace.mistake_entry e WHERE e.entry_id=requested_entry
   AND e.tenant_id=auth.tenant_id AND e.learner_id=auth.learner_id FOR UPDATE;
  IF NOT FOUND THEN outcome:='not_found';
  ELSIF stored.category=requested_category AND stored.note=requested_note THEN outcome:='replayed';
  ELSIF stored.revision<>expected_revision THEN outcome:='stale';
  ELSE
   UPDATE workspace.mistake_entry e SET category=requested_category,note=requested_note,revision=e.revision+1
   WHERE e.entry_id=stored.entry_id;outcome:='saved';
  END IF;
  IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session s
   WHERE s.token_hash=public.digest(session_token,'sha256') AND s.tenant_id=auth.tenant_id
    AND s.user_id=auth.learner_id AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL)
  THEN RAISE EXCEPTION 'expired' USING ERRCODE='P0032';END IF;
 EXCEPTION WHEN SQLSTATE 'P0032' THEN RETURN 'unauthenticated';END;
 RETURN outcome;
END $f$;

REVOKE ALL ON workspace.mistake_entry FROM PUBLIC;
REVOKE ALL ON FUNCTION workspace.protect_mistake_evidence(),workspace.mistake_authority(text,boolean),
 workspace.capture_mistake(text,text,uuid,integer),workspace.list_mistakes(text,uuid),
 workspace.read_mistake(text,uuid),workspace.save_mistake(text,uuid,integer,text,text) FROM PUBLIC;

COMMIT;
