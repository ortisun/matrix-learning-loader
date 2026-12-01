\set ON_ERROR_STOP on
BEGIN;
LOAD 'age';
SET LOCAL search_path=pg_catalog,ag_catalog;

CREATE ROLE retrieval_prerequisite_command_test NOLOGIN;
CREATE ROLE retrieval_prerequisite_reader_test NOLOGIN;
CREATE ROLE retrieval_prerequisite_projector_test NOLOGIN;
GRANT USAGE ON SCHEMA curriculum TO retrieval_prerequisite_command_test;
GRANT EXECUTE ON FUNCTION
    curriculum.author_store_prerequisites(text,uuid,text,integer,jsonb),
    curriculum.reviewer_prerequisites(text,uuid,text,integer),
    curriculum.approve_prerequisites(text,uuid,text,integer,text,text)
TO retrieval_prerequisite_command_test;
GRANT USAGE ON SCHEMA retrieval
    TO retrieval_prerequisite_reader_test,retrieval_prerequisite_projector_test;
GRANT EXECUTE ON FUNCTION retrieval.related_editions(uuid[],text,integer)
    TO retrieval_prerequisite_reader_test;
GRANT EXECUTE ON FUNCTION retrieval.refresh_context_if_dirty()
    TO retrieval_prerequisite_projector_test;

SELECT set_config(
    'test.retrieval_prerequisite_author', :'author_token', true
) AS author_token \gset
SELECT set_config(
    'test.retrieval_prerequisite_reviewer', :'reviewer_token', true
) AS reviewer_token \gset

INSERT INTO catalog.program(program_id,name,listed)
VALUES ('retrieval-prerequisite-fixture','Retrieval prerequisite fixture',true);
INSERT INTO curriculum.inventory(program_id,version,document)
SELECT 'retrieval-prerequisite-fixture',fixture.version,
       jsonb_build_object(
           'program','retrieval-prerequisite-fixture',
           'version',fixture.version,
           'domains','[{"id":"sequence","objectives":[
             {"id":"dependent","competency":"Apply the dependent skill"},
             {"id":"foundation","competency":"Build the foundation"}
           ]}]'::jsonb
       )
FROM unnest(ARRAY['1','2']) fixture(version);

INSERT INTO content.lesson(
    program_id,curriculum_version,objective_id,lesson_id,revision,locale,
    title,body,source_urls,edition_id
) VALUES
    ('retrieval-prerequisite-fixture','1','dependent','anchor',1,'en-US',
     'Dependent anchor','Dependent lesson body',ARRAY['https://example.test/dependent'],
     '45000000-0000-0000-0000-000000000001'),
    ('retrieval-prerequisite-fixture','1','foundation','foundation-en',1,'en-US',
     'Foundation English','Foundation lesson body',ARRAY['https://example.test/foundation'],
     '45000000-0000-0000-0000-000000000002'),
    ('retrieval-prerequisite-fixture','1','foundation','foundation-pt',1,'pt-BR',
     'Fundação em português','Corpo da lição de fundamento',ARRAY['https://example.test/foundation'],
     '45000000-0000-0000-0000-000000000003'),
    ('retrieval-prerequisite-fixture','1','foundation','foundation-draft',1,'en-US',
     'Unpublished foundation','Draft body',ARRAY['https://example.test/draft'],
     '45000000-0000-0000-0000-000000000004'),
    ('retrieval-prerequisite-fixture','2','foundation','other-version',1,'en-US',
     'Other version foundation','Other version body',ARRAY['https://example.test/other'],
     '45000000-0000-0000-0000-000000000005');
INSERT INTO content.approval(
    program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale
)
SELECT lesson.program_id,lesson.curriculum_version,lesson.lesson_id,
       lesson.locale,lesson.revision,'retrieval-prerequisite-reviewer',
       'Public retrieval prerequisite fixture'
FROM content.lesson lesson
WHERE lesson.program_id='retrieval-prerequisite-fixture'
  AND lesson.lesson_id<>'foundation-draft';

SELECT set_config(
    'test.retrieval_prerequisite_program',
    (SELECT program.public_id::text FROM catalog.program program
     WHERE program.program_id='retrieval-prerequisite-fixture'),
    true
) AS prerequisite_program \gset

-- Establish a clean generation containing only the approved lesson projection.
SET LOCAL ROLE retrieval_prerequisite_projector_test;
DO $test$
DECLARE projected record;
BEGIN
    SELECT * INTO STRICT projected FROM retrieval.refresh_context_if_dirty();
    ASSERT projected.refreshed;
END
$test$;
RESET ROLE;
SELECT set_config(
    'test.retrieval_prerequisite_generation',
    (SELECT state.requested_generation::text
     FROM retrieval.context_graph_refresh state WHERE state.singleton),
    true
) AS prerequisite_generation \gset

