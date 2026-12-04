BEGIN;

-- ADR 0024: a wrong answer in a question notebook (ADR 0021) can be saved to
-- the error notebook, which already classifies mistakes, keeps notes and
-- makes review cards from them.
ALTER TABLE workspace.mistake_entry
 DROP CONSTRAINT mistake_entry_source_kind_check,
 DROP CONSTRAINT mistake_entry_source_pointer,
 ADD COLUMN notebook_id uuid,
 ADD CONSTRAINT mistake_entry_source_kind_check CHECK(source_kind IN ('practice','exam','lab','notebook')),
 ADD CONSTRAINT mistake_entry_source_pointer CHECK(
  (source_kind='practice' AND practice_attempt IS NOT NULL AND exam_attempt IS NULL AND lab_attempt IS NULL
   AND notebook_id IS NULL AND source_ordinal=1)
  OR (source_kind='exam' AND practice_attempt IS NULL AND exam_attempt IS NOT NULL AND lab_attempt IS NULL
   AND notebook_id IS NULL)
  OR (source_kind='lab' AND practice_attempt IS NULL AND exam_attempt IS NULL AND lab_attempt IS NOT NULL
   AND notebook_id IS NULL AND source_ordinal=1)
  OR (source_kind='notebook' AND practice_attempt IS NULL AND exam_attempt IS NULL AND lab_attempt IS NULL
   AND notebook_id IS NOT NULL)
 ),
 ADD CONSTRAINT mistake_entry_notebook_item FOREIGN KEY(notebook_id,source_ordinal)
  REFERENCES assessment.question_notebook_item(notebook_id,ordinal) ON DELETE CASCADE;
CREATE UNIQUE INDEX one_notebook_mistake ON workspace.mistake_entry(notebook_id,source_ordinal)
WHERE source_kind='notebook';

CREATE OR REPLACE FUNCTION workspace.protect_mistake_evidence()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $f$
BEGIN
 IF NEW.entry_id IS DISTINCT FROM OLD.entry_id OR NEW.tenant_id IS DISTINCT FROM OLD.tenant_id
  OR NEW.learner_id IS DISTINCT FROM OLD.learner_id OR NEW.source_kind IS DISTINCT FROM OLD.source_kind
  OR NEW.practice_attempt IS DISTINCT FROM OLD.practice_attempt OR NEW.exam_attempt IS DISTINCT FROM OLD.exam_attempt
  OR NEW.lab_attempt IS DISTINCT FROM OLD.lab_attempt OR NEW.practical_result IS DISTINCT FROM OLD.practical_result
  OR NEW.notebook_id IS DISTINCT FROM OLD.notebook_id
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

-- The source of a notebook entry is its notebook; source_ordinal names the item.
CREATE OR REPLACE FUNCTION workspace.read_mistake_with_practical(session_token text,requested_entry uuid)
RETURNS TABLE(entry_id uuid,source_kind text,source_attempt uuid,source_ordinal integer,source_locale text,
 question text,selected_answer text,correct_answer text,feedback text,source_urls text[],program_id text,
 curriculum_version text,objective_id text,item_id text,item_revision integer,category text,note text,
 revision integer,saved_at timestamptz,evidence_at timestamptz,practical_result jsonb)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE auth record;
BEGIN
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,false);
 IF auth.status<>'authorized' THEN RAISE EXCEPTION 'error notebook access is not authorized' USING ERRCODE='42501';END IF;
 RETURN QUERY SELECT e.entry_id,e.source_kind,coalesce(e.practice_attempt,e.exam_attempt,e.lab_attempt,e.notebook_id),
  e.source_ordinal,e.source_locale,e.question,e.selected_answer,e.correct_answer,e.feedback,e.source_urls,
  e.program_id,e.curriculum_version,e.objective_id,e.item_id,e.item_revision,e.category,e.note,e.revision,
  e.saved_at,e.evidence_at,e.practical_result
 FROM workspace.mistake_entry e WHERE e.entry_id=requested_entry
  AND e.tenant_id=auth.tenant_id AND e.learner_id=auth.learner_id;
 IF auth.expires_at<=clock_timestamp() THEN RAISE EXCEPTION 'error notebook access is not authorized' USING ERRCODE='42501';END IF;
END $f$;

