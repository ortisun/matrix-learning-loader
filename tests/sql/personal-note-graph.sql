\set ON_ERROR_STOP on
BEGIN;
LOAD 'age';
SET LOCAL search_path=pg_catalog,ag_catalog;

CREATE ROLE personal_graph_reader_test NOLOGIN;
CREATE ROLE personal_graph_untrusted_test NOLOGIN;
GRANT USAGE ON SCHEMA workspace TO personal_graph_reader_test;
GRANT EXECUTE ON FUNCTION
    workspace.read_personal_note_graph(text,uuid,uuid,integer)
TO personal_graph_reader_test;

DO $test$
BEGIN
    ASSERT pg_catalog.has_function_privilege(
        'personal_graph_reader_test',
        'workspace.read_personal_note_graph(text,uuid,uuid,integer)','EXECUTE'
    );
    ASSERT NOT pg_catalog.has_function_privilege(
        'personal_graph_untrusted_test',
        'workspace.read_personal_note_graph(text,uuid,uuid,integer)','EXECUTE'
    );
    ASSERT NOT pg_catalog.has_schema_privilege(
        'personal_graph_reader_test','personal_knowledge','USAGE'
    );
    ASSERT NOT pg_catalog.has_table_privilege(
        'personal_graph_reader_test','personal_knowledge."PersonalNote"','SELECT'
    );
    ASSERT NOT pg_catalog.has_table_privilege(
        'personal_graph_reader_test','personal_knowledge."NOTE_LINK"','SELECT'
    );
    ASSERT NOT pg_catalog.has_table_privilege(
        'personal_graph_reader_test','workspace.note_link','SELECT'
    );
    ASSERT NOT pg_catalog.has_table_privilege(
        'personal_graph_reader_test','workspace.personal_graph_note','SELECT'
    );
END
$test$;

INSERT INTO identity.membership(tenant_id,user_id) VALUES
('57000000-0000-0000-0000-000000000001','57000000-0000-0000-0000-000000000101'),
('57000000-0000-0000-0000-000000000001','57000000-0000-0000-0000-000000000102'),
('57000000-0000-0000-0000-000000000002','57000000-0000-0000-0000-000000000101'),
('57000000-0000-0000-0000-000000000002','57000000-0000-0000-0000-000000000103');

INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at) VALUES
(public.digest(repeat('a',64),'sha256'),'57000000-0000-0000-0000-000000000001','57000000-0000-0000-0000-000000000101',clock_timestamp()+interval '1 hour'),
(public.digest(repeat('b',64),'sha256'),'57000000-0000-0000-0000-000000000001','57000000-0000-0000-0000-000000000102',clock_timestamp()+interval '1 hour'),
(public.digest(repeat('c',64),'sha256'),'57000000-0000-0000-0000-000000000002','57000000-0000-0000-0000-000000000101',clock_timestamp()+interval '1 hour'),
(public.digest(repeat('d',64),'sha256'),'57000000-0000-0000-0000-000000000002','57000000-0000-0000-0000-000000000103',clock_timestamp()+interval '1 hour');

INSERT INTO catalog.program(program_id,name,listed)
VALUES('personal-graph-fixture','Personal graph fixture',true);
INSERT INTO curriculum.inventory(program_id,version,document)
VALUES('personal-graph-fixture','1',
       '{"program":"personal-graph-fixture","version":"1","domains":[{"id":"personal","objectives":[{"id":"notes","competency":"Link personal notes"}]}]}'::jsonb);