-- A draft is private authoring material. It neither publishes an edge nor
-- changes the scheduler generation.
SET LOCAL ROLE retrieval_prerequisite_command_test;
DO $test$
DECLARE
    document jsonb := '[
      {"objective_id":"dependent","requires":[{
        "objective_id":"foundation",
        "source":"https://example.test/curriculum#foundation",
        "rationale":"The foundation precedes the dependent skill."
      }]},
      {"objective_id":"foundation","requires":[]}
    ]';
BEGIN
    ASSERT curriculum.author_store_prerequisites(
        current_setting('test.retrieval_prerequisite_author'),
        current_setting('test.retrieval_prerequisite_program')::uuid,
        '1',1,document
    )='created';
END
$test$;
RESET ROLE;

DO $test$
DECLARE parameters ag_catalog.agtype;
BEGIN
    ASSERT NOT EXISTS (
        SELECT FROM curriculum.active_prerequisite_edges edge
        WHERE edge.program_id='retrieval-prerequisite-fixture'
    );
    ASSERT (SELECT state.requested_generation
            FROM retrieval.context_graph_refresh state WHERE state.singleton)=
           current_setting('test.retrieval_prerequisite_generation')::bigint;
    parameters := jsonb_build_object(
        'program_id','retrieval-prerequisite-fixture'
    )::text::ag_catalog.agtype;
    ASSERT NOT EXISTS (
        SELECT FROM ag_catalog.cypher('retrieval_context',$cypher$
            MATCH (dependent:Objective {program_id:$program_id})
                  -[requirement:REQUIRES]->(:Objective)
            RETURN requirement
        $cypher$,parameters) AS edge(requirement ag_catalog.agtype)
    );
END
$test$;

-- Review and approval publish exactly one canonical release and dirty the
-- scheduler exactly once.
SET LOCAL ROLE retrieval_prerequisite_command_test;
DO $test$
DECLARE review_document jsonb;
BEGIN
    review_document := curriculum.reviewer_prerequisites(
        current_setting('test.retrieval_prerequisite_reviewer'),
        current_setting('test.retrieval_prerequisite_program')::uuid,
        '1',1
    );
    ASSERT review_document->>'status'='found';
    ASSERT curriculum.approve_prerequisites(
        current_setting('test.retrieval_prerequisite_reviewer'),
        current_setting('test.retrieval_prerequisite_program')::uuid,
        '1',1,review_document->>'digest','Reviewed retrieval prerequisite'
    )='created';
    PERFORM set_config(
        'test.retrieval_prerequisite_digest_1',review_document->>'digest',true
    );
END
$test$;
RESET ROLE;

DO $test$
BEGIN
    ASSERT (SELECT count(*) FROM curriculum.active_prerequisite_edges edge
            WHERE edge.program_id='retrieval-prerequisite-fixture'
              AND edge.curriculum_version='1'
              AND edge.objective_id='dependent'
              AND edge.prerequisite_id='foundation'
              AND edge.release_revision=1
              AND edge.material_digest=current_setting(
                  'test.retrieval_prerequisite_digest_1'
              ))=1;
    ASSERT (SELECT state.requested_generation
            FROM retrieval.context_graph_refresh state WHERE state.singleton)=
           current_setting('test.retrieval_prerequisite_generation')::bigint+1;
    ASSERT (SELECT state.completed_generation
            FROM retrieval.context_graph_refresh state WHERE state.singleton)=
           current_setting('test.retrieval_prerequisite_generation')::bigint;
END
$test$;

SET LOCAL ROLE retrieval_prerequisite_projector_test;
DO $test$
DECLARE projected record;
BEGIN
    SELECT * INTO STRICT projected FROM retrieval.refresh_context_if_dirty();
    ASSERT projected.refreshed;
END
$test$;
RESET ROLE;

-- The derived relation is directed and carries the exact reviewed release.
DO $test$
DECLARE
    parameters ag_catalog.agtype;
    edge_count integer;
    projected_revision integer;
    projected_digest text;
BEGIN
    parameters := jsonb_build_object(
        'program_id','retrieval-prerequisite-fixture',
        'curriculum_version','1',
        'objective_id','dependent',
        'prerequisite_id','foundation'
    )::text::ag_catalog.agtype;
    SELECT count(*)::integer,min(release_revision::text::integer),
           min(material_digest::text)
    INTO STRICT edge_count,projected_revision,projected_digest
    FROM ag_catalog.cypher('retrieval_context',$cypher$
        MATCH (dependent:Objective {
          program_id:$program_id,
          curriculum_version:$curriculum_version,
          objective_id:$objective_id
        })-[requirement:REQUIRES]->(foundation:Objective {
          program_id:$program_id,
          curriculum_version:$curriculum_version,
          objective_id:$prerequisite_id
        })
        RETURN requirement.release_revision,requirement.material_digest
    $cypher$,parameters) AS edge(
        release_revision ag_catalog.agtype,material_digest ag_catalog.agtype
    );
    ASSERT edge_count=1;
    ASSERT projected_revision=1;
    ASSERT projected_digest=current_setting('test.retrieval_prerequisite_digest_1');
