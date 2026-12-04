BEGIN;

-- ADR 0021: question notebooks (cadernos). A notebook is a private, ordered
-- selection of approved practice items of one program, answered one at a
-- time with a confidence mark. Blank answers are allowed. Net scoring
-- applies the program's wrong-answer penalty, fixed when the notebook is
-- created.
CREATE TABLE assessment.question_notebook (
 notebook_id uuid PRIMARY KEY,
 tenant_id uuid NOT NULL,
 learner_id uuid NOT NULL,
 program_id text NOT NULL,
 curriculum_version text NOT NULL,
 locale text NOT NULL CHECK(locale IN ('en-US','pt-BR')),
 title text NOT NULL CHECK(length(btrim(title)) BETWEEN 1 AND 240),
 domain_id text,
 objective_id text,
 only_mistakes boolean NOT NULL,
 penalty_percent smallint NOT NULL CHECK(penalty_percent BETWEEN 0 AND 100),
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 FOREIGN KEY(tenant_id,learner_id) REFERENCES identity.membership(tenant_id,user_id) ON DELETE CASCADE,
 FOREIGN KEY(program_id,curriculum_version) REFERENCES curriculum.inventory(program_id,version)
);
CREATE INDEX question_notebook_owner
 ON assessment.question_notebook(tenant_id,learner_id,program_id,curriculum_version,created_at);

CREATE TABLE assessment.question_notebook_item (
 notebook_id uuid NOT NULL REFERENCES assessment.question_notebook ON DELETE CASCADE,
 ordinal smallint NOT NULL CHECK(ordinal BETWEEN 1 AND 50),
 program_id text NOT NULL,
 curriculum_version text NOT NULL,
 objective_id text NOT NULL,
 item_id text NOT NULL,
 revision integer NOT NULL,
 locale text NOT NULL,
 selected_option_id text,
 confidence text CHECK(confidence IN ('sure','doubt','guess')),
 outcome text CHECK(outcome IN ('right','wrong','blank')),
 feedback text CHECK(length(feedback) BETWEEN 1 AND 16384),
 answered_at timestamptz,
 PRIMARY KEY(notebook_id,ordinal),
 UNIQUE(notebook_id,program_id,curriculum_version,objective_id,item_id,locale),
 FOREIGN KEY(program_id,curriculum_version,objective_id,item_id,revision,locale)
  REFERENCES assessment.approval,
 CHECK((outcome IS NULL)=(answered_at IS NULL)),
 CHECK(outcome IS NOT NULL OR (selected_option_id IS NULL AND confidence IS NULL AND feedback IS NULL)),
 CHECK(outcome IS DISTINCT FROM 'blank' OR (selected_option_id IS NULL AND feedback IS NULL)),
 CHECK(outcome NOT IN ('right','wrong')
  OR (selected_option_id IS NOT NULL AND confidence IS NOT NULL AND feedback IS NOT NULL))
);
CREATE INDEX question_notebook_item_history
 ON assessment.question_notebook_item(program_id,curriculum_version,item_id,answered_at);
REVOKE ALL ON assessment.question_notebook,assessment.question_notebook_item FROM PUBLIC;

-- The wrong-answer penalty of a program, in percent of a right answer.
CREATE FUNCTION assessment.wrong_answer_penalty(document jsonb)
RETURNS smallint LANGUAGE sql IMMUTABLE PARALLEL SAFE SET search_path=pg_catalog AS $$
 SELECT CASE WHEN jsonb_typeof(document->'exam'->'wrong_answer_penalty_percent')='number'
   AND (document->'exam'->>'wrong_answer_penalty_percent') ~ '^[0-9]{1,3}$'
   AND (document->'exam'->>'wrong_answer_penalty_percent')::integer BETWEEN 0 AND 100
  THEN (document->'exam'->>'wrong_answer_penalty_percent')::smallint ELSE 0::smallint END
$$;

