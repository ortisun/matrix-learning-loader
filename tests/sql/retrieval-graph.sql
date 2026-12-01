\set ON_ERROR_STOP on
BEGIN;
LOAD 'age';
SET LOCAL search_path=pg_catalog,ag_catalog;

CREATE ROLE retrieval_graph_reader_test NOLOGIN;
CREATE ROLE retrieval_graph_refresher_test NOLOGIN;
GRANT USAGE ON SCHEMA retrieval TO retrieval_graph_reader_test,retrieval_graph_refresher_test;
GRANT EXECUTE ON FUNCTION retrieval.related_editions(uuid[],text,integer)
    TO retrieval_graph_reader_test;
GRANT EXECUTE ON FUNCTION retrieval.refresh_context_graph()
    TO retrieval_graph_refresher_test;

INSERT INTO catalog.program(program_id,name,listed)
VALUES ('graph-fixture','Graph fixture',true);
INSERT INTO curriculum.inventory(program_id,version,document)
VALUES ('graph-fixture','1',
    '{"program":"graph-fixture","version":"1","domains":[{"id":"domain","objectives":[{"id":"objective-a\" }) DETACH DELETE node //","competency":"A"},{"id":"objective-b","competency":"B"}]}]}'::jsonb);

INSERT INTO content.lesson(
    program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls,edition_id
) VALUES
    ('graph-fixture','1','objective-a" }) DETACH DELETE node //','alpha',1,'en-US','Alpha old','Alpha old body',ARRAY['https://example.test/alpha'],
        '10000000-0000-0000-0000-000000000001'),
    ('graph-fixture','1','objective-a" }) DETACH DELETE node //','alpha',2,'en-US','Alpha current','Alpha current body',ARRAY['https://example.test/alpha'],
        '10000000-0000-0000-0000-000000000002'),
    ('graph-fixture','1','objective-a" }) DETACH DELETE node //','beta',1,'en-US','Beta English','Beta English body',ARRAY['https://example.test/beta'],
        '10000000-0000-0000-0000-000000000003'),
    ('graph-fixture','1','objective-a" }) DETACH DELETE node //','beta',1,'pt-BR','Beta Portuguese','Beta Portuguese body',ARRAY['https://example.test/beta'],
        '10000000-0000-0000-0000-000000000004'),
    ('graph-fixture','1','objective-b','gamma',1,'en-US','Gamma','Gamma body',ARRAY['https://example.test/gamma'],
        '10000000-0000-0000-0000-000000000005'),
    ('graph-fixture','1','objective-a" }) DETACH DELETE node //','draft',1,'en-US','Draft','Draft body',ARRAY['https://example.test/draft'],
        '10000000-0000-0000-0000-000000000006');

INSERT INTO content.approval(
    program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale
)
SELECT program_id,curriculum_version,lesson_id,locale,revision,'graph-reviewer','Graph smoke fixture'
FROM content.lesson WHERE lesson_id <> 'draft';

INSERT INTO identity.membership(tenant_id,user_id)
VALUES ('20000000-0000-0000-0000-000000000001','20000000-0000-0000-0000-000000000002');
INSERT INTO workspace.note(tenant_id,author_id,edition_id,body)
VALUES ('20000000-0000-0000-0000-000000000001','20000000-0000-0000-0000-000000000002',
        '10000000-0000-0000-0000-000000000001','private-note-sentinel');

DO $test$
DECLARE
    projected record;
    edition_nodes integer;
    objective_nodes integer;
    covers_edges integer;
    candidates uuid[];
    private_parameters ag_catalog.agtype;
    draft_parameters ag_catalog.agtype;
    tamper_parameters ag_catalog.agtype;
