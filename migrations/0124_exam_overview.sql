BEGIN;

-- The Simulados page: every exam the learner can see, theory and practical,
-- with its program, the program's passing percentage and the learner's own
-- attempt (one per exam) with its state and score. Visibility, including the
-- strict-exam rule that hides every other exam, comes from the two listing
-- functions, so this overview can never show an exam they would hide.
CREATE FUNCTION examination.my_exam_overview(session_token text,language text)
RETURNS TABLE(kind text,blueprint_id uuid,program_id text,passing_percent integer,
 attempt_id uuid,state text,score numeric,maximum numeric,started_at timestamptz,finished_at timestamptz)
LANGUAGE sql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
 SELECT 'theory',listed.blueprint_id,blueprint.program_id,
  CASE WHEN jsonb_typeof(inventory.document->'exam'->'passing_percent')='number'
   THEN round((inventory.document->'exam'->>'passing_percent')::numeric)::integer END,
  owned.id,owned.state,
  CASE WHEN jsonb_typeof(owned.result->'score')='number' THEN (owned.result->>'score')::numeric END,
  CASE WHEN jsonb_typeof(owned.result->'maximum')='number' THEN (owned.result->>'maximum')::numeric END,
  owned.started_at,owned.submitted_at
 FROM examination.list_blueprints_with_profile($1,$2) AS listed
 JOIN examination.blueprint AS blueprint ON blueprint.id=listed.blueprint_id
 LEFT JOIN curriculum.inventory AS inventory
  ON inventory.program_id=blueprint.program_id AND inventory.version=blueprint.curriculum_version
 LEFT JOIN examination.attempt AS owned ON owned.id=listed.attempt_id
 UNION ALL
 SELECT 'practical',listed.blueprint_id,lesson.program_id,
  CASE WHEN jsonb_typeof(inventory.document->'exam'->'passing_percent')='number'
   THEN round((inventory.document->'exam'->>'passing_percent')::numeric)::integer END,
  owned.id,owned.state,
  CASE WHEN jsonb_typeof(owned.result->'score')='number' THEN (owned.result->>'score')::numeric END,
  CASE WHEN jsonb_typeof(owned.result->'maximum')='number' THEN (owned.result->>'maximum')::numeric END,
  owned.created_at,
  CASE WHEN owned.state='completed' THEN coalesce(owned.submission_requested_at,owned.expires_at) END
 FROM examination.list_practical_blueprints_with_profile($1,$2) AS listed
 JOIN examination.practical_blueprint AS blueprint ON blueprint.id=listed.blueprint_id
 JOIN content.lesson AS lesson ON lesson.edition_id=blueprint.edition_id
 LEFT JOIN curriculum.inventory AS inventory
  ON inventory.program_id=lesson.program_id AND inventory.version=lesson.curriculum_version
 LEFT JOIN simulation.attempt AS owned ON owned.id=listed.attempt_id
$function$;

REVOKE ALL ON FUNCTION examination.my_exam_overview(text,text) FROM PUBLIC;

COMMIT;
