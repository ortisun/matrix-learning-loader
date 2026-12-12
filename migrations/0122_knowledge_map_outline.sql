BEGIN;

-- The outline of one of the learner's tracks for the knowledge map: the
-- curriculum inventory's domains in order, with their titles in the locale,
-- each domain's objectives, and the approved prerequisite edges. The web
-- login reads none of these relations directly, and the map only shows a
-- program the learner follows as an active track.
CREATE FUNCTION workspace.knowledge_map_outline(
    session_token text,requested_program uuid,requested_version text,requested_locale text
)
RETURNS jsonb LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; track record; answer jsonb;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,false);
 IF authority.status<>'authorized' OR requested_locale NOT IN ('en-US','pt-BR') THEN
  RETURN jsonb_build_object('status',CASE WHEN authority.status='restricted'
   THEN 'restricted' ELSE 'unavailable' END);
 END IF;
 SELECT learner.program_id,learner.curriculum_version,inventory.document INTO track
 FROM workspace.learner_track AS learner
 JOIN catalog.program AS program ON program.program_id=learner.program_id
 JOIN curriculum.inventory AS inventory
  ON inventory.program_id=learner.program_id AND inventory.version=learner.curriculum_version
 WHERE (learner.tenant_id,learner.learner_id)=(authority.tenant_id,authority.learner_id)
  AND learner.archived_at IS NULL
  AND program.public_id=requested_program
  AND learner.curriculum_version=requested_version
 LIMIT 1;
 IF NOT FOUND THEN
  RETURN jsonb_build_object('status','not_found');
 END IF;
 SELECT jsonb_build_object(
  'status','ok',
  'program',track.program_id,
  'domains',coalesce((
   SELECT jsonb_agg(jsonb_build_object(
    'id',domains.entry->>'id',
    'title',coalesce(CASE jsonb_typeof(domains.entry->'title')
      WHEN 'object' THEN coalesce(nullif(btrim(domains.entry->'title'->>requested_locale),''),
                                  nullif(btrim(domains.entry->'title'->>'en-US'),''))
      WHEN 'string' THEN nullif(btrim(domains.entry->>'title'),'') END,
     domains.entry->>'id'),
    'objectives',coalesce((
     SELECT jsonb_agg(jsonb_build_object(
      'id',objectives.entry->>'id',
      'competency',coalesce(objectives.entry->>'competency',objectives.entry->>'id'))
      ORDER BY objectives.position)
     FROM jsonb_array_elements(domains.entry->'objectives')
      WITH ORDINALITY AS objectives(entry,position)
     WHERE objectives.entry->>'id' IS NOT NULL),'[]'::jsonb))
    ORDER BY domains.position)
   FROM jsonb_array_elements(track.document->'domains') WITH ORDINALITY AS domains(entry,position)
   WHERE domains.entry->>'id' IS NOT NULL),'[]'::jsonb),
  'edges',coalesce((
   SELECT jsonb_agg(jsonb_build_object('from',edge.prerequisite_id,'to',edge.objective_id)
    ORDER BY edge.prerequisite_id,edge.objective_id)
   FROM curriculum.active_prerequisite_edges AS edge
   WHERE edge.program_id=track.program_id AND edge.curriculum_version=track.curriculum_version),'[]'::jsonb)
 ) INTO answer;
 RETURN answer;
END
$function$;

REVOKE ALL ON FUNCTION workspace.knowledge_map_outline(text,uuid,text,text) FROM PUBLIC;

COMMIT;