BEGIN
    private_parameters := '{"sentinel":"private-note-sentinel"}'::ag_catalog.agtype;
    draft_parameters := '{"edition_id":"10000000-0000-0000-0000-000000000006"}'::ag_catalog.agtype;
    tamper_parameters := jsonb_build_object(
        'anchor_id','10000000-0000-0000-0000-000000000001',
        'target_id','10000000-0000-0000-0000-000000000005',
        'anchor_objective','objective-a" }) DETACH DELETE node //',
        'target_objective','objective-b'
    )::text::ag_catalog.agtype;
    SELECT * INTO STRICT projected FROM retrieval.refresh_context_graph();
    ASSERT projected.edition_count=5 AND projected.objective_count=2
       AND projected.relationship_count=5;
    SELECT * INTO STRICT projected FROM retrieval.refresh_context_graph();
    ASSERT projected.edition_count=5 AND projected.objective_count=2
       AND projected.relationship_count=5;

    SELECT value::text::integer INTO STRICT edition_nodes
    FROM ag_catalog.cypher('retrieval_context',$cypher$
        MATCH (edition:Edition) RETURN count(edition)
    $cypher$) AS (value ag_catalog.agtype);
    SELECT value::text::integer INTO STRICT objective_nodes
    FROM ag_catalog.cypher('retrieval_context',$cypher$
        MATCH (objective:Objective) RETURN count(objective)
    $cypher$) AS (value ag_catalog.agtype);
    SELECT value::text::integer INTO STRICT covers_edges
    FROM ag_catalog.cypher('retrieval_context',$cypher$
        MATCH (:Edition)-[relation:COVERS]->(:Objective) RETURN count(relation)
    $cypher$) AS (value ag_catalog.agtype);
    ASSERT (edition_nodes,objective_nodes,covers_edges)=(5,2,5);
    ASSERT NOT EXISTS (
        SELECT FROM ag_catalog.cypher('retrieval_context',$cypher$
            MATCH (node) WHERE node.body=$sentinel RETURN node
        $cypher$,private_parameters)
        AS (node ag_catalog.agtype)
    );
    ASSERT NOT EXISTS (
        SELECT FROM ag_catalog.cypher('retrieval_context',$cypher$
            MATCH (edition:Edition) WHERE edition.edition_id=$edition_id RETURN edition
        $cypher$,draft_parameters)
        AS (edition ag_catalog.agtype)
    );

    SELECT array_agg(edition_id ORDER BY edition_id) INTO candidates
    FROM retrieval.related_editions(
        ARRAY['10000000-0000-0000-0000-000000000001'::uuid],'en-US',10
    );
    ASSERT candidates=ARRAY[
        '10000000-0000-0000-0000-000000000002'::uuid,
        '10000000-0000-0000-0000-000000000003'::uuid
    ];
    SELECT array_agg(edition_id ORDER BY edition_id) INTO candidates
    FROM retrieval.related_editions(
        ARRAY['10000000-0000-0000-0000-000000000001'::uuid],'pt-BR',10
    );
    ASSERT candidates=ARRAY['10000000-0000-0000-0000-000000000004'::uuid];

    -- Both a forged seed edge and a forged target edge must fail the canonical
    -- objective-tuple check during relational rehydration.
    PERFORM * FROM ag_catalog.cypher('retrieval_context',$cypher$
        MATCH (anchor:Edition),(target:Edition),
              (anchor_objective:Objective),(target_objective:Objective)
        WHERE anchor.edition_id=$anchor_id AND target.edition_id=$target_id
          AND anchor_objective.objective_id=$anchor_objective
          AND target_objective.objective_id=$target_objective
        CREATE (anchor)-[:COVERS]->(target_objective),
               (target)-[:COVERS]->(anchor_objective)
    $cypher$,tamper_parameters) AS (ignored ag_catalog.agtype);
    SELECT array_agg(edition_id ORDER BY edition_id) INTO candidates
    FROM retrieval.related_editions(
        ARRAY['10000000-0000-0000-0000-000000000001'::uuid],'en-US',10
    );
    ASSERT candidates=ARRAY[
        '10000000-0000-0000-0000-000000000002'::uuid,
        '10000000-0000-0000-0000-000000000003'::uuid
    ];

    ASSERT NOT EXISTS(SELECT FROM retrieval.related_editions(
        ARRAY['10000000-0000-0000-0000-000000000005'::uuid],'en-US',10));
    ASSERT NOT EXISTS(SELECT FROM retrieval.related_editions(
        ARRAY['10000000-0000-0000-0000-000000000006'::uuid],'en-US',10));
    ASSERT NOT EXISTS(SELECT FROM retrieval.related_editions(
        ARRAY['10000000-0000-0000-0000-000000000001'::uuid],'invalid',10));
    ASSERT NOT EXISTS(SELECT FROM retrieval.related_editions(
        ARRAY['10000000-0000-0000-0000-000000000001'::uuid],NULL,10));
    ASSERT NOT EXISTS(SELECT FROM retrieval.related_editions(
        ARRAY['10000000-0000-0000-0000-000000000001'::uuid],'en-US',0));
    ASSERT NOT EXISTS(SELECT FROM retrieval.related_editions(
        ARRAY['10000000-0000-0000-0000-000000000001'::uuid],'en-US',NULL));
    ASSERT NOT EXISTS(SELECT FROM retrieval.related_editions(
        ARRAY(SELECT gen_random_uuid() FROM generate_series(1,51)),'en-US',10));