INSERT INTO content.lesson(
    program_id,curriculum_version,objective_id,lesson_id,revision,locale,
    title,body,source_urls,edition_id
) VALUES
('personal-graph-fixture','1','notes','focus',1,'en-US','Focus title','focus-private-body-sentinel',ARRAY['https://example.test/focus'],'57000000-0000-0000-0000-000000001001'),
('personal-graph-fixture','1','notes','outgoing',1,'en-US','Outgoing title','outgoing-private-body-sentinel',ARRAY['https://example.test/outgoing'],'57000000-0000-0000-0000-000000001002'),
('personal-graph-fixture','1','notes','incoming',1,'pt-BR','Título de entrada','incoming-private-body-sentinel',ARRAY['https://example.test/incoming'],'57000000-0000-0000-0000-000000001003'),
('personal-graph-fixture','1','notes','paged',1,'en-US','Paged title','paged-private-body-sentinel',ARRAY['https://example.test/paged'],'57000000-0000-0000-0000-000000001004'),
('personal-graph-fixture','1','notes','foreign-focus',1,'en-US','Foreign focus','foreign-focus-private-body-sentinel',ARRAY['https://example.test/foreign-focus'],'57000000-0000-0000-0000-000000001005'),
('personal-graph-fixture','1','notes','foreign-target',1,'en-US','Foreign target','foreign-target-private-body-sentinel',ARRAY['https://example.test/foreign-target'],'57000000-0000-0000-0000-000000001006');

INSERT INTO content.approval(
    program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale
)
SELECT lesson.program_id,lesson.curriculum_version,lesson.lesson_id,lesson.locale,
       lesson.revision,'personal-graph-reviewer','Synthetic personal graph fixture'
FROM content.lesson lesson
WHERE lesson.program_id='personal-graph-fixture';

INSERT INTO workspace.note(note_id,tenant_id,author_id,edition_id,body) VALUES
('57100000-0000-0000-0000-000000000001','57000000-0000-0000-0000-000000000001','57000000-0000-0000-0000-000000000101','57000000-0000-0000-0000-000000001001','owner-focus-note-private-sentinel'),
('57100000-0000-0000-0000-000000000002','57000000-0000-0000-0000-000000000001','57000000-0000-0000-0000-000000000101','57000000-0000-0000-0000-000000001002','owner-outgoing-note-private-sentinel'),
('57100000-0000-0000-0000-000000000003','57000000-0000-0000-0000-000000000001','57000000-0000-0000-0000-000000000101','57000000-0000-0000-0000-000000001003','owner-incoming-note-private-sentinel'),
('57100000-0000-0000-0000-000000000004','57000000-0000-0000-0000-000000000001','57000000-0000-0000-0000-000000000101','57000000-0000-0000-0000-000000001004','owner-paged-note-private-sentinel'),
('57100000-0000-0000-0000-000000000011','57000000-0000-0000-0000-000000000001','57000000-0000-0000-0000-000000000102','57000000-0000-0000-0000-000000001001','peer-focus-note-private-sentinel'),
('57100000-0000-0000-0000-000000000012','57000000-0000-0000-0000-000000000001','57000000-0000-0000-0000-000000000102','57000000-0000-0000-0000-000000001002','peer-target-note-private-sentinel'),
('57100000-0000-0000-0000-000000000021','57000000-0000-0000-0000-000000000002','57000000-0000-0000-0000-000000000101','57000000-0000-0000-0000-000000001005','other-tenant-focus-private-sentinel'),
('57100000-0000-0000-0000-000000000022','57000000-0000-0000-0000-000000000002','57000000-0000-0000-0000-000000000101','57000000-0000-0000-0000-000000001006','other-tenant-target-private-sentinel');

-- Every insert must synchronously create the exact owner-scoped projection.
INSERT INTO workspace.note_link(
    id,tenant_id,author_id,source_note_id,target_note_id,kind
) VALUES
('57200000-0000-0000-0000-000000000001','57000000-0000-0000-0000-000000000001','57000000-0000-0000-0000-000000000101','57100000-0000-0000-0000-000000000001','57100000-0000-0000-0000-000000000002','explains'),
('57200000-0000-0000-0000-000000000002','57000000-0000-0000-0000-000000000001','57000000-0000-0000-0000-000000000101','57100000-0000-0000-0000-000000000003','57100000-0000-0000-0000-000000000001','contrasts_with'),
('57200000-0000-0000-0000-000000000003','57000000-0000-0000-0000-000000000001','57000000-0000-0000-0000-000000000101','57100000-0000-0000-0000-000000000001','57100000-0000-0000-0000-000000000004','related_to'),
('57200000-0000-0000-0000-000000000011','57000000-0000-0000-0000-000000000001','57000000-0000-0000-0000-000000000102','57100000-0000-0000-0000-000000000011','57100000-0000-0000-0000-000000000012','related_to'),
('57200000-0000-0000-0000-000000000021','57000000-0000-0000-0000-000000000002','57000000-0000-0000-0000-000000000101','57100000-0000-0000-0000-000000000021','57100000-0000-0000-0000-000000000022','explains');

