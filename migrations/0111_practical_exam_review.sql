BEGIN;

-- ADR 0023: review after a graded Kubernetes mock exam. The learner sees
-- each task's solution and lesson, their attempts at the same exam, and
-- can turn missed checks into command review cards.

-- The graded attempt's exam document, grade, lessons per objective, the
-- learner's graded attempts of the same exam (one per practical blueprint,
-- so across blueprints and versions of the exam) and how many review cards
-- this attempt produced. Only a completed attempt with a legal grade is
-- reviewed; the access rules of read_practical_attempt apply.
CREATE FUNCTION examination.practical_exam_review(session_token text,requested_attempt uuid,
 requested_locale text)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; exam record; graded jsonb; owned simulation.attempt%ROWTYPE;
 version text; history jsonb:='[]'::jsonb; other record; other_grade jsonb;
BEGIN
 IF requested_locale IS NULL OR requested_locale NOT IN ('en-US','pt-BR') THEN
  RETURN jsonb_build_object('status','invalid');
 END IF;
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,false);
 IF authority.status='restricted' THEN RETURN jsonb_build_object('status','restricted'); END IF;
 IF authority.status<>'authorized' THEN RETURN jsonb_build_object('status','unauthenticated'); END IF;
 SELECT * INTO exam FROM examination.owned_practical_exam(session_token,requested_attempt);
 IF NOT FOUND THEN RETURN jsonb_build_object('status','not_found'); END IF;
 SELECT viewed.result INTO graded FROM examination.read_practical_attempt(session_token,requested_attempt) AS viewed;
 IF exam.state<>'completed' OR graded IS NULL THEN RETURN jsonb_build_object('status','closed'); END IF;
 SELECT attempt.* INTO STRICT owned FROM simulation.attempt AS attempt WHERE attempt.id=requested_attempt;
 SELECT lesson.curriculum_version INTO STRICT version FROM content.lesson AS lesson
 WHERE lesson.edition_id=owned.edition_id;

 FOR other IN
  SELECT attempt.id,attempt.submission_requested_at FROM simulation.attempt AS attempt
  WHERE attempt.practical_blueprint_id IS NOT NULL
   AND attempt.specification->>'format'='kubernetes-exam/v1'
   AND attempt.specification->>'id'=owned.specification->>'id'
   AND (attempt.tenant_id,attempt.learner_id)=(authority.tenant_id,authority.learner_id)
   AND attempt.state='completed'
  ORDER BY attempt.submission_requested_at DESC NULLS LAST LIMIT 10
 LOOP
  SELECT viewed.result INTO other_grade
  FROM examination.read_practical_attempt(session_token,other.id) AS viewed;
  IF other_grade IS NOT NULL THEN
   history:=history||jsonb_build_object('at',other.submission_requested_at,
    'score',(other_grade->>'score')::integer,'maximum',(other_grade->>'maximum')::integer,
    'current',other.id=requested_attempt);
  END IF;
 END LOOP;

 RETURN jsonb_build_object('status','ok','exam',exam.specification,'result',graded,
  'lessons',(SELECT coalesce(jsonb_agg(DISTINCT jsonb_build_object('objective',lesson.objective_id,
    'edition',lesson.edition_id,'title',lesson.title)),'[]'::jsonb)
   FROM content.published_lesson AS lesson
   WHERE lesson.program_id=exam.specification->>'program' AND lesson.curriculum_version=version
    AND lesson.locale=requested_locale
    AND lesson.objective_id IN (SELECT task->'task'->>'objective'
     FROM jsonb_array_elements(exam.specification->'tasks') AS tasks(task))),
  'attempts',(SELECT coalesce(jsonb_agg(entry ORDER BY entry->>'at'),'[]'::jsonb)
   FROM jsonb_array_elements(history) AS entries(entry)),
  'cards',(SELECT count(*) FROM memory.card AS card
   WHERE (card.tenant_id,card.learner_id)=(authority.tenant_id,authority.learner_id)
    AND card.source_card LIKE 'practical-exam/'||requested_attempt::text||'/%'));
END
$function$;