END
$test$;

-- A newly approved revision becomes canonical before the graph refresh. The stale
-- graph ID must not rehydrate as a published result.
INSERT INTO content.lesson(
    program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls,edition_id
) VALUES ('graph-fixture','1','objective-a" }) DETACH DELETE node //','beta',2,'en-US','Beta current','Beta current body',
          ARRAY['https://example.test/beta'],'10000000-0000-0000-0000-000000000007');
INSERT INTO content.approval(
    program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale
) VALUES ('graph-fixture','1','beta','en-US',2,'graph-reviewer','Graph smoke fixture');

DO $test$
DECLARE candidates uuid[];
BEGIN
    SELECT array_agg(edition_id ORDER BY edition_id) INTO candidates
    FROM retrieval.related_editions(
        ARRAY['10000000-0000-0000-0000-000000000001'::uuid],'en-US',10
    );
    ASSERT candidates=ARRAY['10000000-0000-0000-0000-000000000002'::uuid];
    PERFORM retrieval.refresh_context_graph();
    SELECT array_agg(edition_id ORDER BY edition_id) INTO candidates
    FROM retrieval.related_editions(
        ARRAY['10000000-0000-0000-0000-000000000001'::uuid],'en-US',10
    );
    ASSERT candidates=ARRAY[
        '10000000-0000-0000-0000-000000000002'::uuid,
        '10000000-0000-0000-0000-000000000007'::uuid
    ];
END
$test$;

DO $test$
BEGIN
    ASSERT NOT has_schema_privilege('public','retrieval_context','USAGE');
    ASSERT NOT has_function_privilege('public',
        'retrieval.refresh_context_graph()','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'retrieval.related_editions(uuid[],text,integer)','EXECUTE');
    ASSERT NOT has_schema_privilege('retrieval_graph_reader_test','retrieval_context','USAGE');
    ASSERT NOT has_function_privilege('retrieval_graph_reader_test',
        'retrieval.refresh_context_graph()','EXECUTE');
    ASSERT NOT has_function_privilege('retrieval_graph_refresher_test',
        'retrieval.related_editions(uuid[],text,integer)','EXECUTE');
END
$test$;

SET LOCAL ROLE retrieval_graph_reader_test;
DO $test$
BEGIN
    ASSERT (SELECT count(*) FROM retrieval.related_editions(
        ARRAY['10000000-0000-0000-0000-000000000001'::uuid],'en-US',10))=2;
    BEGIN
        PERFORM count(*) FROM retrieval_context."Edition";
        RAISE EXCEPTION 'reader unexpectedly accessed the AGE projection';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
END
$test$;
RESET ROLE;

SET LOCAL ROLE retrieval_graph_refresher_test;
DO $test$
DECLARE projected record;
BEGIN
    SELECT * INTO STRICT projected FROM retrieval.refresh_context_graph();
    ASSERT projected.edition_count=6 AND projected.objective_count=2
       AND projected.relationship_count=6;
END
$test$;
RESET ROLE;

ROLLBACK;
