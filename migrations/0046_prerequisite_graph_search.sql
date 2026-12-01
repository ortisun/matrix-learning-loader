BEGIN;

CREATE OR REPLACE FUNCTION retrieval.related_editions(
    anchor_ids uuid[],language text,result_limit integer
)
RETURNS TABLE(edition_id uuid,revision integer)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,ag_catalog,pg_temp AS $function$
DECLARE
    approved_anchor_ids uuid[];
    parameters ag_catalog.agtype;
BEGIN
    IF language IS NULL OR result_limit IS NULL
       OR language NOT IN ('en-US','pt-BR')
       OR result_limit NOT BETWEEN 1 AND 50
       OR coalesce(cardinality(anchor_ids),0) NOT BETWEEN 1 AND 50 THEN
        RETURN;
    END IF;

    SELECT array_agg(approved.edition_id ORDER BY approved.edition_id)
    INTO approved_anchor_ids
    FROM content.approved_edition approved
    WHERE approved.edition_id=ANY(anchor_ids);
    IF coalesce(cardinality(approved_anchor_ids),0)=0 THEN RETURN; END IF;

    parameters := pg_catalog.jsonb_build_object(
        'anchor_ids',approved_anchor_ids,
        'language',language
    )::text::ag_catalog.agtype;
    LOAD 'age';

    RETURN QUERY
    WITH canonical_anchors AS MATERIALIZED (
        SELECT approved.edition_id::text AS id,approved.program_id,
               approved.curriculum_version,approved.objective_id
        FROM content.approved_edition approved
        WHERE approved.edition_id=ANY(approved_anchor_ids)
    ), graph_paths AS (
        SELECT path.anchor_id::text,path.candidate_id::text,path.program_id::text,
               path.curriculum_version::text,path.objective_id::text,
               path.program_id::text AS target_program,
               path.curriculum_version::text AS target_curriculum,
               path.objective_id::text AS target_objective,
               0 AS kind,NULL::text AS release_revision,NULL::text AS material_digest
        FROM ag_catalog.cypher('retrieval_context',$cypher$
            MATCH (anchor:Edition)-[:COVERS]->(objective:Objective)<-[:COVERS]-(related:Edition)
            WHERE anchor.edition_id IN $anchor_ids
              AND related.locale = $language
              AND NOT (related.edition_id IN $anchor_ids)
            RETURN DISTINCT anchor.edition_id,related.edition_id,objective.program_id,
                            objective.curriculum_version,objective.objective_id
        $cypher$,parameters) AS path(
            anchor_id ag_catalog.agtype,candidate_id ag_catalog.agtype,
            program_id ag_catalog.agtype,curriculum_version ag_catalog.agtype,objective_id ag_catalog.agtype
        )
        UNION ALL
        SELECT path.anchor_id::text,path.candidate_id::text,path.program_id::text,
               path.curriculum_version::text,path.objective_id::text,
               path.target_program::text,path.target_curriculum::text,path.target_objective::text,
               1,path.release_revision::text,path.material_digest::text
        FROM ag_catalog.cypher('retrieval_context',$cypher$
            MATCH (anchor:Edition)-[:COVERS]->(objective:Objective)
                  -[requirement:REQUIRES]->(foundation:Objective)<-[:COVERS]-(related:Edition)
            WHERE anchor.edition_id IN $anchor_ids
              AND related.locale = $language
              AND NOT (related.edition_id IN $anchor_ids)
            RETURN DISTINCT anchor.edition_id,related.edition_id,objective.program_id,
                            objective.curriculum_version,objective.objective_id,foundation.program_id,
                            foundation.curriculum_version,foundation.objective_id,
                            requirement.release_revision,requirement.material_digest
        $cypher$,parameters) AS path(
            anchor_id ag_catalog.agtype,candidate_id ag_catalog.agtype,
            program_id ag_catalog.agtype,curriculum_version ag_catalog.agtype,objective_id ag_catalog.agtype,
            target_program ag_catalog.agtype,target_curriculum ag_catalog.agtype,target_objective ag_catalog.agtype,
            release_revision ag_catalog.agtype,material_digest ag_catalog.agtype
        )
    ), validated_paths AS (
        SELECT candidate.edition_id,candidate.revision,anchor.id AS anchor_id,path.kind
        FROM graph_paths path
        JOIN canonical_anchors anchor
          ON (anchor.id,anchor.program_id,anchor.curriculum_version,anchor.objective_id)=
             (path.anchor_id,path.program_id,path.curriculum_version,path.objective_id)
        JOIN content.published_lesson candidate
          ON (candidate.edition_id::text,candidate.program_id,candidate.curriculum_version,candidate.objective_id)=
             (path.candidate_id,path.target_program,path.target_curriculum,path.target_objective)
        WHERE candidate.locale=language
          AND candidate.program_id=anchor.program_id
          AND candidate.curriculum_version=anchor.curriculum_version
          AND (path.kind=0 OR EXISTS(
              SELECT FROM curriculum.active_prerequisite_edges edge
              WHERE edge.program_id=anchor.program_id
                AND edge.curriculum_version=anchor.curriculum_version
                AND edge.objective_id=anchor.objective_id
                AND edge.prerequisite_id=candidate.objective_id
                AND edge.release_revision::text=path.release_revision
                AND edge.material_digest=path.material_digest
          ))
    ), ranked AS (
        SELECT path.edition_id,path.revision,min(path.kind) AS kind,
               CASE WHEN min(path.kind)=0
                    THEN count(DISTINCT path.anchor_id) FILTER(WHERE path.kind=0)
                    ELSE count(DISTINCT path.anchor_id) END AS shared_anchors
        FROM validated_paths path
        GROUP BY path.edition_id,path.revision
    )
    SELECT candidate.edition_id,candidate.revision
    FROM ranked candidate
    ORDER BY candidate.kind,candidate.shared_anchors DESC,candidate.edition_id
    LIMIT result_limit;
END
$function$;

COMMIT;
