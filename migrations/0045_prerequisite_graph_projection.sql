BEGIN;

-- Select one complete approved release before expanding its edges. If that
-- release records no requirements, it intentionally contributes no rows and
-- never falls back to an older release.
CREATE VIEW curriculum.active_prerequisite_edges WITH (security_barrier=true) AS
WITH approved_release AS (
    SELECT stored.program_id,stored.curriculum_version,stored.revision,
           stored.material_digest,stored.objectives,
           row_number() OVER (
               PARTITION BY stored.program_id,stored.curriculum_version
               ORDER BY stored.revision DESC
           ) AS release_rank
    FROM catalog.program program
    JOIN curriculum.prerequisite_set stored
      ON stored.program_id=program.program_id
    JOIN curriculum.prerequisite_approval approval
      ON approval.program_id=stored.program_id
     AND approval.curriculum_version=stored.curriculum_version
     AND approval.revision=stored.revision
     AND approval.material_digest=stored.material_digest
    WHERE program.listed
),active_release AS (
    SELECT release.program_id,release.curriculum_version,release.revision,
           release.material_digest,release.objectives
    FROM approved_release release WHERE release.release_rank=1
)
SELECT release.program_id,
       release.curriculum_version,
       dependent->>'objective_id' AS objective_id,
       prerequisite->>'objective_id' AS prerequisite_id,
       release.revision AS release_revision,
       release.material_digest
FROM active_release release
CROSS JOIN LATERAL pg_catalog.jsonb_array_elements(release.objectives) dependent
CROSS JOIN LATERAL pg_catalog.jsonb_array_elements(dependent->'requires') prerequisite;

REVOKE ALL ON curriculum.active_prerequisite_edges FROM PUBLIC;

-- Preserve the existing planner ABI and ACL while routing every consumer
-- through the canonical release-selection policy above.
CREATE OR REPLACE FUNCTION curriculum.published_prerequisites(
    study_program text,study_version text
)
RETURNS TABLE(objective_id text,prerequisite_id text)
LANGUAGE sql STABLE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
    SELECT edge.objective_id,edge.prerequisite_id
    FROM curriculum.active_prerequisite_edges edge
    WHERE edge.program_id=study_program
      AND edge.curriculum_version=study_version
    ORDER BY edge.objective_id COLLATE "C",edge.prerequisite_id COLLATE "C"
$function$;

LOAD 'age';
SET LOCAL search_path=pg_catalog,ag_catalog;
SELECT ag_catalog.create_elabel('retrieval_context','REQUIRES');

-- New graph relations must remain private even if the database owner's default
-- privileges change. Trusted callers use scoped SECURITY DEFINER functions.
REVOKE ALL ON SCHEMA retrieval_context FROM PUBLIC;
REVOKE ALL ON ALL TABLES IN SCHEMA retrieval_context FROM PUBLIC;
REVOKE ALL ON ALL SEQUENCES IN SCHEMA retrieval_context FROM PUBLIC;

CREATE OR REPLACE FUNCTION retrieval.refresh_context_graph()
RETURNS TABLE(edition_count bigint,objective_count bigint,relationship_count bigint)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,ag_catalog,pg_temp AS $function$
DECLARE
    edition record;
    prerequisite record;
    parameters ag_catalog.agtype;