-- Create a notebook from the approved items of a listed program, optionally
-- limited to one discipline (domain) or topic (objective), or to the items
-- whose latest answer by this learner was wrong. The request id makes a
-- repeated submission harmless.
CREATE FUNCTION assessment.create_question_notebook(
 session_token text,request_id uuid,program_uuid uuid,requested_version text,
 requested_locale text,requested_domain text,requested_objective text,
 requested_only_mistakes boolean,requested_size integer
)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; program text; program_name text; inventory_document jsonb;
 existing assessment.question_notebook%ROWTYPE; notebook_title text; selected integer;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,true);
 IF authority.status='restricted' THEN RETURN jsonb_build_object('status','restricted'); END IF;
 IF authority.status<>'authorized' THEN RETURN jsonb_build_object('status','unauthenticated'); END IF;
 IF request_id IS NULL OR program_uuid IS NULL OR requested_version IS NULL
  OR requested_locale IS NULL OR requested_locale NOT IN ('en-US','pt-BR')
  OR requested_size IS NULL OR requested_size NOT BETWEEN 1 AND 50
  OR requested_only_mistakes IS NULL THEN
  RETURN jsonb_build_object('status','invalid');
 END IF;
 SELECT * INTO existing FROM assessment.question_notebook AS notebook
 WHERE notebook.notebook_id=request_id;
 IF FOUND THEN
  IF (existing.tenant_id,existing.learner_id)<>(authority.tenant_id,authority.learner_id) THEN
   RETURN jsonb_build_object('status','conflict');
  END IF;
  RETURN jsonb_build_object('status','replayed','notebook',existing.notebook_id);
 END IF;
 SELECT listed.program_id,listed.name INTO program,program_name FROM catalog.public_program AS listed
 WHERE listed.public_id=program_uuid;
 SELECT inventory.document INTO inventory_document FROM curriculum.inventory AS inventory
 WHERE inventory.program_id=program AND inventory.version=requested_version;
 IF program IS NULL OR inventory_document IS NULL THEN
  RETURN jsonb_build_object('status','not_found');
 END IF;
 IF requested_objective IS NOT NULL THEN
  SELECT objective.competency INTO notebook_title FROM curriculum.objective AS objective
  WHERE (objective.program_id,objective.version,objective.objective_id)=(program,requested_version,requested_objective)
   AND (requested_domain IS NULL OR objective.domain_id=requested_domain);
 ELSIF requested_domain IS NOT NULL THEN
  SELECT coalesce(domain->'title'->>requested_locale,domain->>'id') INTO notebook_title
  FROM jsonb_array_elements(inventory_document->'domains') AS domains(domain)
  WHERE domain->>'id'=requested_domain;
 ELSE
  notebook_title:=program_name;
 END IF;
 IF notebook_title IS NULL THEN RETURN jsonb_build_object('status','not_found'); END IF;

 INSERT INTO assessment.question_notebook(notebook_id,tenant_id,learner_id,program_id,
  curriculum_version,locale,title,domain_id,objective_id,only_mistakes,penalty_percent)
 VALUES(request_id,authority.tenant_id,authority.learner_id,program,requested_version,
  requested_locale,left(notebook_title,240),requested_domain,requested_objective,
  requested_only_mistakes,assessment.wrong_answer_penalty(inventory_document));
 WITH candidates AS (
  SELECT prompt.program_id,prompt.curriculum_version,prompt.objective_id,prompt.item_id,
   prompt.revision,prompt.locale
  FROM assessment.approved_prompt AS prompt
  JOIN curriculum.objective AS objective
   ON (objective.program_id,objective.version,objective.objective_id)
    =(prompt.program_id,prompt.curriculum_version,prompt.objective_id)
  WHERE prompt.program_id=program AND prompt.curriculum_version=requested_version
   AND prompt.locale=requested_locale
   AND (requested_domain IS NULL OR objective.domain_id=requested_domain)
   AND (requested_objective IS NULL OR prompt.objective_id=requested_objective)
   AND (NOT requested_only_mistakes OR (
    SELECT answered.outcome FROM assessment.question_notebook_item AS answered
    JOIN assessment.question_notebook AS owner USING(notebook_id)
    WHERE (owner.tenant_id,owner.learner_id)=(authority.tenant_id,authority.learner_id)
     AND (answered.program_id,answered.curriculum_version,answered.item_id,answered.locale)
      =(prompt.program_id,prompt.curriculum_version,prompt.item_id,prompt.locale)
     AND answered.outcome IN ('right','wrong')
    ORDER BY answered.answered_at DESC LIMIT 1)='wrong')
  ORDER BY random()
  LIMIT requested_size
 )
 INSERT INTO assessment.question_notebook_item(notebook_id,ordinal,program_id,curriculum_version,
  objective_id,item_id,revision,locale)
 SELECT request_id,row_number() OVER (),candidates.program_id,candidates.curriculum_version,
  candidates.objective_id,candidates.item_id,candidates.revision,candidates.locale
 FROM candidates;
 GET DIAGNOSTICS selected=ROW_COUNT;
 IF selected=0 THEN
  DELETE FROM assessment.question_notebook WHERE notebook_id=request_id;
  RETURN jsonb_build_object('status','empty');
 END IF;
 RETURN jsonb_build_object('status','created','notebook',request_id);