DO $test$
DECLARE
    projected_edges integer;
    projected_vertices integer;
    safe_vertices boolean;
    safe_edges boolean;
BEGIN
    SELECT count(*)::integer INTO projected_vertices
    FROM ONLY personal_knowledge."PersonalNote";
    SELECT count(*)::integer INTO projected_edges
    FROM ONLY personal_knowledge."NOTE_LINK";
    SELECT bool_and(properties::text NOT LIKE '%body%'
                    AND properties::text NOT LIKE '%title%'
                    AND properties::text NOT LIKE '%edition%')
    INTO safe_vertices FROM ONLY personal_knowledge."PersonalNote";
    SELECT bool_and(properties::text NOT LIKE '%kind%'
                    AND properties::text NOT LIKE '%created_at%')
    INTO safe_edges FROM ONLY personal_knowledge."NOTE_LINK";
    ASSERT projected_vertices=8 AND projected_edges=5,
           'each canonical owner graph must project synchronously';
    ASSERT safe_vertices AND safe_edges,
           'projection must contain IDs and scope only, never bodies or hydrated metadata';
END
$test$;

SET LOCAL ROLE personal_graph_reader_test;
DO $test$
DECLARE
    graph jsonb;
    first_page jsonb;
    second_page jsonb;
BEGIN
    BEGIN
        PERFORM * FROM ag_catalog.cypher('personal_knowledge',$cypher$
            MATCH (node:PersonalNote) RETURN node.note_id
        $cypher$) AS raw_graph(note_id ag_catalog.agtype);
        RAISE EXCEPTION 'restricted reader accessed raw personal graph rows';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;

    ASSERT workspace.read_personal_note_graph(
        repeat('0',64),'57100000-0000-0000-0000-000000000001',NULL,10
    )->>'status'='unauthenticated';
    ASSERT workspace.read_personal_note_graph(
        repeat('a',64),NULL,NULL,10
    )->>'status'='invalid';
    ASSERT workspace.read_personal_note_graph(
        repeat('a',64),'57100000-0000-0000-0000-000000000001',NULL,0
    )->>'status'='invalid';
    ASSERT workspace.read_personal_note_graph(
        repeat('a',64),'57100000-0000-0000-0000-000000000011',NULL,10
    )->>'status'='not_found','same-tenant peer focus leaked';
    ASSERT workspace.read_personal_note_graph(
        repeat('a',64),'57100000-0000-0000-0000-000000000021',NULL,10
    )->>'status'='not_found','other-tenant focus leaked';
    graph:=workspace.read_personal_note_graph(
        repeat('a',64),'57100000-0000-0000-0000-000000000001',
        '57200000-0000-0000-0000-000000000011',10
    );
    ASSERT graph->>'status'='found' AND graph->'links'='[]'::jsonb,
           'an opaque foreign cursor boundary disclosed another owner';

    graph:=workspace.read_personal_note_graph(
        repeat('a',64),'57100000-0000-0000-0000-000000000001',NULL,10
    );
    ASSERT graph->>'status'='found';
    ASSERT graph->'focus'='{"id":"57100000-0000-0000-0000-000000000001","title":"Focus title","edition_id":"57000000-0000-0000-0000-000000001001","locale":"en-US"}'::jsonb;
    ASSERT jsonb_array_length(graph->'links')=3 AND graph->'next'='null'::jsonb;
    ASSERT graph::text NOT LIKE '%private-sentinel%' AND graph::text NOT LIKE '%body%';
    ASSERT graph->'links'->0->>'id'='57200000-0000-0000-0000-000000000001'
       AND graph->'links'->0->>'kind'='explains'
       AND graph->'links'->0->>'direction'='outgoing'
       AND graph->'links'->0->'note'->>'id'='57100000-0000-0000-0000-000000000002';
    ASSERT graph->'links'->1->>'id'='57200000-0000-0000-0000-000000000002'
       AND graph->'links'->1->>'direction'='incoming'
       AND graph->'links'->1->'note'->>'title'='Título de entrada';

    first_page:=workspace.read_personal_note_graph(
        repeat('a',64),'57100000-0000-0000-0000-000000000001',NULL,1
    );
    ASSERT jsonb_array_length(first_page->'links')=1
       AND first_page->>'next'='57200000-0000-0000-0000-000000000001';
    second_page:=workspace.read_personal_note_graph(
        repeat('a',64),'57100000-0000-0000-0000-000000000001',
        (first_page->>'next')::uuid,1
    );
    ASSERT second_page->'links'->0->>'id'='57200000-0000-0000-0000-000000000002'
       AND second_page->>'next'='57200000-0000-0000-0000-000000000002';