END
$test$;

SET LOCAL ROLE retrieval_prerequisite_reader_test;
DO $test$
DECLARE candidates uuid[];
BEGIN
    SELECT array_agg(edition_id ORDER BY edition_id) INTO candidates
    FROM retrieval.related_editions(
        ARRAY['45000000-0000-0000-0000-000000000001'::uuid],'en-US',10
    );
    ASSERT candidates=ARRAY['45000000-0000-0000-0000-000000000002'::uuid],
       'only the same-version published English prerequisite is related';

    SELECT array_agg(edition_id ORDER BY edition_id) INTO candidates
    FROM retrieval.related_editions(
        ARRAY['45000000-0000-0000-0000-000000000001'::uuid],'pt-BR',10
    );
    ASSERT candidates=ARRAY['45000000-0000-0000-0000-000000000003'::uuid],
       'the caller language filters prerequisite destinations';

    ASSERT NOT EXISTS (
        SELECT FROM retrieval.related_editions(
            ARRAY['45000000-0000-0000-0000-000000000002'::uuid],'en-US',10
        )
    ), 'a prerequisite never expands in reverse to its dependent';
END
$test$;
RESET ROLE;

-- A parameterized forged edge to the same objective in another curriculum
-- version must fail relational rehydration and cannot leak its lesson.
DO $test$
DECLARE parameters ag_catalog.agtype;
BEGIN
    parameters := jsonb_build_object(
        'program_id','retrieval-prerequisite-fixture',
        'source_version','1',
        'target_version','2',
        'objective_id','dependent',
        'prerequisite_id','foundation',
        'release_revision',1,
        'material_digest',current_setting('test.retrieval_prerequisite_digest_1')
    )::text::ag_catalog.agtype;
    PERFORM * FROM ag_catalog.cypher('retrieval_context',$cypher$
        MATCH (dependent:Objective {
          program_id:$program_id,
          curriculum_version:$source_version,
          objective_id:$objective_id
        }),(foundation:Objective {
          program_id:$program_id,
          curriculum_version:$target_version,
          objective_id:$prerequisite_id
        })
        CREATE (dependent)-[:REQUIRES {
          release_revision:$release_revision,
          material_digest:$material_digest
        }]->(foundation)
    $cypher$,parameters) AS (ignored ag_catalog.agtype);
END
$test$;

SET LOCAL ROLE retrieval_prerequisite_reader_test;
DO $test$
DECLARE candidates uuid[];
BEGIN
    SELECT array_agg(edition_id ORDER BY edition_id) INTO candidates
    FROM retrieval.related_editions(
        ARRAY['45000000-0000-0000-0000-000000000001'::uuid],'en-US',10
    );
    ASSERT candidates=ARRAY['45000000-0000-0000-0000-000000000002'::uuid];
END
$test$;
RESET ROLE;

-- A later reviewed revision becomes canonical immediately. Until projection
-- refresh, every old release-revision/digest edge is stale and must return no
-- prerequisite candidate even though the logical pair is unchanged.
SET LOCAL ROLE retrieval_prerequisite_command_test;
DO $test$
DECLARE
    document jsonb := '[
      {"objective_id":"dependent","requires":[{
        "objective_id":"foundation",
        "source":"https://example.test/curriculum-v2#foundation",
        "rationale":"The reviewed second release keeps this ordering."
      }]},
      {"objective_id":"foundation","requires":[]}
    ]';
    review_document jsonb;
BEGIN
    ASSERT curriculum.author_store_prerequisites(
        current_setting('test.retrieval_prerequisite_author'),
        current_setting('test.retrieval_prerequisite_program')::uuid,
        '1',2,document
    )='created';
    review_document := curriculum.reviewer_prerequisites(
        current_setting('test.retrieval_prerequisite_reviewer'),
        current_setting('test.retrieval_prerequisite_program')::uuid,
        '1',2
    );
    ASSERT curriculum.approve_prerequisites(
        current_setting('test.retrieval_prerequisite_reviewer'),
        current_setting('test.retrieval_prerequisite_program')::uuid,
        '1',2,review_document->>'digest','Reviewed replacement release'
    )='created';
    PERFORM set_config(
        'test.retrieval_prerequisite_digest_2',review_document->>'digest',true
    );
END
$test$;
RESET ROLE;

