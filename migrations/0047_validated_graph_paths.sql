BEGIN;

CREATE FUNCTION retrieval.related_edition_paths(
    anchor_ids uuid[],language text,result_limit integer
)
RETURNS TABLE(edition_id uuid,revision integer,graph_path jsonb)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,ag_catalog,pg_temp AS $function$
DECLARE
    approved_anchor_ids uuid[];
    approved_scopes jsonb;
    parameters ag_catalog.agtype;
BEGIN
    IF language IS NULL OR result_limit IS NULL
       OR language NOT IN ('en-US','pt-BR')
       OR result_limit NOT BETWEEN 1 AND 50
       OR coalesce(cardinality(anchor_ids),0) NOT BETWEEN 1 AND 50 THEN
        RETURN;
    END IF;

    SELECT array_agg(approved.edition_id ORDER BY approved.edition_id),
           jsonb_agg(DISTINCT jsonb_build_object(
               'program_id',approved.program_id,'curriculum_version',approved.curriculum_version))
    INTO approved_anchor_ids,approved_scopes
    FROM content.approved_edition approved
    WHERE approved.edition_id=ANY(anchor_ids);
    IF cardinality(approved_anchor_ids) IS NULL THEN RETURN; END IF;

    parameters := jsonb_build_object(
        'anchor_ids',approved_anchor_ids,
        'scopes',approved_scopes,
        'language',language
    )::text::ag_catalog.agtype;
    LOAD 'age';

    RETURN QUERY
    WITH RECURSIVE graph_anchors AS (
        SELECT anchor.id::text,anchor.program::text,anchor.curriculum::text,anchor.objective::text
        FROM ag_catalog.cypher('retrieval_context',$cypher$
            MATCH (edition:Edition)-[:COVERS]->(objective:Objective)
            WHERE edition.edition_id IN $anchor_ids
            RETURN DISTINCT edition.edition_id,objective.program_id,objective.curriculum_version,objective.objective_id
        $cypher$,parameters) AS anchor(id ag_catalog.agtype,program ag_catalog.agtype,
                                        curriculum ag_catalog.agtype,objective ag_catalog.agtype)
    ), seeds AS MATERIALIZED (
        SELECT approved.edition_id AS anchor_id,approved.program_id,approved.curriculum_version,approved.objective_id
        FROM content.approved_edition approved
        JOIN graph_anchors anchor ON (anchor.id,anchor.program,anchor.curriculum,anchor.objective)=
            (approved.edition_id::text,approved.program_id,approved.curriculum_version,approved.objective_id)
        WHERE approved.edition_id=ANY(approved_anchor_ids)
    ), scopes AS (
        SELECT DISTINCT seed.program_id,seed.curriculum_version FROM seeds seed
    ), graph_edges AS (
        SELECT edge.program::text,edge.curriculum::text,edge.dependent::text,edge.required::text,
               edge.release::text,edge.digest::text
        FROM ag_catalog.cypher('retrieval_context',$cypher$
            MATCH (dependent:Objective)-[edge:REQUIRES]->(required:Objective)
            WHERE {program_id:dependent.program_id,curriculum_version:dependent.curriculum_version} IN $scopes
              AND required.program_id=dependent.program_id
              AND required.curriculum_version=dependent.curriculum_version
            RETURN DISTINCT dependent.program_id,dependent.curriculum_version,dependent.objective_id,
                            required.objective_id,edge.release_revision,edge.material_digest
        $cypher$,parameters) AS edge(program ag_catalog.agtype,curriculum ag_catalog.agtype,
                                       dependent ag_catalog.agtype,required ag_catalog.agtype,
                                       release ag_catalog.agtype,digest ag_catalog.agtype)
    ), valid_edges AS MATERIALIZED (
        SELECT approved.program_id,approved.curriculum_version,approved.objective_id,approved.prerequisite_id,
               approved.release_revision,approved.material_digest
        FROM scopes scope
        JOIN curriculum.active_prerequisite_edges approved USING(program_id,curriculum_version)
        JOIN graph_edges edge ON
            (edge.program,edge.curriculum,edge.dependent,edge.required,edge.release,edge.digest)=
            (approved.program_id,approved.curriculum_version,approved.objective_id,approved.prerequisite_id,
             approved.release_revision::text,approved.material_digest)
    ), walk(anchor_id,program_id,curriculum_version,objective_id,depth) AS (
        SELECT seed.anchor_id,seed.program_id,seed.curriculum_version,seed.objective_id,0 FROM seeds seed
        UNION
        SELECT path.anchor_id,path.program_id,path.curriculum_version,edge.prerequisite_id,path.depth+1
        FROM walk path
        JOIN valid_edges edge USING(program_id,curriculum_version,objective_id)
        WHERE path.depth<3
    ), distance AS MATERIALIZED (
        -- Deduplicate the frontier by vertex and depth before reconstructing
        -- one witness path, so diamonds do not multiply the complete paths.
        SELECT step.anchor_id,step.program_id,step.curriculum_version,step.objective_id,min(step.depth) AS depth
        FROM walk step
        GROUP BY step.anchor_id,step.program_id,step.curriculum_version,step.objective_id
    ), parents AS MATERIALIZED (
        SELECT DISTINCT ON (step.anchor_id,step.program_id,step.curriculum_version,step.objective_id)
               step.*,edge.objective_id AS previous_objective,edge.release_revision,edge.material_digest
        FROM distance step
        JOIN valid_edges edge
          ON (edge.program_id,edge.curriculum_version,edge.prerequisite_id)=
             (step.program_id,step.curriculum_version,step.objective_id)
        JOIN distance previous
          ON (previous.anchor_id,previous.program_id,previous.curriculum_version,previous.objective_id,previous.depth)=
             (step.anchor_id,edge.program_id,edge.curriculum_version,edge.objective_id,step.depth-1)
        WHERE step.depth>0
        ORDER BY step.anchor_id,step.program_id,step.curriculum_version,step.objective_id,edge.objective_id COLLATE "C"
    ), paths(anchor_id,program_id,curriculum_version,objective_id,depth,route,prerequisite_release) AS (
        SELECT seed.anchor_id,seed.program_id,seed.curriculum_version,seed.objective_id,0,
               ARRAY[seed.objective_id],NULL::jsonb
        FROM seeds seed
        UNION ALL
        SELECT child.anchor_id,child.program_id,child.curriculum_version,child.objective_id,child.depth,
               path.route||child.objective_id,
               jsonb_build_object('revision',child.release_revision,'material_digest',child.material_digest)
        FROM paths path
        JOIN parents child
          ON (child.anchor_id,child.program_id,child.curriculum_version,child.previous_objective)=
             (path.anchor_id,path.program_id,path.curriculum_version,path.objective_id)
    ), graph_destinations AS (
        SELECT target.id::text,target.program::text,target.curriculum::text,target.objective::text
        FROM ag_catalog.cypher('retrieval_context',$cypher$
            MATCH (edition:Edition)-[:COVERS]->(objective:Objective)
            WHERE {program_id:objective.program_id,curriculum_version:objective.curriculum_version} IN $scopes
              AND edition.locale=$language
              AND NOT (edition.edition_id IN $anchor_ids)
            RETURN DISTINCT edition.edition_id,objective.program_id,objective.curriculum_version,objective.objective_id
        $cypher$,parameters) AS target(id ag_catalog.agtype,program ag_catalog.agtype,
                                        curriculum ag_catalog.agtype,objective ag_catalog.agtype)
    ), candidates AS (
        SELECT published.edition_id,published.revision,path.*
        FROM paths path
        JOIN graph_destinations target
          ON (target.program,target.curriculum,target.objective)=
             (path.program_id,path.curriculum_version,path.objective_id)
        JOIN content.published_lesson published
          ON (published.edition_id::text,published.program_id,published.curriculum_version,published.objective_id)=
             (target.id,target.program,target.curriculum,target.objective)
        WHERE published.locale=language
          AND NOT (published.edition_id=ANY(approved_anchor_ids))
    ), ranked AS (
        SELECT candidate.*,
               count(*) OVER(PARTITION BY candidate.edition_id,candidate.depth) AS shared_anchors,
               row_number() OVER(PARTITION BY candidate.edition_id
                                 ORDER BY candidate.depth,candidate.anchor_id) AS witness
        FROM candidates candidate
    )
    SELECT ranked.edition_id,ranked.revision,jsonb_build_object(
        'anchor_edition_id',ranked.anchor_id,
        'program_id',ranked.program_id,
        'curriculum_version',ranked.curriculum_version,
        'objectives',ranked.route,
        'prerequisite_release',ranked.prerequisite_release
    )
    FROM ranked
    WHERE ranked.witness=1
    ORDER BY ranked.depth,ranked.shared_anchors DESC,ranked.edition_id
    LIMIT result_limit;
END
$function$;

REVOKE ALL ON FUNCTION retrieval.related_edition_paths(uuid[],text,integer) FROM PUBLIC;

-- Preserve the narrow edition lookup and its existing role grants.
CREATE OR REPLACE FUNCTION retrieval.related_editions(
    anchor_ids uuid[],language text,result_limit integer
)
RETURNS TABLE(edition_id uuid,revision integer)
LANGUAGE sql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
    SELECT candidate.edition_id,candidate.revision
    FROM retrieval.related_edition_paths(anchor_ids,language,result_limit) WITH ORDINALITY candidate
    ORDER BY candidate.ordinality
$function$;

COMMIT;
