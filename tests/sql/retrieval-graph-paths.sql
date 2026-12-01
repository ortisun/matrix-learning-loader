\set ON_ERROR_STOP on
BEGIN;
LOAD 'age';
SET LOCAL search_path=pg_catalog,ag_catalog;

CREATE ROLE retrieval_path_command_test NOLOGIN;
CREATE ROLE retrieval_path_reader_test NOLOGIN;
CREATE ROLE retrieval_path_projector_test NOLOGIN;
GRANT USAGE ON SCHEMA curriculum TO retrieval_path_command_test;
GRANT EXECUTE ON FUNCTION
    curriculum.author_store_prerequisites(text,uuid,text,integer,jsonb),
    curriculum.reviewer_prerequisites(text,uuid,text,integer),
    curriculum.approve_prerequisites(text,uuid,text,integer,text,text)
TO retrieval_path_command_test;
GRANT USAGE ON SCHEMA retrieval TO retrieval_path_reader_test,retrieval_path_projector_test;
GRANT EXECUTE ON FUNCTION retrieval.related_edition_paths(uuid[],text,integer),
    retrieval.related_editions(uuid[],text,integer) TO retrieval_path_reader_test;
GRANT EXECUTE ON FUNCTION retrieval.refresh_context_if_dirty()
    TO retrieval_path_projector_test;

SELECT set_config('test.retrieval_path_author', :'author_token', true)
    AS author_token \gset
SELECT set_config('test.retrieval_path_reviewer', :'reviewer_token', true)
    AS reviewer_token \gset

INSERT INTO catalog.program(program_id,name,listed)
VALUES ('retrieval-path-fixture','Retrieval path fixture',true);
INSERT INTO curriculum.inventory(program_id,version,document)
SELECT 'retrieval-path-fixture',fixture.version,jsonb_build_object(
    'program','retrieval-path-fixture','version',fixture.version,
    'domains','[{"id":"path","objectives":[
      {"id":"a-origin","competency":"Start"},
      {"id":"b-missing","competency":"Objective-only intermediary"},
      {"id":"c-two-hop","competency":"Two-hop destination"},
      {"id":"d-three-hop","competency":"Three-hop destination"},
      {"id":"e-four-hop","competency":"Beyond the cap"},
      {"id":"f-left","competency":"Left diamond branch"},
      {"id":"g-right","competency":"Right diamond branch"},
      {"id":"h-diamond","competency":"Diamond destination"},
      {"id":"i-draft","competency":"Draft destination"},
      {"id":"j-direct","competency":"Direct destination"},
      {"id":"k-forged","competency":"Forged-only destination"}
    ]}]'::jsonb)
FROM unnest(ARRAY['1','2']) fixture(version);

INSERT INTO content.lesson(
    program_id,curriculum_version,objective_id,lesson_id,revision,locale,
    title,body,source_urls,edition_id
) VALUES
('retrieval-path-fixture','1','a-origin','anchor',1,'en-US','Anchor','Body',ARRAY['https://example.test/path'],'47000000-0000-0000-0000-000000000001'),
('retrieval-path-fixture','1','a-origin','same',1,'en-US','Same objective','Body',ARRAY['https://example.test/path'],'47000000-0000-0000-0000-000000000002'),
('retrieval-path-fixture','1','j-direct','direct',1,'en-US','Direct','Body',ARRAY['https://example.test/path'],'47000000-0000-0000-0000-000000000003'),
('retrieval-path-fixture','1','c-two-hop','two-en',1,'en-US','Two hop','Body',ARRAY['https://example.test/path'],'47000000-0000-0000-0000-000000000004'),
('retrieval-path-fixture','1','c-two-hop','two-pt',1,'pt-BR','Dois saltos','Corpo',ARRAY['https://example.test/path'],'47000000-0000-0000-0000-000000000005'),
('retrieval-path-fixture','1','d-three-hop','three',1,'en-US','Three hop','Body',ARRAY['https://example.test/path'],'47000000-0000-0000-0000-000000000006'),
('retrieval-path-fixture','1','e-four-hop','four',1,'en-US','Four hop','Body',ARRAY['https://example.test/path'],'47000000-0000-0000-0000-000000000007'),
('retrieval-path-fixture','1','h-diamond','diamond',1,'en-US','Diamond','Body',ARRAY['https://example.test/path'],'47000000-0000-0000-0000-000000000008'),
('retrieval-path-fixture','1','i-draft','draft',1,'en-US','Draft','Body',ARRAY['https://example.test/path'],'47000000-0000-0000-0000-000000000009'),
('retrieval-path-fixture','1','k-forged','forged',1,'en-US','Forged target','Body',ARRAY['https://example.test/path'],'47000000-0000-0000-0000-000000000010'),
('retrieval-path-fixture','2','c-two-hop','other-version',1,'en-US','Other version','Body',ARRAY['https://example.test/path'],'47000000-0000-0000-0000-000000000011');
INSERT INTO content.approval(
    program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale
)
SELECT program_id,curriculum_version,lesson_id,locale,revision,
       'retrieval-path-reviewer','Published path fixture'