END
$test$;
RESET ROLE;

-- A strict attempt follows the learner identity across memberships and tenants.
INSERT INTO examination.blueprint(
    id,program_id,curriculum_version,locale,title,duration_seconds,access_profile
) VALUES(
    '57300000-0000-0000-0000-000000000001','personal-graph-fixture','1','en-US',
    'Synthetic strict personal graph guard',600,'strict-theory-closed-book/1'
);
INSERT INTO examination.attempt(
    id,blueprint_id,tenant_id,learner_id,title,locale,duration_seconds,
    scoring_policy,access_profile,started_at,deadline_at
) VALUES(
    '57300000-0000-0000-0000-000000000002','57300000-0000-0000-0000-000000000001',
    '57000000-0000-0000-0000-000000000002','57000000-0000-0000-0000-000000000101',
    'Synthetic strict personal graph guard','en-US',600,'fixed-single-choice-sum/1',
    'strict-theory-closed-book/1',clock_timestamp(),clock_timestamp()+interval '10 minutes'
);

SET LOCAL ROLE personal_graph_reader_test;
DO $test$
BEGIN
    ASSERT workspace.read_personal_note_graph(
        repeat('a',64),'57100000-0000-0000-0000-000000000001',NULL,10
    )->>'status'='restricted';
    ASSERT workspace.read_personal_note_graph(
        repeat('c',64),'57100000-0000-0000-0000-000000000021',NULL,10
    )->>'status'='restricted';
    ASSERT workspace.read_personal_note_graph(
        repeat('b',64),'57100000-0000-0000-0000-000000000011',NULL,10
    )->>'status'='found','strict mode restricted another learner';
END
$test$;
RESET ROLE;

UPDATE examination.attempt
SET state='submitted',result='{}',submitted_at=clock_timestamp()
WHERE id='57300000-0000-0000-0000-000000000002';

-- Current approval/listing remains relational authority even if AGE is stale.
DELETE FROM content.approval
WHERE program_id='personal-graph-fixture' AND lesson_id='outgoing';
SET LOCAL ROLE personal_graph_reader_test;
DO $test$
DECLARE graph jsonb;
BEGIN
    graph:=workspace.read_personal_note_graph(
        repeat('a',64),'57100000-0000-0000-0000-000000000001',NULL,10
    );
    ASSERT jsonb_array_length(graph->'links')=2;
    ASSERT NOT EXISTS (
        SELECT FROM jsonb_array_elements(graph->'links') item
        WHERE item->>'id'='57200000-0000-0000-0000-000000000001'
    ),'withdrawn endpoint leaked through a stale projection';
END
$test$;
RESET ROLE;
INSERT INTO content.approval(
    program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale
) VALUES(
    'personal-graph-fixture','1','outgoing','en-US',1,
    'personal-graph-reviewer','Restore synthetic approval'
);

UPDATE catalog.program SET listed=false WHERE program_id='personal-graph-fixture';
SET LOCAL ROLE personal_graph_reader_test;
DO $test$
BEGIN
    ASSERT workspace.read_personal_note_graph(
        repeat('a',64),'57100000-0000-0000-0000-000000000001',NULL,10
    )->>'status'='not_found';
