BEGIN;

ALTER TABLE workspace.mistake_entry
 DROP CONSTRAINT mistake_entry_source_kind_check,
 DROP CONSTRAINT mistake_entry_check,
 ADD COLUMN lab_attempt uuid REFERENCES simulation.submission(attempt_id) ON DELETE CASCADE,
 ADD COLUMN practical_result jsonb,
 ADD CONSTRAINT mistake_entry_source_kind_check CHECK(source_kind IN ('practice','exam','lab')),
 ADD CONSTRAINT mistake_entry_source_pointer CHECK(
  (source_kind='practice' AND practice_attempt IS NOT NULL AND exam_attempt IS NULL AND lab_attempt IS NULL AND source_ordinal=1)
  OR (source_kind='exam' AND practice_attempt IS NULL AND exam_attempt IS NOT NULL AND lab_attempt IS NULL)
  OR (source_kind='lab' AND practice_attempt IS NULL AND exam_attempt IS NULL AND lab_attempt IS NOT NULL AND source_ordinal=1)
 ),
 ADD CONSTRAINT mistake_entry_practical_result CHECK(
  (source_kind='lab' AND practical_result IS NOT NULL)
  OR (source_kind<>'lab' AND practical_result IS NULL)
 );

CREATE UNIQUE INDEX one_lab_mistake ON workspace.mistake_entry(lab_attempt)
WHERE source_kind='lab';

CREATE OR REPLACE FUNCTION workspace.protect_mistake_evidence()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $f$
BEGIN
 IF NEW.entry_id IS DISTINCT FROM OLD.entry_id OR NEW.tenant_id IS DISTINCT FROM OLD.tenant_id
  OR NEW.learner_id IS DISTINCT FROM OLD.learner_id OR NEW.source_kind IS DISTINCT FROM OLD.source_kind
  OR NEW.practice_attempt IS DISTINCT FROM OLD.practice_attempt OR NEW.exam_attempt IS DISTINCT FROM OLD.exam_attempt
  OR NEW.lab_attempt IS DISTINCT FROM OLD.lab_attempt OR NEW.practical_result IS DISTINCT FROM OLD.practical_result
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

CREATE FUNCTION workspace.read_mistake_with_practical(session_token text,requested_entry uuid)
RETURNS TABLE(entry_id uuid,source_kind text,source_attempt uuid,source_ordinal integer,source_locale text,
 question text,selected_answer text,correct_answer text,feedback text,source_urls text[],program_id text,
 curriculum_version text,objective_id text,item_id text,item_revision integer,category text,note text,
 revision integer,saved_at timestamptz,evidence_at timestamptz,practical_result jsonb)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE auth record;
BEGIN
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,false);
 IF auth.status<>'authorized' THEN RAISE EXCEPTION 'error notebook access is not authorized' USING ERRCODE='42501';END IF;
 RETURN QUERY SELECT e.entry_id,e.source_kind,coalesce(e.practice_attempt,e.exam_attempt,e.lab_attempt),
  e.source_ordinal,e.source_locale,e.question,e.selected_answer,e.correct_answer,e.feedback,e.source_urls,
  e.program_id,e.curriculum_version,e.objective_id,e.item_id,e.item_revision,e.category,e.note,e.revision,
  e.saved_at,e.evidence_at,e.practical_result
 FROM workspace.mistake_entry e WHERE e.entry_id=requested_entry
  AND e.tenant_id=auth.tenant_id AND e.learner_id=auth.learner_id;
 IF auth.expires_at<=clock_timestamp() THEN RAISE EXCEPTION 'error notebook access is not authorized' USING ERRCODE='42501';END IF;
END $f$;

CREATE OR REPLACE FUNCTION workspace.read_mistake(session_token text,requested_entry uuid)
RETURNS TABLE(entry_id uuid,source_kind text,source_attempt uuid,source_ordinal integer,source_locale text,
 question text,selected_answer text,correct_answer text,feedback text,source_urls text[],program_id text,
 curriculum_version text,objective_id text,item_id text,item_revision integer,category text,note text,
 revision integer,saved_at timestamptz,evidence_at timestamptz)
