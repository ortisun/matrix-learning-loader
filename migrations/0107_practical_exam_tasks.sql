BEGIN;

-- ADR 0019: the page of a kubernetes-exam/v1 attempt. Learners see each
-- task's statement, cluster, weight and domain; the checks only after
-- grading; never the setup or the reference solution. Each task keeps a flag
-- and a draft, and the time the learner spends on it.

CREATE TABLE examination.practical_task_state (
 attempt_id uuid NOT NULL REFERENCES simulation.attempt(id) ON DELETE CASCADE,
 ordinal smallint NOT NULL CHECK(ordinal BETWEEN 1 AND 25),
 flagged boolean NOT NULL DEFAULT false,
 draft text NOT NULL DEFAULT '' CHECK(octet_length(draft)<=16384),
 revision integer NOT NULL DEFAULT 0 CHECK(revision>=0),
 viewed_seconds integer NOT NULL DEFAULT 0 CHECK(viewed_seconds BETWEEN 0 AND 86400),
 PRIMARY KEY(attempt_id,ordinal)
);

-- The task the learner has open since `since`; switching adds the elapsed
-- time to the previous task.
CREATE TABLE examination.practical_task_focus (
 attempt_id uuid PRIMARY KEY REFERENCES simulation.attempt(id) ON DELETE CASCADE,
 ordinal smallint NOT NULL CHECK(ordinal BETWEEN 1 AND 25),
 since timestamptz NOT NULL
);
REVOKE ALL ON examination.practical_task_state,examination.practical_task_focus FROM PUBLIC;

-- The owner's exam attempt and its visible state, or nothing.
CREATE FUNCTION examination.owned_practical_exam(session_token text,requested_attempt uuid)
RETURNS TABLE(state text,specification jsonb,submitted_at timestamptz,expires_at timestamptz)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE visible text;
BEGIN
 SELECT viewed.state INTO visible
 FROM examination.read_practical_attempt(session_token,requested_attempt) AS viewed;
 IF NOT FOUND THEN RETURN; END IF;
 RETURN QUERY SELECT visible,attempt.specification,attempt.submission_requested_at,attempt.expires_at
 FROM simulation.attempt AS attempt
 WHERE attempt.id=requested_attempt
  AND attempt.specification->>'format'='kubernetes-exam/v1';
END
$function$;

CREATE FUNCTION examination.read_practical_exam_tasks(session_token text,requested_attempt uuid)
RETURNS TABLE(ordinal integer,task_id text,title text,instructions text,context text,
 weight integer,domain text,flagged boolean,draft text,revision integer,viewed_seconds integer,
 checks jsonb)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE exam record; focus record;
BEGIN
 SELECT * INTO exam FROM examination.owned_practical_exam(session_token,requested_attempt);
 IF NOT FOUND THEN RETURN; END IF;
 SELECT * INTO focus FROM examination.practical_task_focus AS f WHERE f.attempt_id=requested_attempt;
 RETURN QUERY
 SELECT item.position::integer,item.value->'task'->>'id',item.value->'task'->>'title',
  item.value->'task'->>'instructions',item.value->>'context',(item.value->>'weight')::integer,
  item.value->>'domain',coalesce(state.flagged,false),coalesce(state.draft,''),
  coalesce(state.revision,0),
  coalesce(state.viewed_seconds,0)+CASE
   -- The open task's time runs until submission, or until now while open.
   WHEN focus.ordinal=item.position THEN greatest(0,least(86400,floor(extract(epoch FROM
    least(coalesce(exam.submitted_at,clock_timestamp()),exam.expires_at)-focus.since))))::integer
   ELSE 0 END,
  CASE WHEN exam.state='completed' THEN (
   SELECT jsonb_agg(jsonb_build_object('id',c->>'id','description',c->>'description',
    'points',(c->>'points')::integer) ORDER BY o)
   FROM jsonb_array_elements(item.value->'task'->'checks') WITH ORDINALITY AS checks(c,o))
  END
 FROM jsonb_array_elements(exam.specification->'tasks') WITH ORDINALITY AS item(value,position)
 LEFT JOIN examination.practical_task_state AS state
  ON state.attempt_id=requested_attempt AND state.ordinal=item.position
 ORDER BY item.position;