END
$function$;

-- A notebook with its items. The key, feedback and references of an item
-- are included only once the learner has answered it.
CREATE FUNCTION assessment.read_question_notebook(session_token text,requested_notebook uuid)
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
    THEN to_jsonb(version.authoritative_references) ELSE '[]'::jsonb END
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

-- Grading material of an unanswered notebook item, locked until the answer
-- is recorded in the same transaction. Empty when it is already answered.
CREATE FUNCTION assessment.lock_notebook_item(session_token text,requested_notebook uuid,requested_ordinal integer)
RETURNS TABLE(status text,prompt_id text,stem text,options jsonb,policy text,
 correct_option_id text,correct_feedback text,incorrect_feedback text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; target assessment.question_notebook_item%ROWTYPE;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,true);
 IF authority.status='restricted' THEN
  RETURN QUERY SELECT 'restricted'::text,NULL::text,NULL::text,NULL::jsonb,NULL::text,NULL::text,NULL::text,NULL::text;
  RETURN;
 END IF;
 IF authority.status<>'authorized' THEN
  RETURN QUERY SELECT 'unauthenticated'::text,NULL::text,NULL::text,NULL::jsonb,NULL::text,NULL::text,NULL::text,NULL::text;
  RETURN;
 END IF;
 SELECT item.* INTO target FROM assessment.question_notebook_item AS item
 JOIN assessment.question_notebook AS owner USING(notebook_id)
 WHERE item.notebook_id=requested_notebook AND item.ordinal=requested_ordinal
  AND (owner.tenant_id,owner.learner_id)=(authority.tenant_id,authority.learner_id)
 FOR UPDATE OF item;
 IF NOT FOUND THEN
  RETURN QUERY SELECT 'not_found'::text,NULL::text,NULL::text,NULL::jsonb,NULL::text,NULL::text,NULL::text,NULL::text;
  RETURN;
 END IF;
 IF target.outcome IS NOT NULL THEN
  RETURN QUERY SELECT 'answered'::text,NULL::text,NULL::text,NULL::jsonb,NULL::text,NULL::text,NULL::text,NULL::text;
  RETURN;
 END IF;
 RETURN QUERY SELECT 'open'::text,version.item_id,version.stem,version.options,version.policy,
  key.correct_option_id,key.correct_feedback,key.incorrect_feedback
 FROM assessment.item_version AS version
 JOIN assessment.item_key AS key USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
 WHERE (version.program_id,version.curriculum_version,version.objective_id,version.item_id,
  version.revision,version.locale)=(target.program_id,target.curriculum_version,target.objective_id,
  target.item_id,target.revision,target.locale);
END
$function$;