LANGUAGE sql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
 SELECT viewed.entry_id,viewed.source_kind,viewed.source_attempt,viewed.source_ordinal,
  viewed.source_locale,viewed.question,viewed.selected_answer,viewed.correct_answer,viewed.feedback,
  viewed.source_urls,viewed.program_id,viewed.curriculum_version,viewed.objective_id,viewed.item_id,
  viewed.item_revision,viewed.category,viewed.note,viewed.revision,viewed.saved_at,viewed.evidence_at
 FROM workspace.read_mistake_with_practical(session_token,requested_entry) viewed
$f$;

CREATE FUNCTION workspace.capture_lab_mistake(session_token text,requested_attempt uuid)
RETURNS TABLE(status text,entry_id uuid)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE auth record;existing uuid;made uuid;source record;criteria jsonb;
 score_value bigint;maximum_value bigint;version_value bigint;
 -- Match the Unicode whitespace boundary used by the Rust grade reader.
 path_whitespace constant text := E' \t\n\r\f' || chr(11) ||
  U&'\0085\00A0\1680\2000\2001\2002\2003\2004\2005\2006\2007\2008\2009\200A\2028\2029\202F\205F\3000';
BEGIN
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,true);
 IF auth.status='unauthenticated' THEN RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid;RETURN;
 ELSIF auth.status='restricted' THEN RETURN QUERY SELECT 'restricted'::text,NULL::uuid;RETURN;END IF;
 IF requested_attempt IS NULL THEN RETURN QUERY SELECT 'invalid'::text,NULL::uuid;RETURN;END IF;
 PERFORM pg_advisory_xact_lock(hashtextextended('lab:'||requested_attempt::text,33));
 IF auth.expires_at<=clock_timestamp() THEN RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid;RETURN;END IF;
 SELECT e.entry_id INTO existing FROM workspace.mistake_entry e
 WHERE e.tenant_id=auth.tenant_id AND e.learner_id=auth.learner_id
  AND e.source_kind='lab' AND e.lab_attempt=requested_attempt;
 IF FOUND THEN
  IF auth.expires_at<=clock_timestamp() THEN RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid;
  ELSE RETURN QUERY SELECT 'replayed'::text,existing;END IF;RETURN;
 END IF;

 SELECT a.scenario_id,a.specification,a.result,s.evidence,s.sealed_at,
  l.locale,l.source_urls,l.program_id,l.curriculum_version,l.objective_id
 INTO source
 FROM simulation.attempt a JOIN simulation.submission s ON s.attempt_id=a.id
 JOIN content.lesson l ON l.edition_id=a.edition_id
 WHERE a.id=requested_attempt AND a.tenant_id=auth.tenant_id AND a.learner_id=auth.learner_id
  AND a.state='completed'
 FOR SHARE OF a,s,l;
 IF NOT FOUND THEN RETURN QUERY SELECT 'not_found'::text,NULL::uuid;RETURN;END IF;

 IF jsonb_typeof(source.result) IS DISTINCT FROM 'object'
  OR jsonb_typeof(source.result->'score') IS DISTINCT FROM 'number'
  OR jsonb_typeof(source.result->'maximum') IS DISTINCT FROM 'number'
  OR source.result->>'score' !~ '^(0|[1-9][0-9]{0,9})$'
  OR source.result->>'maximum' !~ '^[1-9][0-9]{0,9}$'
  OR jsonb_typeof(source.result->'criteria') IS DISTINCT FROM 'array'
  OR jsonb_typeof(source.result->'evaluator') IS DISTINCT FROM 'string'
  OR length(source.result->>'evaluator') NOT BETWEEN 1 AND 128
  OR jsonb_typeof(source.evidence->'fingerprint') IS DISTINCT FROM 'string'
  OR source.evidence->>'fingerprint' !~ '^[0-9a-f]{64}$'
  OR source.evidence->>'fingerprint'<>encode(public.digest(source.specification::text,'sha256'),'hex')
  OR jsonb_typeof(source.evidence->'version') IS DISTINCT FROM 'number'
  OR source.evidence->>'version' !~ '^[1-9][0-9]{0,9}$'
  OR source.evidence->>'version' IS DISTINCT FROM source.specification->>'version'
  OR source.evidence->>'version' IS DISTINCT FROM source.result->>'version'
  OR jsonb_typeof(source.evidence->'scenario') IS DISTINCT FROM 'string'
  OR length(btrim(source.evidence->>'scenario')) NOT BETWEEN 1 AND 512
  OR source.evidence->>'scenario' IS DISTINCT FROM source.specification->>'id'
  OR source.evidence->>'scenario' IS DISTINCT FROM source.result->>'scenario'
  OR jsonb_typeof(source.specification->'title') IS DISTINCT FROM 'string'
  OR length(btrim(source.specification->>'title')) NOT BETWEEN 1 AND 512 THEN
  RETURN QUERY SELECT 'not_found'::text,NULL::uuid;RETURN;
 END IF;
 score_value:=(source.result->>'score')::bigint;maximum_value:=(source.result->>'maximum')::bigint;
 version_value:=(source.evidence->>'version')::bigint;
 IF jsonb_array_length(source.result->'criteria') NOT BETWEEN 1 AND 32
  OR version_value>2147483647 OR maximum_value>4294967295 OR score_value>4294967295
  OR score_value>=maximum_value OR EXISTS(
  SELECT FROM jsonb_array_elements(source.result->'criteria') WITH ORDINALITY c(value,ordinality)
  WHERE jsonb_typeof(value) IS DISTINCT FROM 'object'
   OR jsonb_typeof(value->'path') IS DISTINCT FROM 'string'
   OR octet_length(value->>'path') NOT BETWEEN 1 AND 1024
   OR value->>'path'<>btrim(value->>'path',path_whitespace)
   OR jsonb_typeof(value->'earned') IS DISTINCT FROM 'number'
   OR value->>'earned' !~ '^(0|[1-9][0-9]{0,9})$'
   OR jsonb_typeof(value->'possible') IS DISTINCT FROM 'number'
   OR value->>'possible' !~ '^[1-9][0-9]{0,9}$'
 ) THEN RETURN QUERY SELECT 'not_found'::text,NULL::uuid;RETURN;
 END IF;
 IF EXISTS(SELECT FROM jsonb_array_elements(source.result->'criteria') c(value)
           WHERE (value->>'earned')::bigint>4294967295
              OR (value->>'possible')::bigint>4294967295
              OR (value->>'earned')::bigint>(value->>'possible')::bigint)
   OR (SELECT coalesce(sum((value->>'earned')::bigint),0) FROM jsonb_array_elements(source.result->'criteria'))<>score_value
   OR (SELECT coalesce(sum((value->>'possible')::bigint),0) FROM jsonb_array_elements(source.result->'criteria'))<>maximum_value
   OR NOT EXISTS(SELECT FROM jsonb_array_elements(source.result->'criteria') c(value)
                 WHERE (value->>'earned')::bigint<(value->>'possible')::bigint) THEN
  RETURN QUERY SELECT 'not_found'::text,NULL::uuid;RETURN;
 END IF;
 SELECT jsonb_agg(jsonb_build_object('path',value->>'path','earned',(value->>'earned')::bigint,
  'possible',(value->>'possible')::bigint) ORDER BY ordinality) INTO criteria
 FROM jsonb_array_elements(source.result->'criteria') WITH ORDINALITY c(value,ordinality);

 INSERT INTO workspace.mistake_entry(tenant_id,learner_id,source_kind,lab_attempt,source_ordinal,
  source_item_uuid,source_locale,question,selected_answer,correct_answer,feedback,source_urls,
  program_id,curriculum_version,objective_id,item_id,item_revision,evidence_at,practical_result)
 VALUES(auth.tenant_id,auth.learner_id,'lab',requested_attempt,1,source.scenario_id,source.locale,
  source.specification->>'title','','',NULL,source.source_urls,source.program_id,source.curriculum_version,
  source.objective_id,source.evidence->>'scenario',version_value::integer,source.sealed_at,
  jsonb_build_object('score',score_value,'maximum',maximum_value,'criteria',criteria,
   'evaluator',source.result->>'evaluator','scenario_fingerprint',source.evidence->>'fingerprint'))
 RETURNING mistake_entry.entry_id INTO made;
 IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session s
  WHERE s.token_hash=public.digest(session_token,'sha256') AND s.tenant_id=auth.tenant_id
   AND s.user_id=auth.learner_id AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL)
 THEN RAISE EXCEPTION 'expired' USING ERRCODE='P0033';END IF;
 RETURN QUERY SELECT 'created'::text,made;
EXCEPTION WHEN SQLSTATE 'P0033' THEN RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid;
END $f$;

REVOKE ALL ON FUNCTION workspace.capture_lab_mistake(text,uuid),workspace.read_mistake_with_practical(text,uuid)
FROM PUBLIC;

COMMIT;