FROM content.lesson
WHERE program_id='retrieval-path-fixture' AND lesson_id<>'draft';

SELECT set_config('test.retrieval_path_program',(
    SELECT public_id::text FROM catalog.program
    WHERE program_id='retrieval-path-fixture'
),true) AS path_program \gset

SET LOCAL ROLE retrieval_path_command_test;
DO $test$
DECLARE
    document jsonb := '[
      {"objective_id":"a-origin","requires":[
        {"objective_id":"b-missing","source":"https://example.test/path#b","rationale":"Chain through B."},
        {"objective_id":"f-left","source":"https://example.test/path#f","rationale":"Left branch."},
        {"objective_id":"g-right","source":"https://example.test/path#g","rationale":"Right branch."},
        {"objective_id":"i-draft","source":"https://example.test/path#i","rationale":"Draft edge."},
        {"objective_id":"j-direct","source":"https://example.test/path#j","rationale":"Direct edge."}
      ]},
      {"objective_id":"b-missing","requires":[{"objective_id":"c-two-hop","source":"https://example.test/path#c","rationale":"Continue to C."}]},
      {"objective_id":"c-two-hop","requires":[{"objective_id":"d-three-hop","source":"https://example.test/path#d","rationale":"Continue to D."}]},
      {"objective_id":"d-three-hop","requires":[{"objective_id":"e-four-hop","source":"https://example.test/path#e","rationale":"Continue beyond the cap."}]},
      {"objective_id":"e-four-hop","requires":[]},
      {"objective_id":"f-left","requires":[{"objective_id":"h-diamond","source":"https://example.test/path#hl","rationale":"Left reaches H."}]},
      {"objective_id":"g-right","requires":[{"objective_id":"h-diamond","source":"https://example.test/path#hr","rationale":"Right reaches H."}]},
      {"objective_id":"h-diamond","requires":[]},
      {"objective_id":"i-draft","requires":[]},
      {"objective_id":"j-direct","requires":[]},
      {"objective_id":"k-forged","requires":[]}
    ]';
    reviewed jsonb;
BEGIN
    ASSERT curriculum.author_store_prerequisites(
        current_setting('test.retrieval_path_author'),
        current_setting('test.retrieval_path_program')::uuid,'1',1,document
    )='created';
    reviewed := curriculum.reviewer_prerequisites(
        current_setting('test.retrieval_path_reviewer'),
        current_setting('test.retrieval_path_program')::uuid,'1',1
    );
    ASSERT reviewed->>'status'='found';
    ASSERT curriculum.approve_prerequisites(
        current_setting('test.retrieval_path_reviewer'),
        current_setting('test.retrieval_path_program')::uuid,'1',1,
        reviewed->>'digest','Reviewed bounded path fixture'
    )='created';
    PERFORM set_config('test.retrieval_path_digest_1',reviewed->>'digest',true);
END
$test$;
RESET ROLE;

SET LOCAL ROLE retrieval_path_projector_test;
DO $test$
DECLARE projected record;
BEGIN
    SELECT * INTO STRICT projected FROM retrieval.refresh_context_if_dirty();
    ASSERT projected.refreshed,'approved release must dirty the graph';
END
$test$;
RESET ROLE;

DO $test$
DECLARE parameters ag_catalog.agtype;edge_count integer;canonical boolean;
BEGIN
    parameters := jsonb_build_object('program_id','retrieval-path-fixture')::text::ag_catalog.agtype;
    SELECT count(*)::integer,bool_and(
        release_revision::text::integer=1
        AND material_digest::text=current_setting('test.retrieval_path_digest_1')
    ) INTO STRICT edge_count,canonical
    FROM ag_catalog.cypher('retrieval_context',$cypher$
        MATCH (:Objective {program_id:$program_id})-[edge:REQUIRES]->(:Objective)
        RETURN edge.release_revision,edge.material_digest
    $cypher$,parameters) AS edge(
        release_revision ag_catalog.agtype,material_digest ag_catalog.agtype
    );
    ASSERT edge_count=10 AND canonical,
       'projection must contain ten exact revision-one edges';