-- Record the graded answer of a notebook item once. Replaying the same
-- answer is harmless; a different one conflicts. The outcome must agree
-- with the stored key.
CREATE FUNCTION assessment.record_notebook_answer(
 session_token text,requested_notebook uuid,requested_ordinal integer,
 selected text,requested_confidence text,graded_outcome text,graded_feedback text
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; target assessment.question_notebook_item%ROWTYPE; key_option text; listed_options jsonb;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,true);
 IF authority.status='restricted' THEN RETURN 'restricted'; END IF;
 IF authority.status<>'authorized' THEN RETURN 'unauthenticated'; END IF;
 SELECT item.* INTO target FROM assessment.question_notebook_item AS item
 JOIN assessment.question_notebook AS owner USING(notebook_id)
 WHERE item.notebook_id=requested_notebook AND item.ordinal=requested_ordinal
  AND (owner.tenant_id,owner.learner_id)=(authority.tenant_id,authority.learner_id)
 FOR UPDATE OF item;
 IF NOT FOUND THEN RETURN 'not_found'; END IF;
 IF target.outcome IS NOT NULL THEN
  RETURN CASE WHEN target.outcome=graded_outcome
   AND target.selected_option_id IS NOT DISTINCT FROM selected
   AND (graded_outcome='blank' OR target.confidence IS NOT DISTINCT FROM requested_confidence)
   THEN 'replayed' ELSE 'conflict' END;
 END IF;
 SELECT key.correct_option_id,version.options INTO key_option,listed_options
 FROM assessment.item_key AS key
 JOIN assessment.item_version AS version USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
 WHERE (key.program_id,key.curriculum_version,key.objective_id,key.item_id,key.revision,key.locale)
  =(target.program_id,target.curriculum_version,target.objective_id,target.item_id,target.revision,target.locale);
 IF graded_outcome='blank' THEN
  IF selected IS NOT NULL OR graded_feedback IS NOT NULL
   OR (requested_confidence IS NOT NULL AND requested_confidence NOT IN ('sure','doubt','guess')) THEN
   RETURN 'invalid';
  END IF;
 ELSIF graded_outcome IN ('right','wrong') THEN
  IF selected IS NULL OR requested_confidence IS NULL
   OR requested_confidence NOT IN ('sure','doubt','guess') OR graded_feedback IS NULL
   OR NOT EXISTS(SELECT FROM jsonb_array_elements(listed_options) AS entry(option)
    WHERE option->>'id'=selected)
   OR (graded_outcome='right')<>(selected=key_option) THEN
   RETURN 'invalid';
  END IF;
 ELSE
  RETURN 'invalid';
 END IF;
 UPDATE assessment.question_notebook_item SET selected_option_id=selected,
  confidence=requested_confidence,outcome=graded_outcome,feedback=graded_feedback,
  answered_at=clock_timestamp()
 WHERE notebook_id=target.notebook_id AND ordinal=target.ordinal;
 RETURN 'recorded';
END
$function$;