-- Create one command card per missed check. The server renders the text;
-- this function checks that each card names a check of this attempt's exam
-- that earned less than its points, and a published lesson on the task's
-- objective. A repeated request creates nothing new.
CREATE FUNCTION examination.create_practical_review_cards(session_token text,requested_attempt uuid,
 requested_cards jsonb)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; exam record; graded jsonb; owned simulation.attempt%ROWTYPE;
 version text; card jsonb; task jsonb; criterion jsonb; target real; created integer:=0; inserted uuid;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,true);
 IF authority.status='restricted' THEN RETURN jsonb_build_object('status','restricted'); END IF;
 IF authority.status<>'authorized' THEN RETURN jsonb_build_object('status','unauthenticated'); END IF;
 IF jsonb_typeof(requested_cards)<>'array' OR jsonb_array_length(requested_cards) NOT BETWEEN 1 AND 100 THEN
  RETURN jsonb_build_object('status','invalid');
 END IF;
 SELECT * INTO exam FROM examination.owned_practical_exam(session_token,requested_attempt);
 IF NOT FOUND THEN RETURN jsonb_build_object('status','not_found'); END IF;
 SELECT viewed.result INTO graded FROM examination.read_practical_attempt(session_token,requested_attempt) AS viewed;
 IF exam.state<>'completed' OR graded IS NULL THEN RETURN jsonb_build_object('status','closed'); END IF;
 SELECT attempt.* INTO STRICT owned FROM simulation.attempt AS attempt WHERE attempt.id=requested_attempt;
 SELECT lesson.curriculum_version INTO STRICT version FROM content.lesson AS lesson
 WHERE lesson.edition_id=owned.edition_id;
 PERFORM set_config('learning.tenant',authority.tenant_id::text,true),
  set_config('learning.user',authority.learner_id::text,true);
 SELECT coalesce((SELECT preference.desired_retention::real/100 FROM memory.review_preference AS preference
  WHERE (preference.tenant_id,preference.learner_id)=(authority.tenant_id,authority.learner_id)),0.9)
 INTO target;

 FOR card IN SELECT value FROM jsonb_array_elements(requested_cards) AS cards(value) LOOP
  SELECT item->'task' INTO task FROM jsonb_array_elements(exam.specification->'tasks') AS items(item)
  WHERE item->'task'->>'id'=card->>'task';
  IF task IS NULL OR NOT EXISTS(SELECT FROM jsonb_array_elements(task->'checks') AS checks(value)
    WHERE value->>'id'=card->>'check') THEN
   RAISE EXCEPTION 'unknown check' USING ERRCODE='22023';
  END IF;
  SELECT value INTO criterion FROM jsonb_array_elements(graded->'criteria') AS criteria(value)
  WHERE value->>'path'=(card->>'task')||'/'||(card->>'check');
  IF criterion IS NOT NULL AND (criterion->>'earned')::integer>=(criterion->>'possible')::integer THEN
   RAISE EXCEPTION 'check passed' USING ERRCODE='22023';
  END IF;
  IF NOT EXISTS(SELECT FROM content.published_lesson AS lesson
   WHERE lesson.edition_id::text=card->>'edition' AND lesson.program_id=exam.specification->>'program'
    AND lesson.curriculum_version=version AND lesson.objective_id=task->>'objective') THEN
   RAISE EXCEPTION 'lesson does not cover the task' USING ERRCODE='22023';
  END IF;
  inserted:=NULL;
  INSERT INTO memory.card(id,tenant_id,learner_id,edition_id,question,answer,target,kind,source_card)
  VALUES(gen_random_uuid(),authority.tenant_id,authority.learner_id,(card->>'edition')::uuid,
   btrim(card->>'question'),btrim(card->>'answer'),target,'command',
   format('practical-exam/%s/%s/%s',requested_attempt,card->>'task',card->>'check'))
  ON CONFLICT(tenant_id,learner_id,source_card) WHERE source_card IS NOT NULL DO NOTHING
  RETURNING id INTO inserted;
  IF inserted IS NOT NULL THEN created:=created+1; END IF;
 END LOOP;
 RETURN jsonb_build_object('status','created','created',created);
EXCEPTION WHEN SQLSTATE '22023' OR check_violation THEN
 RETURN jsonb_build_object('status','invalid');
END
$function$;

REVOKE ALL ON FUNCTION
 examination.practical_exam_review(text,uuid,text),
 examination.create_practical_review_cards(text,uuid,jsonb)
FROM PUBLIC;

COMMIT;