END
$test$;

SET LOCAL ROLE retrieval_path_reader_test;
DO $test$
DECLARE
    path jsonb;
    release jsonb := jsonb_build_object(
        'revision',1,'material_digest',current_setting('test.retrieval_path_digest_1')
    );
BEGIN
    SELECT graph_path INTO STRICT path FROM retrieval.related_edition_paths(
        ARRAY['47000000-0000-0000-0000-000000000001'::uuid],'en-US',50
    ) WHERE edition_id='47000000-0000-0000-0000-000000000002';
    ASSERT path->'objectives'='["a-origin"]'::jsonb
       AND path->'prerequisite_release'='null'::jsonb,
       'same-objective result must have one objective and no release';
    ASSERT path->>'anchor_edition_id'='47000000-0000-0000-0000-000000000001'
       AND path->>'program_id'='retrieval-path-fixture'
       AND path->>'curriculum_version'='1','path scope metadata mismatch';

    SELECT graph_path INTO STRICT path FROM retrieval.related_edition_paths(
        ARRAY['47000000-0000-0000-0000-000000000001'::uuid],'en-US',50
    ) WHERE edition_id='47000000-0000-0000-0000-000000000003';
    ASSERT path->'objectives'='["a-origin","j-direct"]'::jsonb
       AND path->'prerequisite_release'=release,'direct path mismatch';

    SELECT graph_path INTO STRICT path FROM retrieval.related_edition_paths(
        ARRAY['47000000-0000-0000-0000-000000000001'::uuid],'en-US',50
    ) WHERE edition_id='47000000-0000-0000-0000-000000000004';
    ASSERT path->'objectives'='["a-origin","b-missing","c-two-hop"]'::jsonb
       AND path->'prerequisite_release'=release,
       'objective-only intermediary must remain traversable';

    SELECT graph_path INTO STRICT path FROM retrieval.related_edition_paths(
        ARRAY['47000000-0000-0000-0000-000000000001'::uuid],'en-US',50
    ) WHERE edition_id='47000000-0000-0000-0000-000000000006';
    ASSERT path->'objectives'=
           '["a-origin","b-missing","c-two-hop","d-three-hop"]'::jsonb,
           'three-edge path must be included';

    SELECT graph_path INTO STRICT path FROM retrieval.related_edition_paths(
        ARRAY['47000000-0000-0000-0000-000000000001'::uuid],'en-US',50
    ) WHERE edition_id='47000000-0000-0000-0000-000000000008';
    ASSERT path->'objectives'='["a-origin","f-left","h-diamond"]'::jsonb,
       'diamond must choose the C-collated left witness';

    ASSERT NOT EXISTS (
        SELECT FROM retrieval.related_edition_paths(
            ARRAY['47000000-0000-0000-0000-000000000001'::uuid],'en-US',50
        ) WHERE edition_id IN (
            '47000000-0000-0000-0000-000000000007',
            '47000000-0000-0000-0000-000000000009',
            '47000000-0000-0000-0000-000000000010',
            '47000000-0000-0000-0000-000000000011'
        )
    ),'four-edge, draft, forged-only or cross-version endpoint leaked';

    SELECT graph_path INTO STRICT path FROM retrieval.related_edition_paths(
        ARRAY['47000000-0000-0000-0000-000000000001'::uuid],'pt-BR',50
    ) WHERE edition_id='47000000-0000-0000-0000-000000000005';
    ASSERT path->'objectives'='["a-origin","b-missing","c-two-hop"]'::jsonb,
       'Portuguese path mismatch';
    ASSERT (SELECT count(*) FROM retrieval.related_edition_paths(
        ARRAY['47000000-0000-0000-0000-000000000001'::uuid],'pt-BR',50
    ))=1,'language filter leaked another endpoint';

    ASSERT NOT EXISTS (
        (SELECT edition_id,revision FROM retrieval.related_edition_paths(
            ARRAY['47000000-0000-0000-0000-000000000001'::uuid],'en-US',50)
         EXCEPT SELECT edition_id,revision FROM retrieval.related_editions(
            ARRAY['47000000-0000-0000-0000-000000000001'::uuid],'en-US',50))
        UNION ALL
        (SELECT edition_id,revision FROM retrieval.related_editions(
            ARRAY['47000000-0000-0000-0000-000000000001'::uuid],'en-US',50)
         EXCEPT SELECT edition_id,revision FROM retrieval.related_edition_paths(
            ARRAY['47000000-0000-0000-0000-000000000001'::uuid],'en-US',50))
    ),'legacy wrapper diverged from rich path rows';