-- The question bank page of one program: filters, recent notebooks, the
-- learner's tally, accuracy per confidence level and per topic (the
-- syllabus coverage). Calibration and coverage count each answer.
CREATE FUNCTION assessment.question_bank(session_token text,program_uuid uuid,
 requested_version text,requested_locale text)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; answer jsonb;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,false);
 IF authority.status='restricted' THEN RETURN jsonb_build_object('status','restricted'); END IF;
 IF authority.status<>'authorized' OR requested_locale IS NULL
  OR requested_locale NOT IN ('en-US','pt-BR') THEN
  RETURN jsonb_build_object('status','unauthenticated');
 END IF;
 WITH programs AS (
  SELECT listed.public_id,listed.name,listed.program_id,prompt.curriculum_version AS version,
   count(*) AS items
  FROM catalog.public_program AS listed
  JOIN assessment.approved_prompt AS prompt ON prompt.program_id=listed.program_id
  WHERE prompt.locale=requested_locale
  GROUP BY listed.public_id,listed.name,listed.program_id,prompt.curriculum_version
 ),chosen AS (
  SELECT programs.*,inventory.document FROM programs
  JOIN curriculum.inventory AS inventory
   ON inventory.program_id=programs.program_id AND inventory.version=programs.version
  WHERE (program_uuid IS NULL OR programs.public_id=program_uuid)
   AND (requested_version IS NULL OR programs.version=requested_version)
  ORDER BY (inventory.document->'exam'->>'wrong_answer_penalty_percent') IS NULL,programs.name,programs.version DESC
  LIMIT 1
 ),answers AS (
  SELECT item.objective_id,item.outcome,item.confidence
  FROM assessment.question_notebook_item AS item
  JOIN assessment.question_notebook AS owner USING(notebook_id)
  JOIN chosen ON chosen.program_id=item.program_id AND chosen.version=item.curriculum_version
  WHERE (owner.tenant_id,owner.learner_id)=(authority.tenant_id,authority.learner_id)
   AND item.outcome IS NOT NULL
 )
 SELECT jsonb_build_object('status','ok',
  'programs',(SELECT coalesce(jsonb_agg(jsonb_build_object('program',programs.public_id,
    'title',programs.name,'version',programs.version,'items',programs.items)
    ORDER BY programs.name,programs.version DESC),'[]'::jsonb) FROM programs),
  'program',chosen.public_id,'title',chosen.name,'version',chosen.version,
  'board',chosen.document->'exam'->>'board',
  'penalty_percent',assessment.wrong_answer_penalty(chosen.document),
  'tally',(SELECT jsonb_build_object(
    'right',count(*) FILTER (WHERE outcome='right'),
    'wrong',count(*) FILTER (WHERE outcome='wrong'),
    'blank',count(*) FILTER (WHERE outcome='blank')) FROM answers),
  'confidence',(SELECT coalesce(jsonb_agg(jsonb_build_object('confidence',level,
    'answered',(SELECT count(*) FROM answers WHERE confidence=level AND outcome IN ('right','wrong')),
    'right',(SELECT count(*) FROM answers WHERE confidence=level AND outcome='right'))
    ORDER BY ordinal),'[]'::jsonb)
    FROM unnest(ARRAY['sure','doubt','guess']) WITH ORDINALITY AS levels(level,ordinal)),
  'disciplines',(SELECT coalesce(jsonb_agg(jsonb_build_object(
    'domain',domain->>'id','title',coalesce(domain->'title'->>requested_locale,domain->>'id'),
    'topics',(SELECT coalesce(jsonb_agg(jsonb_build_object(
      'objective',objective->>'id','title',objective->>'competency',
      'items',(SELECT count(*) FROM assessment.approved_prompt AS prompt
       WHERE prompt.program_id=chosen.program_id AND prompt.curriculum_version=chosen.version
        AND prompt.locale=requested_locale AND prompt.objective_id=objective->>'id'),
      'right',(SELECT count(*) FROM answers WHERE answers.objective_id=objective->>'id' AND outcome='right'),
      'wrong',(SELECT count(*) FROM answers WHERE answers.objective_id=objective->>'id' AND outcome='wrong'),
      'blank',(SELECT count(*) FROM answers WHERE answers.objective_id=objective->>'id' AND outcome='blank'))
      ORDER BY objective_position),'[]'::jsonb)
     FROM jsonb_array_elements(domain->'objectives') WITH ORDINALITY AS objectives(objective,objective_position)))
    ORDER BY domain_position),'[]'::jsonb)
   FROM jsonb_array_elements(chosen.document->'domains') WITH ORDINALITY AS domains(domain,domain_position)),
  'notebooks',(SELECT coalesce(jsonb_agg(recent.summary ORDER BY recent.created_at DESC),'[]'::jsonb)
   FROM (SELECT notebook.created_at,jsonb_build_object('notebook',notebook.notebook_id,
     'title',notebook.title,'created_at',notebook.created_at,
     'items',(SELECT count(*) FROM assessment.question_notebook_item AS item WHERE item.notebook_id=notebook.notebook_id),
     'right',(SELECT count(*) FROM assessment.question_notebook_item AS item WHERE item.notebook_id=notebook.notebook_id AND item.outcome='right'),
     'wrong',(SELECT count(*) FROM assessment.question_notebook_item AS item WHERE item.notebook_id=notebook.notebook_id AND item.outcome='wrong'),
     'blank',(SELECT count(*) FROM assessment.question_notebook_item AS item WHERE item.notebook_id=notebook.notebook_id AND item.outcome='blank'),
     'penalty_percent',notebook.penalty_percent) AS summary
    FROM assessment.question_notebook AS notebook
    WHERE (notebook.tenant_id,notebook.learner_id)=(authority.tenant_id,authority.learner_id)
     AND notebook.program_id=chosen.program_id AND notebook.curriculum_version=chosen.version
    ORDER BY notebook.created_at DESC LIMIT 10) AS recent))
 INTO answer
 FROM (SELECT 1) AS one LEFT JOIN chosen ON true;
 RETURN answer;