BEGIN
    -- Keep the original lock key and acquire it before every projection read or
    -- graph write. Invalidation uses the same lock before its singleton row.
    PERFORM pg_catalog.pg_advisory_xact_lock(
        pg_catalog.hashtextextended('retrieval.refresh_context_graph',0)
    );
    LOAD 'age';

    PERFORM * FROM ag_catalog.cypher('retrieval_context',$cypher$
        MATCH (node) DETACH DELETE node
    $cypher$) AS (ignored ag_catalog.agtype);

    FOR edition IN
        SELECT edition_id,program_id,curriculum_version,objective_id,locale
        FROM content.approved_edition
        ORDER BY edition_id
    LOOP
        parameters := pg_catalog.jsonb_build_object(
            'edition_id',edition.edition_id::text,
            'program_id',edition.program_id,
            'curriculum_version',edition.curriculum_version,
            'objective_id',edition.objective_id,
            'locale',edition.locale
        )::text::ag_catalog.agtype;

        PERFORM * FROM ag_catalog.cypher('retrieval_context',$cypher$
            MERGE (objective:Objective {
                program_id: $program_id,
                curriculum_version: $curriculum_version,
                objective_id: $objective_id
            })
            CREATE (edition:Edition {
                edition_id: $edition_id,
                locale: $locale
            })-[:COVERS]->(objective)
        $cypher$,parameters) AS (ignored ag_catalog.agtype);
    END LOOP;

    FOR prerequisite IN
        SELECT edge.program_id,edge.curriculum_version,edge.objective_id,
               edge.prerequisite_id,edge.release_revision,edge.material_digest
        FROM curriculum.active_prerequisite_edges edge
        ORDER BY edge.program_id COLLATE "C",edge.curriculum_version COLLATE "C",
                 edge.objective_id COLLATE "C",edge.prerequisite_id COLLATE "C"
    LOOP
        parameters := pg_catalog.jsonb_build_object(
            'program_id',prerequisite.program_id,
            'curriculum_version',prerequisite.curriculum_version,
            'objective_id',prerequisite.objective_id,
            'prerequisite_id',prerequisite.prerequisite_id,
            'release_revision',prerequisite.release_revision,
            'material_digest',prerequisite.material_digest
        )::text::ag_catalog.agtype;

        PERFORM * FROM ag_catalog.cypher('retrieval_context',$cypher$
            MERGE (dependent:Objective {
                program_id: $program_id,
                curriculum_version: $curriculum_version,
                objective_id: $objective_id
            })
            MERGE (required:Objective {
                program_id: $program_id,
                curriculum_version: $curriculum_version,
                objective_id: $prerequisite_id
            })
            MERGE (dependent)-[:REQUIRES {
                release_revision: $release_revision,
                material_digest: $material_digest
            }]->(required)
        $cypher$,parameters) AS (ignored ag_catalog.agtype);
    END LOOP;

    -- Preserve the published ABI: relationship_count means COVERS, while the
    -- node count now includes prerequisite-only public objectives.
    RETURN QUERY
    SELECT (SELECT count(*) FROM ONLY retrieval_context."Edition")::bigint,
           (SELECT count(*) FROM ONLY retrieval_context."Objective")::bigint,
           (SELECT count(*) FROM ONLY retrieval_context."COVERS")::bigint;
END
$function$;

-- Only an approval changes the active prerequisite release. Authoring an
-- unreviewed set leaves the public graph untouched.
CREATE TRIGGER invalidate_context_after_prerequisite_approval
AFTER INSERT OR UPDATE OR DELETE ON curriculum.prerequisite_approval
FOR EACH ROW EXECUTE FUNCTION retrieval.invalidate_context_graph();

-- The migration itself changes projection semantics. Mark exactly one later
-- generation using the established invalidation lock order; the existing
-- opt-in scheduler decides when to rebuild it.
SELECT pg_catalog.pg_advisory_xact_lock(
    pg_catalog.hashtextextended('retrieval.refresh_context_graph',0)
);
UPDATE retrieval.context_graph_refresh
SET requested_generation=requested_generation+1,
    requested_at=clock_timestamp()
WHERE singleton;

REVOKE ALL ON curriculum.active_prerequisite_edges FROM PUBLIC;
REVOKE ALL ON SCHEMA retrieval_context FROM PUBLIC;
REVOKE ALL ON ALL TABLES IN SCHEMA retrieval_context FROM PUBLIC;
REVOKE ALL ON ALL SEQUENCES IN SCHEMA retrieval_context FROM PUBLIC;
REVOKE ALL ON FUNCTION curriculum.published_prerequisites(text,text),
    retrieval.refresh_context_graph()
FROM PUBLIC;

COMMIT;
