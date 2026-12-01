-- Rebuildable public graph projection. PostgreSQL content tables remain authoritative.
BEGIN;
LOAD 'age';
SET LOCAL search_path=pg_catalog,ag_catalog;
SELECT ag_catalog.create_graph('retrieval_context');
SELECT ag_catalog.create_vlabel('retrieval_context','Edition');
SELECT ag_catalog.create_vlabel('retrieval_context','Objective');
SELECT ag_catalog.create_elabel('retrieval_context','COVERS');

REVOKE ALL ON SCHEMA retrieval_context FROM PUBLIC;
REVOKE ALL ON ALL TABLES IN SCHEMA retrieval_context FROM PUBLIC;
REVOKE ALL ON ALL SEQUENCES IN SCHEMA retrieval_context FROM PUBLIC;

CREATE FUNCTION retrieval.refresh_context_graph()
RETURNS TABLE(edition_count bigint,objective_count bigint,relationship_count bigint)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,ag_catalog,pg_temp AS $function$
DECLARE
    edition record;
    parameters ag_catalog.agtype;
BEGIN
    -- A transaction-scoped lock makes two rebuilds serialize. Readers retain their
    -- previous MVCC snapshot until the replacement projection commits.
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

    RETURN QUERY
    SELECT (SELECT count(*) FROM ONLY retrieval_context."Edition")::bigint,
           (SELECT count(*) FROM ONLY retrieval_context."Objective")::bigint,
           (SELECT count(*) FROM ONLY retrieval_context."COVERS")::bigint;
END
$function$;

CREATE FUNCTION retrieval.related_editions(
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

    -- Only public, approved anchors enter AGE. This also removes duplicates and
    -- rejects stale, draft, unlisted, or invented UUIDs before graph expansion.
    SELECT array_agg(candidate.edition_id ORDER BY candidate.edition_id)
    INTO approved_anchor_ids
    FROM (
        SELECT DISTINCT approved.edition_id
        FROM content.approved_edition approved
        WHERE approved.edition_id=ANY(anchor_ids)
    ) candidate;
    IF coalesce(cardinality(approved_anchor_ids),0)=0 THEN RETURN; END IF;

    parameters := pg_catalog.jsonb_build_object(
        'anchor_ids',approved_anchor_ids,
        'language',language
    )::text::ag_catalog.agtype;
    LOAD 'age';

    RETURN QUERY
    WITH canonical_anchor_context AS (
        SELECT DISTINCT approved.program_id,approved.curriculum_version,approved.objective_id
        FROM content.approved_edition approved
        WHERE approved.edition_id=ANY(approved_anchor_ids)
    ), graph_candidates AS (
        SELECT candidate::pg_catalog.text AS graph_edition_id,
               graph_program::pg_catalog.text AS program_id,
               graph_curriculum::pg_catalog.text AS curriculum_version,
               graph_objective::pg_catalog.text AS objective_id,
               shared::pg_catalog.text::pg_catalog.int4 AS shared_anchors
        FROM ag_catalog.cypher('retrieval_context',$cypher$
            MATCH (anchor:Edition)-[:COVERS]->(objective:Objective)<-[:COVERS]-(related:Edition)
            WHERE anchor.edition_id IN $anchor_ids
              AND related.locale = $language
              AND NOT (related.edition_id IN $anchor_ids)
            WITH related.edition_id AS edition_id,objective,
                 count(DISTINCT anchor.edition_id) AS shared_anchors
            RETURN edition_id,objective.program_id,objective.curriculum_version,
                   objective.objective_id,shared_anchors
        $cypher$,parameters) AS (
            candidate ag_catalog.agtype,
            graph_program ag_catalog.agtype,
            graph_curriculum ag_catalog.agtype,
            graph_objective ag_catalog.agtype,
            shared ag_catalog.agtype
        )
    ), validated_candidates AS (
        SELECT published.edition_id,published.revision,
               max(graph.shared_anchors) AS shared_anchors
        FROM graph_candidates graph
        JOIN content.published_lesson published
          ON published.edition_id::pg_catalog.text=graph.graph_edition_id
        JOIN canonical_anchor_context anchor
          ON anchor.program_id=published.program_id
         AND anchor.curriculum_version=published.curriculum_version
         AND anchor.objective_id=published.objective_id
        WHERE graph.program_id=published.program_id
          AND graph.curriculum_version=published.curriculum_version
          AND graph.objective_id=published.objective_id
          AND published.locale=language
        GROUP BY published.edition_id,published.revision
    )
    SELECT candidate.edition_id,candidate.revision
    FROM validated_candidates candidate
    ORDER BY candidate.shared_anchors DESC,candidate.edition_id
    LIMIT result_limit;
END
$function$;

REVOKE ALL ON FUNCTION retrieval.refresh_context_graph() FROM PUBLIC;
REVOKE ALL ON FUNCTION retrieval.related_editions(uuid[],text,integer) FROM PUBLIC;
COMMIT;