-- Save a wrong notebook answer to the error notebook, once per item.
CREATE FUNCTION workspace.capture_notebook_mistake(session_token text,requested_notebook uuid,requested_ordinal integer)
RETURNS TABLE(status text,entry_id uuid)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE auth record; captured record; existing uuid;
BEGIN
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,true);
 IF auth.status='restricted' THEN RETURN QUERY SELECT 'restricted'::text,NULL::uuid; RETURN; END IF;
 IF auth.status<>'authorized' THEN RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN; END IF;
 SELECT item.notebook_id,item.ordinal,item.locale,item.program_id,item.curriculum_version,item.objective_id,
  item.item_id,item.revision,item.selected_option_id,item.feedback,item.answered_at,
  version.item_uuid,version.stem,version.options,version.authoritative_references,key.correct_option_id
 INTO captured
 FROM assessment.question_notebook_item AS item
 JOIN assessment.question_notebook AS owner USING(notebook_id)
 JOIN assessment.item_version AS version
  ON (version.program_id,version.curriculum_version,version.objective_id,version.item_id,version.revision,version.locale)
   =(item.program_id,item.curriculum_version,item.objective_id,item.item_id,item.revision,item.locale)
 JOIN assessment.item_key AS key
  ON (key.program_id,key.curriculum_version,key.objective_id,key.item_id,key.revision,key.locale)
   =(item.program_id,item.curriculum_version,item.objective_id,item.item_id,item.revision,item.locale)
 WHERE item.notebook_id=requested_notebook AND item.ordinal=requested_ordinal
  AND (owner.tenant_id,owner.learner_id)=(auth.tenant_id,auth.learner_id)
  AND item.outcome='wrong'
 FOR SHARE OF item;
 IF NOT FOUND THEN RETURN QUERY SELECT 'not_found'::text,NULL::uuid; RETURN; END IF;
 SELECT mistake.entry_id INTO existing FROM workspace.mistake_entry AS mistake
 WHERE mistake.source_kind='notebook' AND mistake.notebook_id=requested_notebook
  AND mistake.source_ordinal=requested_ordinal;
 IF FOUND THEN RETURN QUERY SELECT 'replayed'::text,existing; RETURN; END IF;
 INSERT INTO workspace.mistake_entry(tenant_id,learner_id,source_kind,notebook_id,source_ordinal,
  source_item_uuid,source_locale,question,selected_answer,correct_answer,feedback,source_urls,
  program_id,curriculum_version,objective_id,item_id,item_revision,evidence_at)
 VALUES(auth.tenant_id,auth.learner_id,'notebook',captured.notebook_id,captured.ordinal,captured.item_uuid,
  captured.locale,captured.stem,
  (SELECT option->>'text' FROM jsonb_array_elements(captured.options) AS o(option)
   WHERE option->>'id'=captured.selected_option_id),
  (SELECT option->>'text' FROM jsonb_array_elements(captured.options) AS o(option)
   WHERE option->>'id'=captured.correct_option_id),
  captured.feedback,captured.authoritative_references,captured.program_id,captured.curriculum_version,
  captured.objective_id,captured.item_id,captured.revision,captured.answered_at)
 ON CONFLICT DO NOTHING
 RETURNING mistake_entry.entry_id INTO existing;
 IF existing IS NULL THEN
  SELECT mistake.entry_id INTO STRICT existing FROM workspace.mistake_entry AS mistake
  WHERE mistake.source_kind='notebook' AND mistake.notebook_id=requested_notebook
   AND mistake.source_ordinal=requested_ordinal;
  RETURN QUERY SELECT 'replayed'::text,existing; RETURN;
 END IF;
 RETURN QUERY SELECT 'created'::text,existing;
END $f$;

CREATE OR REPLACE FUNCTION assessment.read_question_notebook(session_token text,requested_notebook uuid)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; owned assessment.question_notebook%ROWTYPE; answer jsonb;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,false);
 IF authority.status='restricted' THEN RETURN jsonb_build_object('status','restricted'); END IF;
 IF authority.status<>'authorized' THEN RETURN jsonb_build_object('status','unauthenticated'); END IF;
 SELECT * INTO owned FROM assessment.question_notebook AS notebook
 WHERE notebook.notebook_id=requested_notebook
  AND (notebook.tenant_id,notebook.learner_id)=(authority.tenant_id,authority.learner_id);
 IF NOT FOUND THEN RETURN jsonb_build_object('status','not_found'); END IF;
 SELECT jsonb_build_object('status','ok','notebook',owned.notebook_id,'title',owned.title,
  'program',listed.public_id,'program_title',listed.name,'version',owned.curriculum_version,
  'locale',owned.locale,'penalty_percent',owned.penalty_percent,
  'board',inventory.document->'exam'->>'board','created_at',owned.created_at,
  'items',(SELECT jsonb_agg(jsonb_build_object(
   'ordinal',item.ordinal,'objective',item.objective_id,'topic',objective.competency,
   'discipline',coalesce((SELECT domain->'title'->>owned.locale
     FROM jsonb_array_elements(inventory.document->'domains') AS domains(domain)
     WHERE domain->>'id'=objective.domain_id),objective.domain_id),
   'stem',version.stem,'options',version.options,
   'outcome',item.outcome,'selected',item.selected_option_id,'confidence',item.confidence,
   'correct',CASE WHEN item.outcome IS NOT NULL THEN key.correct_option_id END,
   'feedback',CASE WHEN item.outcome IS NOT NULL THEN key.correct_feedback END,
   'references',CASE WHEN item.outcome IS NOT NULL
    THEN to_jsonb(version.authoritative_references) ELSE '[]'::jsonb END,
   'mistake',(SELECT mistake.entry_id FROM workspace.mistake_entry AS mistake
    WHERE mistake.source_kind='notebook' AND mistake.notebook_id=item.notebook_id
     AND mistake.source_ordinal=item.ordinal)
  ) ORDER BY item.ordinal)
   FROM assessment.question_notebook_item AS item
   JOIN assessment.item_version AS version
    USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
   JOIN assessment.item_key AS key
    USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
   JOIN curriculum.objective AS objective
    ON (objective.program_id,objective.version,objective.objective_id)
     =(item.program_id,item.curriculum_version,item.objective_id)
   WHERE item.notebook_id=owned.notebook_id))
 INTO answer
 FROM catalog.program AS listed
 JOIN curriculum.inventory AS inventory
  ON inventory.program_id=listed.program_id AND inventory.version=owned.curriculum_version
 WHERE listed.program_id=owned.program_id;
 RETURN answer;
END
$function$;

REVOKE ALL ON FUNCTION workspace.capture_notebook_mistake(text,uuid,integer) FROM PUBLIC;

COMMIT;