DO $test$
BEGIN
    ASSERT current_setting('test.retrieval_prerequisite_digest_1')<>
           current_setting('test.retrieval_prerequisite_digest_2');
    ASSERT (SELECT count(*) FROM curriculum.active_prerequisite_edges edge
            WHERE edge.program_id='retrieval-prerequisite-fixture'
              AND edge.curriculum_version='1'
              AND edge.release_revision=2
              AND edge.material_digest=current_setting(
                  'test.retrieval_prerequisite_digest_2'
              ))=1;
END
$test$;

SET LOCAL ROLE retrieval_prerequisite_reader_test;
DO $test$
BEGIN
    ASSERT NOT EXISTS (
        SELECT FROM retrieval.related_editions(
            ARRAY['45000000-0000-0000-0000-000000000001'::uuid],'en-US',10
        )
    ), 'the old projected release is denied before refresh';
END
$test$;
RESET ROLE;

SET LOCAL ROLE retrieval_prerequisite_projector_test;
DO $test$
DECLARE projected record;
BEGIN
    SELECT * INTO STRICT projected FROM retrieval.refresh_context_if_dirty();
    ASSERT projected.refreshed;
END
$test$;
RESET ROLE;

SET LOCAL ROLE retrieval_prerequisite_reader_test;
DO $test$
DECLARE candidates uuid[];
BEGIN
    SELECT array_agg(edition_id ORDER BY edition_id) INTO candidates
    FROM retrieval.related_editions(
        ARRAY['45000000-0000-0000-0000-000000000001'::uuid],'en-US',10
    );
    ASSERT candidates=ARRAY['45000000-0000-0000-0000-000000000002'::uuid];
END
$test$;
RESET ROLE;

-- Canonical publication hides an unlisted program before the derived graph is
-- rebuilt; refresh then removes its raw nodes and relations.
UPDATE catalog.program SET listed=false
WHERE program_id='retrieval-prerequisite-fixture';
SET LOCAL ROLE retrieval_prerequisite_reader_test;
DO $test$
BEGIN
    ASSERT NOT EXISTS (
        SELECT FROM retrieval.related_editions(
            ARRAY['45000000-0000-0000-0000-000000000001'::uuid],'en-US',10
        )
    );
END
$test$;
RESET ROLE;
SET LOCAL ROLE retrieval_prerequisite_projector_test;
DO $test$
DECLARE projected record;
BEGIN
    SELECT * INTO STRICT projected FROM retrieval.refresh_context_if_dirty();
    ASSERT projected.refreshed;
END
$test$;
RESET ROLE;

DO $test$
DECLARE parameters ag_catalog.agtype;
BEGIN
    parameters := jsonb_build_object(
        'program_id','retrieval-prerequisite-fixture'
    )::text::ag_catalog.agtype;
    ASSERT NOT EXISTS (
        SELECT FROM ag_catalog.cypher('retrieval_context',$cypher$
            MATCH (dependent:Objective {program_id:$program_id})
                  -[requirement:REQUIRES]->(:Objective)
            RETURN requirement
        $cypher$,parameters) AS edge(requirement ag_catalog.agtype)
    );
    ASSERT NOT EXISTS (
        SELECT FROM curriculum.active_prerequisite_edges edge
        WHERE edge.program_id='retrieval-prerequisite-fixture'
    );
END
$test$;

-- Raw prerequisite records and AGE storage remain private. Each restricted
-- role receives only its narrow command, reader, or projector function.
DO $test$
BEGIN
    ASSERT NOT has_table_privilege(
        'public','curriculum.prerequisite_set','SELECT'
    );
    ASSERT NOT has_table_privilege(
        'public','curriculum.prerequisite_approval','SELECT'
    );
    ASSERT NOT has_table_privilege(
        'public','curriculum.active_prerequisite_edges','SELECT'
    );
    ASSERT NOT has_table_privilege(
        'retrieval_prerequisite_command_test',
        'curriculum.active_prerequisite_edges','SELECT'
    );
    ASSERT NOT has_table_privilege(
        'retrieval_prerequisite_reader_test',
        'curriculum.active_prerequisite_edges','SELECT'
    );
    ASSERT NOT has_schema_privilege(
        'public','retrieval_context','USAGE'
    );
    ASSERT NOT has_schema_privilege(
        'retrieval_prerequisite_reader_test','retrieval_context','USAGE'
    );
    ASSERT NOT has_schema_privilege(
        'retrieval_prerequisite_projector_test','retrieval_context','USAGE'
    );
    ASSERT NOT has_function_privilege(
        'retrieval_prerequisite_reader_test',
        'retrieval.refresh_context_if_dirty()','EXECUTE'
    );
    ASSERT NOT has_function_privilege(
        'retrieval_prerequisite_projector_test',
        'retrieval.related_editions(uuid[],text,integer)','EXECUTE'
    );
END
$test$;

ROLLBACK;