END
$function$;

-- A program whose exam uses true/false items is a public-service exam
-- (concurso); the track kind follows from the program's exam facts.
ALTER TABLE workspace.learner_track DROP CONSTRAINT learner_track_kind_check;
ALTER TABLE workspace.learner_track ADD CONSTRAINT learner_track_kind_check
 CHECK(kind IN ('certification','concurso'));

CREATE OR REPLACE FUNCTION workspace.save_track(
 session_token text,request_id uuid,program_uuid uuid,requested_version text,
 requested_exam_date date,requested_weekly_hours integer
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; program text; track_kind text; existing workspace.learner_track%ROWTYPE;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,true);
 IF authority.status='restricted' THEN RETURN 'restricted'; END IF;
 IF authority.status<>'authorized' THEN RETURN 'unauthenticated'; END IF;
 IF request_id IS NULL OR program_uuid IS NULL OR requested_version IS NULL
  OR (requested_weekly_hours IS NOT NULL AND requested_weekly_hours NOT BETWEEN 1 AND 80)
  OR (requested_exam_date IS NOT NULL
      AND requested_exam_date NOT BETWEEN current_date-1 AND current_date+3650) THEN
  RETURN 'invalid';
 END IF;
 SELECT listed.program_id INTO program FROM catalog.public_program AS listed
 WHERE listed.public_id=program_uuid;
 SELECT CASE WHEN inventory.document->'exam'->>'format'='true-false' THEN 'concurso'
  ELSE 'certification' END INTO track_kind
 FROM curriculum.inventory AS inventory
 WHERE inventory.program_id=program AND inventory.version=requested_version;
 IF program IS NULL OR track_kind IS NULL THEN
  RETURN 'not_found';
 END IF;
 IF EXISTS(SELECT FROM workspace.learner_track AS track WHERE track.track_id=request_id
  AND (track.tenant_id,track.learner_id)<>(authority.tenant_id,authority.learner_id)) THEN
  RETURN 'conflict';
 END IF;
 SELECT * INTO existing FROM workspace.learner_track AS track
 WHERE (track.tenant_id,track.learner_id)=(authority.tenant_id,authority.learner_id)
  AND track.program_id=program AND track.curriculum_version=requested_version
  AND track.archived_at IS NULL
 FOR UPDATE;
 IF FOUND THEN
  IF existing.exam_date IS NOT DISTINCT FROM requested_exam_date
   AND existing.weekly_hours IS NOT DISTINCT FROM requested_weekly_hours::smallint THEN
   RETURN 'replayed';
  END IF;
  UPDATE workspace.learner_track SET exam_date=requested_exam_date,
   weekly_hours=requested_weekly_hours,updated_at=clock_timestamp()
  WHERE track_id=existing.track_id;
  RETURN 'updated';
 END IF;
 INSERT INTO workspace.learner_track(track_id,tenant_id,learner_id,kind,program_id,
  curriculum_version,exam_date,weekly_hours)
 VALUES(request_id,authority.tenant_id,authority.learner_id,track_kind,program,
  requested_version,requested_exam_date,requested_weekly_hours)
 ON CONFLICT(track_id) DO NOTHING;
 RETURN 'created';
END
$function$;

REVOKE ALL ON FUNCTION
 assessment.wrong_answer_penalty(jsonb),
 assessment.create_question_notebook(text,uuid,uuid,text,text,text,text,boolean,integer),
 assessment.read_question_notebook(text,uuid),
 assessment.lock_notebook_item(text,uuid,integer),
 assessment.record_notebook_answer(text,uuid,integer,text,text,text,text),
 assessment.question_bank(text,uuid,text,text)
FROM PUBLIC;

COMMIT;