END
$test$;
RESET ROLE;
UPDATE catalog.program SET listed=true WHERE program_id='personal-graph-fixture';

-- Links are immutable because the projection has only insert/delete semantics.
DO $test$
BEGIN
    BEGIN
        UPDATE workspace.note_link SET kind='related_to'
        WHERE id='57200000-0000-0000-0000-000000000001';
        RAISE EXCEPTION 'raw relationship update was accepted';
    EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;
    END;
END
$test$;

-- A missing first projected edge must not make the canonical pagination cursor
-- disappear or admit the look-ahead edge into the current page.
DO $test$
DECLARE parameters ag_catalog.agtype;
BEGIN
    parameters:=jsonb_build_object(
        'link_id','57200000-0000-0000-0000-000000000001',
        'tenant_id','57000000-0000-0000-0000-000000000001',
        'author_id','57000000-0000-0000-0000-000000000101'
    )::text::ag_catalog.agtype;
    PERFORM * FROM ag_catalog.cypher('personal_knowledge',$cypher$
        MATCH ()-[edge:NOTE_LINK {
          link_id:$link_id,tenant_id:$tenant_id,author_id:$author_id
        }]->()
        DELETE edge
    $cypher$,parameters) AS (ignored ag_catalog.agtype);
END
$test$;
SET LOCAL ROLE personal_graph_reader_test;
DO $test$
DECLARE page jsonb;
BEGIN
    page:=workspace.read_personal_note_graph(
        repeat('a',64),'57100000-0000-0000-0000-000000000001',NULL,1
    );
    ASSERT page->'links'='[]'::jsonb
       AND page->>'next'='57200000-0000-0000-0000-000000000001',
       'projection loss changed the bounded canonical cursor';
END
$test$;
RESET ROLE;
SELECT * FROM workspace.rebuild_personal_note_graph();

-- Inject graph-only, wrong-endpoint and duplicate projections as the migration
-- owner.  Restricted readers cannot perform this operation, and the canonical
-- revalidation must return each real relationship exactly once.
DO $test$
DECLARE parameters ag_catalog.agtype;
BEGIN
    parameters:=jsonb_build_object(
        'tenant_id','57000000-0000-0000-0000-000000000001',
        'author_id','57000000-0000-0000-0000-000000000101',
        'peer_author','57000000-0000-0000-0000-000000000102',
        'focus','57100000-0000-0000-0000-000000000001',
        'outgoing','57100000-0000-0000-0000-000000000002',
        'incoming','57100000-0000-0000-0000-000000000003',
        'peer','57100000-0000-0000-0000-000000000012',
        'canonical','57200000-0000-0000-0000-000000000001',
        'invented','57900000-0000-0000-0000-000000000001',
        'wrong_tenant','57000000-0000-0000-0000-000000000002'
    )::text::ag_catalog.agtype;
    PERFORM * FROM ag_catalog.cypher('personal_knowledge',$cypher$
        MATCH (focus:PersonalNote {
          note_id:$focus,tenant_id:$tenant_id,author_id:$author_id
        }),(outgoing:PersonalNote {
          note_id:$outgoing,tenant_id:$tenant_id,author_id:$author_id
        }),(incoming:PersonalNote {
          note_id:$incoming,tenant_id:$tenant_id,author_id:$author_id
        }),(peer:PersonalNote {
          note_id:$peer,tenant_id:$tenant_id,author_id:$peer_author
        })
        CREATE (focus)-[:NOTE_LINK {
          link_id:$invented,tenant_id:$tenant_id,author_id:$author_id
        }]->(outgoing),
        (focus)-[:NOTE_LINK {
          link_id:$canonical,tenant_id:$tenant_id,author_id:$author_id
        }]->(incoming),
        (focus)-[:NOTE_LINK {
          link_id:$canonical,tenant_id:$tenant_id,author_id:$author_id
        }]->(outgoing),
        (focus)-[:NOTE_LINK {
          link_id:$canonical,tenant_id:$tenant_id,author_id:$author_id
        }]->(peer),
        (focus)-[:NOTE_LINK {
          link_id:$canonical,tenant_id:$wrong_tenant,author_id:$author_id
        }]->(outgoing)
    $cypher$,parameters) AS (ignored ag_catalog.agtype);