END
$test$;
RESET ROLE;

-- Parameterized synthetic edges cover three independent trust failures: wrong
-- release metadata, a cross-scope intermediary, and an intermediary without a
-- complete objective scope. None may make the published forged target visible.
DO $test$
DECLARE parameters ag_catalog.agtype;
BEGIN
    parameters := jsonb_build_object(
        'program_id','retrieval-path-fixture','version','1','wrong_version','2',
        'origin','a-origin','left','f-left','intermediate','b-missing',
        'malformed','malformed-objective','target','k-forged',
        'release_revision',1,'wrong_revision',999,
        'material_digest',current_setting('test.retrieval_path_digest_1'),
        'wrong_digest',repeat('0',64)
    )::text::ag_catalog.agtype;
    PERFORM * FROM ag_catalog.cypher('retrieval_context',$cypher$
        MATCH (origin:Objective {
          program_id:$program_id,curriculum_version:$version,objective_id:$origin
        }),(left:Objective {
          program_id:$program_id,curriculum_version:$version,objective_id:$left
        }),(target:Objective {
          program_id:$program_id,curriculum_version:$version,objective_id:$target
        })
        MERGE (wrong_scope:Objective {
          program_id:$program_id,curriculum_version:$wrong_version,
          objective_id:$intermediate
        })
        CREATE (malformed:Objective {objective_id:$malformed}),
               (origin)-[:REQUIRES {
                 release_revision:$wrong_revision,material_digest:$wrong_digest
               }]->(target),
               (left)-[:REQUIRES {
                 release_revision:$wrong_revision,material_digest:$wrong_digest
               }]->(target),
               (origin)-[:REQUIRES {
                 release_revision:$release_revision,material_digest:$material_digest
               }]->(wrong_scope),
               (wrong_scope)-[:REQUIRES {
                 release_revision:$release_revision,material_digest:$material_digest
               }]->(target),
               (origin)-[:REQUIRES {
                 release_revision:$release_revision,material_digest:$material_digest
               }]->(malformed),
               (malformed)-[:REQUIRES {
                 release_revision:$release_revision,material_digest:$material_digest
               }]->(target)
    $cypher$,parameters) AS (ignored ag_catalog.agtype);
END
$test$;

SET LOCAL ROLE retrieval_path_reader_test;
DO $test$
BEGIN
    ASSERT NOT EXISTS (
        SELECT FROM retrieval.related_edition_paths(
            ARRAY['47000000-0000-0000-0000-000000000001'::uuid],'en-US',50
        ) WHERE edition_id='47000000-0000-0000-0000-000000000010'
    );
END
$test$;
RESET ROLE;

-- A new reviewed release is canonical immediately. Before projection refresh,
-- every old prerequisite edge is stale; only release-independent same-objective
-- paths remain available.
SET LOCAL ROLE retrieval_path_command_test;
DO $test$
DECLARE
    document jsonb := '[
      {"objective_id":"a-origin","requires":[
        {"objective_id":"b-missing","source":"https://example.test/path-v2#b","rationale":"Second chain through B."},
        {"objective_id":"f-left","source":"https://example.test/path-v2#f","rationale":"Second left branch."},
        {"objective_id":"g-right","source":"https://example.test/path-v2#g","rationale":"Second right branch."},
        {"objective_id":"i-draft","source":"https://example.test/path-v2#i","rationale":"Second draft edge."},
        {"objective_id":"j-direct","source":"https://example.test/path-v2#j","rationale":"Second direct edge."}
      ]},
      {"objective_id":"b-missing","requires":[{"objective_id":"c-two-hop","source":"https://example.test/path-v2#c","rationale":"Second release to C."}]},
      {"objective_id":"c-two-hop","requires":[{"objective_id":"d-three-hop","source":"https://example.test/path-v2#d","rationale":"Second release to D."}]},
      {"objective_id":"d-three-hop","requires":[{"objective_id":"e-four-hop","source":"https://example.test/path-v2#e","rationale":"Second release beyond cap."}]},
      {"objective_id":"e-four-hop","requires":[]},
      {"objective_id":"f-left","requires":[{"objective_id":"h-diamond","source":"https://example.test/path-v2#hl","rationale":"Second left reaches H."}]},
      {"objective_id":"g-right","requires":[{"objective_id":"h-diamond","source":"https://example.test/path-v2#hr","rationale":"Second right reaches H."}]},
      {"objective_id":"h-diamond","requires":[]},
      {"objective_id":"i-draft","requires":[]},
      {"objective_id":"j-direct","requires":[]},
      {"objective_id":"k-forged","requires":[]}
    ]';
    reviewed jsonb;