END
$function$;

-- Opening a task while the attempt is ready moves the focus to it.
CREATE FUNCTION examination.view_practical_exam_task(
 session_token text,requested_attempt uuid,requested_ordinal integer
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE exam record; previous record; moment timestamptz:=clock_timestamp();
BEGIN
 SELECT * INTO exam FROM examination.owned_practical_exam(session_token,requested_attempt);
 IF NOT FOUND THEN RETURN 'not_found'; END IF;
 IF requested_ordinal IS NULL OR requested_ordinal<1
  OR requested_ordinal>jsonb_array_length(exam.specification->'tasks') THEN RETURN 'invalid'; END IF;
 IF exam.state<>'ready' THEN RETURN 'closed'; END IF;
 SELECT * INTO previous FROM examination.practical_task_focus AS f
 WHERE f.attempt_id=requested_attempt FOR UPDATE;
 IF FOUND AND previous.ordinal=requested_ordinal THEN RETURN 'unchanged'; END IF;
 IF FOUND THEN
  INSERT INTO examination.practical_task_state AS state(attempt_id,ordinal,viewed_seconds)
  VALUES(requested_attempt,previous.ordinal,
   least(86400,greatest(0,floor(extract(epoch FROM moment-previous.since))))::integer)
  ON CONFLICT(attempt_id,ordinal) DO UPDATE SET viewed_seconds=least(86400,
   state.viewed_seconds+EXCLUDED.viewed_seconds);
 END IF;
 INSERT INTO examination.practical_task_focus(attempt_id,ordinal,since)
 VALUES(requested_attempt,requested_ordinal,moment)
 ON CONFLICT(attempt_id) DO UPDATE SET ordinal=EXCLUDED.ordinal,since=EXCLUDED.since;
 RETURN 'viewed';
END
$function$;

-- Save a task's flag and draft with the revision the form was rendered with.
CREATE FUNCTION examination.save_practical_exam_task(
 session_token text,requested_attempt uuid,requested_ordinal integer,
 expected_revision integer,requested_flagged boolean,requested_draft text
)
RETURNS TABLE(status text,revision integer)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE exam record; current_revision integer;
BEGIN
 SELECT * INTO exam FROM examination.owned_practical_exam(session_token,requested_attempt);
 IF NOT FOUND THEN RETURN QUERY SELECT 'not_found'::text,NULL::integer; RETURN; END IF;
 IF requested_ordinal IS NULL OR requested_ordinal<1
  OR requested_ordinal>jsonb_array_length(exam.specification->'tasks')
  OR requested_flagged IS NULL OR requested_draft IS NULL
  OR octet_length(requested_draft)>16384 OR expected_revision IS NULL THEN
  RETURN QUERY SELECT 'invalid'::text,NULL::integer; RETURN;
 END IF;
 IF exam.state<>'ready' THEN RETURN QUERY SELECT 'closed'::text,NULL::integer; RETURN; END IF;
 INSERT INTO examination.practical_task_state(attempt_id,ordinal)
 VALUES(requested_attempt,requested_ordinal) ON CONFLICT DO NOTHING;
 SELECT state.revision INTO current_revision FROM examination.practical_task_state AS state
 WHERE state.attempt_id=requested_attempt AND state.ordinal=requested_ordinal FOR UPDATE;
 IF current_revision<>expected_revision THEN
  RETURN QUERY SELECT 'conflict'::text,current_revision; RETURN;
 END IF;
 UPDATE examination.practical_task_state AS state
 SET flagged=requested_flagged,draft=requested_draft,revision=state.revision+1
 WHERE state.attempt_id=requested_attempt AND state.ordinal=requested_ordinal;
 RETURN QUERY SELECT 'saved'::text,current_revision+1;
END
$function$;

REVOKE ALL ON FUNCTION
 examination.owned_practical_exam(text,uuid),
 examination.read_practical_exam_tasks(text,uuid),
 examination.view_practical_exam_task(text,uuid,integer),
 examination.save_practical_exam_task(text,uuid,integer,integer,boolean,text)
FROM PUBLIC;

COMMIT;