END
$test$;

SET LOCAL ROLE personal_graph_reader_test;
DO $test$
DECLARE graph jsonb;
BEGIN
    graph:=workspace.read_personal_note_graph(
        repeat('a',64),'57100000-0000-0000-0000-000000000001',NULL,10
    );
    ASSERT jsonb_array_length(graph->'links')=3;
    ASSERT (SELECT count(*) FROM jsonb_array_elements(graph->'links') item
            WHERE item->>'id'='57200000-0000-0000-0000-000000000001')=1;
    ASSERT graph::text NOT LIKE '%57900000-0000-0000-0000-000000000001%';
    ASSERT graph->'links'->0->'note'->>'id'='57100000-0000-0000-0000-000000000002',
           'wrong graph endpoints displaced the canonical endpoint';
END
$test$;
RESET ROLE;

DO $test$
DECLARE rebuilt record;
BEGIN
    SELECT * INTO STRICT rebuilt FROM workspace.rebuild_personal_note_graph();
    ASSERT rebuilt.vertex_count=8 AND rebuilt.relationship_count=5;
END
$test$;

-- Deleting canonical state removes the edge synchronously. Deleting a note
-- cascades its canonical links and detaches only that exact scoped vertex.
DELETE FROM workspace.note_link
WHERE id='57200000-0000-0000-0000-000000000001';
DO $test$
DECLARE parameters ag_catalog.agtype; projected integer;
BEGIN
    parameters:=jsonb_build_object(
        'link_id','57200000-0000-0000-0000-000000000001',
        'tenant_id','57000000-0000-0000-0000-000000000001',
        'author_id','57000000-0000-0000-0000-000000000101'
    )::text::ag_catalog.agtype;
    SELECT count(*)::integer INTO projected
    FROM ag_catalog.cypher('personal_knowledge',$cypher$
        MATCH ()-[edge:NOTE_LINK {
          link_id:$link_id,tenant_id:$tenant_id,author_id:$author_id
        }]->()
        RETURN edge.link_id
    $cypher$,parameters) AS edge(id ag_catalog.agtype);
    ASSERT projected=0,'canonical delete left a projected edge';
END
$test$;

DELETE FROM workspace.note
WHERE note_id='57100000-0000-0000-0000-000000000004';
DO $test$
DECLARE parameters ag_catalog.agtype; projected integer;
BEGIN
    ASSERT NOT EXISTS (
        SELECT FROM workspace.note_link
        WHERE id='57200000-0000-0000-0000-000000000003'
    ),'note deletion did not cascade the canonical relationship';
    parameters:=jsonb_build_object(
        'note_id','57100000-0000-0000-0000-000000000004',
        'tenant_id','57000000-0000-0000-0000-000000000001',
        'author_id','57000000-0000-0000-0000-000000000101'
    )::text::ag_catalog.agtype;
    SELECT count(*)::integer INTO projected
    FROM ag_catalog.cypher('personal_knowledge',$cypher$
        MATCH (note:PersonalNote {
          note_id:$note_id,tenant_id:$tenant_id,author_id:$author_id
        })
        RETURN note.note_id
    $cypher$,parameters) AS note(id ag_catalog.agtype);
    ASSERT projected=0,'note deletion left its exact scoped vertex';
END
$test$;

SET LOCAL ROLE personal_graph_reader_test;
DO $test$
DECLARE graph jsonb;
BEGIN
    graph:=workspace.read_personal_note_graph(
        repeat('a',64),'57100000-0000-0000-0000-000000000001',NULL,10
    );
    ASSERT graph->>'status'='found' AND jsonb_array_length(graph->'links')=1;
    ASSERT graph->'links'->0->>'id'='57200000-0000-0000-0000-000000000002';
END
$test$;
RESET ROLE;

ROLLBACK;