BEGIN
    ASSERT curriculum.author_store_prerequisites(
        current_setting('test.retrieval_path_author'),
        current_setting('test.retrieval_path_program')::uuid,'1',2,document
    )='created';
    reviewed := curriculum.reviewer_prerequisites(
        current_setting('test.retrieval_path_reviewer'),
        current_setting('test.retrieval_path_program')::uuid,'1',2
    );
    ASSERT curriculum.approve_prerequisites(
        current_setting('test.retrieval_path_reviewer'),
        current_setting('test.retrieval_path_program')::uuid,'1',2,
        reviewed->>'digest','Reviewed replacement path fixture'
    )='created';
    PERFORM set_config('test.retrieval_path_digest_2',reviewed->>'digest',true);
END
$test$;
RESET ROLE;

SET LOCAL ROLE retrieval_path_reader_test;
DO $test$
DECLARE candidates uuid[];
BEGIN
    SELECT array_agg(edition_id ORDER BY edition_id) INTO candidates
    FROM retrieval.related_edition_paths(
        ARRAY['47000000-0000-0000-0000-000000000001'::uuid],'en-US',50
    );
    ASSERT candidates=ARRAY['47000000-0000-0000-0000-000000000002'::uuid];
END
$test$;
RESET ROLE;

SET LOCAL ROLE retrieval_path_projector_test;
DO $test$
DECLARE projected record;
BEGIN
    SELECT * INTO STRICT projected FROM retrieval.refresh_context_if_dirty();
    ASSERT projected.refreshed;
END
$test$;
RESET ROLE;

SET LOCAL ROLE retrieval_path_reader_test;
DO $test$
DECLARE path jsonb;
BEGIN
    SELECT graph_path INTO STRICT path FROM retrieval.related_edition_paths(
        ARRAY['47000000-0000-0000-0000-000000000001'::uuid],'en-US',50
    ) WHERE edition_id='47000000-0000-0000-0000-000000000008';
    ASSERT path->'objectives'='["a-origin","f-left","h-diamond"]'::jsonb;
    ASSERT path->'prerequisite_release'=jsonb_build_object(
        'revision',2,'material_digest',current_setting('test.retrieval_path_digest_2')
    );
    ASSERT (SELECT count(*) FROM jsonb_object_keys(path))=5;
    ASSERT NOT path ? 'source' AND NOT path ? 'rationale';
END
$test$;
RESET ROLE;

-- The reader receives only the bounded function result and cannot inspect the
-- reviewed document, canonical edge view, graph tables, or projector command.
DO $test$
BEGIN
    ASSERT NOT has_function_privilege(
        'public','retrieval.related_edition_paths(uuid[],text,integer)','EXECUTE'
    );
    ASSERT has_function_privilege(
        'retrieval_path_reader_test',
        'retrieval.related_edition_paths(uuid[],text,integer)','EXECUTE'
    );
    ASSERT NOT has_function_privilege(
        'retrieval_path_reader_test',
        'retrieval.refresh_context_if_dirty()','EXECUTE'
    );
    ASSERT NOT has_function_privilege(
        'retrieval_path_projector_test',
        'retrieval.related_edition_paths(uuid[],text,integer)','EXECUTE'
    );
    ASSERT NOT has_table_privilege(
        'retrieval_path_reader_test','curriculum.active_prerequisite_edges','SELECT'
    );
    ASSERT NOT has_table_privilege(
        'retrieval_path_reader_test','curriculum.prerequisite_set','SELECT'
    );
    ASSERT NOT has_schema_privilege(
        'retrieval_path_reader_test','retrieval_context','USAGE'
    );
END
$test$;

ROLLBACK;

