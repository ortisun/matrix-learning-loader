\set ON_ERROR_STOP on
BEGIN;
LOAD 'age';
SET LOCAL search_path=pg_catalog,ag_catalog;

CREATE ROLE retrieval_refresh_reader_test NOLOGIN;
CREATE ROLE retrieval_refresh_projector_test NOLOGIN;
GRANT USAGE ON SCHEMA retrieval TO retrieval_refresh_reader_test,retrieval_refresh_projector_test;
GRANT EXECUTE ON FUNCTION retrieval.related_editions(uuid[],text,integer)
    TO retrieval_refresh_reader_test;
GRANT EXECUTE ON FUNCTION retrieval.refresh_context_if_dirty()
    TO retrieval_refresh_projector_test;

DO $test$
BEGIN
    ASSERT NOT EXISTS(
        SELECT FROM cron.job WHERE jobname='matrix-retrieval-context-refresh'
    ), 'migration must not install the opt-in graph refresh job';
    ASSERT NOT has_function_privilege('public',
        'retrieval.refresh_context_if_dirty()','EXECUTE');
    ASSERT NOT has_function_privilege('retrieval_refresh_reader_test',
        'retrieval.refresh_context_if_dirty()','EXECUTE');
    ASSERT NOT has_function_privilege('retrieval_refresh_projector_test',
        'retrieval.refresh_context_graph()','EXECUTE');
END
$test$;

INSERT INTO catalog.program(program_id,name,listed)
VALUES ('refresh-fixture','Refresh fixture',true);
INSERT INTO curriculum.inventory(program_id,version,document)
VALUES ('refresh-fixture','1',
    '{"program":"refresh-fixture","version":"1","domains":[{"id":"domain","objectives":[{"id":"objective-a","competency":"A"},{"id":"objective-b","competency":"B"}]}]}'::jsonb);
INSERT INTO content.lesson(
    program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls,edition_id
) VALUES
    ('refresh-fixture','1','objective-a','alpha',1,'en-US','Alpha','Alpha body',
        ARRAY['https://example.test/alpha'],'30000000-0000-0000-0000-000000000001'),
    ('refresh-fixture','1','objective-a','beta',1,'en-US','Beta','Beta body',
        ARRAY['https://example.test/beta'],'30000000-0000-0000-0000-000000000002'),
    ('refresh-fixture','1','objective-a','draft',1,'en-US','Draft','Draft body',
        ARRAY['https://example.test/draft'],'30000000-0000-0000-0000-000000000003');
INSERT INTO content.approval(
    program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale
)
SELECT program_id,curriculum_version,lesson_id,locale,revision,
       'refresh-reviewer','Initial approval'
FROM content.lesson WHERE lesson_id IN ('alpha','beta');

DO $test$
DECLARE status record;
BEGIN
    ASSERT (SELECT requested_generation>completed_generation
            FROM retrieval.context_graph_refresh WHERE singleton);
    SELECT * INTO STRICT status FROM retrieval.refresh_context_if_dirty();
    ASSERT status.refreshed;
    ASSERT status.requested_generation=status.completed_generation;
    ASSERT (status.edition_count,status.objective_count,status.relationship_count)=(2,1,2);

    SELECT * INTO STRICT status FROM retrieval.refresh_context_if_dirty();
    ASSERT NOT status.refreshed;
    ASSERT (status.edition_count,status.objective_count,status.relationship_count)=(2,1,2);
END
$test$;

-- Draft and private learner changes are not graph invalidations.
UPDATE content.lesson SET objective_id='objective-b' WHERE lesson_id='draft';
INSERT INTO identity.membership(tenant_id,user_id)
VALUES ('31000000-0000-0000-0000-000000000001','31000000-0000-0000-0000-000000000002');
INSERT INTO workspace.note(tenant_id,author_id,edition_id,body)
VALUES ('31000000-0000-0000-0000-000000000001','31000000-0000-0000-0000-000000000002',
        '30000000-0000-0000-0000-000000000001','private refresh sentinel');
DO $test$
DECLARE status record;
BEGIN
    ASSERT (SELECT requested_generation=completed_generation
            FROM retrieval.context_graph_refresh WHERE singleton);
    SELECT * INTO STRICT status FROM retrieval.refresh_context_if_dirty();
    ASSERT NOT status.refreshed;
END
$test$;

-- Any mutation to an approved edition is durable invalidation, even if the
-- currently projected identity fields do not change.
UPDATE content.lesson SET title='Alpha reviewed' WHERE lesson_id='alpha';
DO $test$
DECLARE status record;
BEGIN
    ASSERT (SELECT requested_generation>completed_generation
            FROM retrieval.context_graph_refresh WHERE singleton);
    SELECT * INTO STRICT status FROM retrieval.refresh_context_if_dirty();
    ASSERT status.refreshed AND status.edition_count=2;
END
$test$;

-- An approved edition's projected objective change invalidates the graph. A
-- rolled-back refresh must leave it dirty so the next invocation retries.
UPDATE content.lesson SET objective_id='objective-b' WHERE lesson_id='beta';
DO $test$
BEGIN
    ASSERT (SELECT requested_generation>completed_generation
            FROM retrieval.context_graph_refresh WHERE singleton);
    ASSERT NOT EXISTS(SELECT FROM retrieval.related_editions(
        ARRAY['30000000-0000-0000-0000-000000000001'::uuid],'en-US',10));
END
$test$;
SAVEPOINT aborted_refresh;
DO $test$
DECLARE status record;
BEGIN
    SELECT * INTO STRICT status FROM retrieval.refresh_context_if_dirty();
    ASSERT status.refreshed AND status.objective_count=2;
END
$test$;
ROLLBACK TO aborted_refresh;
DO $test$
DECLARE status record;
BEGIN
    ASSERT (SELECT requested_generation>completed_generation
            FROM retrieval.context_graph_refresh WHERE singleton);
    SELECT * INTO STRICT status FROM retrieval.refresh_context_if_dirty();
    ASSERT status.refreshed AND status.objective_count=2;
END
$test$;

UPDATE content.lesson SET objective_id='objective-a' WHERE lesson_id='beta';
DO $test$
DECLARE status record;
BEGIN
    SELECT * INTO STRICT status FROM retrieval.refresh_context_if_dirty();
    ASSERT status.refreshed AND status.objective_count=1;
    ASSERT (SELECT count(*) FROM retrieval.related_editions(
        ARRAY['30000000-0000-0000-0000-000000000001'::uuid],'en-US',10))=1;
END
$test$;

-- Approval withdrawal disappears from canonical reads before the derived graph
-- is rebuilt, then the dirty refresh removes its stale node.
DELETE FROM content.approval WHERE lesson_id='beta';
DO $test$
DECLARE status record;
BEGIN
    ASSERT NOT EXISTS(SELECT FROM retrieval.related_editions(
        ARRAY['30000000-0000-0000-0000-000000000001'::uuid],'en-US',10));
    ASSERT (SELECT count(*) FROM ONLY retrieval_context."Edition")=2;
    SELECT * INTO STRICT status FROM retrieval.refresh_context_if_dirty();
    ASSERT status.refreshed;
    ASSERT (status.edition_count,status.objective_count,status.relationship_count)=(1,1,1);
END
$test$;

INSERT INTO content.approval(
    program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale
) VALUES ('refresh-fixture','1','beta','en-US',1,'refresh-reviewer','Reapproved');
DO $test$
DECLARE status record;
BEGIN
    SELECT * INTO STRICT status FROM retrieval.refresh_context_if_dirty();
    ASSERT status.refreshed AND status.edition_count=2;
END
$test$;

-- Approval metadata changes are durable invalidations even when projection
-- membership is unchanged.
UPDATE content.approval SET rationale='Reapproved after review' WHERE lesson_id='beta';
DO $test$
DECLARE status record;
BEGIN
    PERFORM retrieval.refresh_context_graph();
    ASSERT (SELECT requested_generation>completed_generation
            FROM retrieval.context_graph_refresh WHERE singleton),
           'manual refresh must not acknowledge scheduler state';
    SELECT * INTO STRICT status FROM retrieval.refresh_context_if_dirty();
    ASSERT status.refreshed AND status.edition_count=2;
END
$test$;

-- Unlisting hides every canonical edition immediately; the next refresh removes
-- the now-withdrawn public projection. Relisting makes it dirty again.
UPDATE catalog.program SET listed=false WHERE program_id='refresh-fixture';
DO $test$
DECLARE status record;
BEGIN
    ASSERT NOT EXISTS(SELECT FROM content.approved_edition
                      WHERE program_id='refresh-fixture');
    ASSERT NOT EXISTS(SELECT FROM retrieval.related_editions(
        ARRAY['30000000-0000-0000-0000-000000000001'::uuid],'en-US',10));
    SELECT * INTO STRICT status FROM retrieval.refresh_context_if_dirty();
    ASSERT status.refreshed;
    ASSERT (status.edition_count,status.objective_count,status.relationship_count)=(0,0,0);
END
$test$;
UPDATE catalog.program SET listed=true WHERE program_id='refresh-fixture';
DO $test$
DECLARE status record;
BEGIN
    SELECT * INTO STRICT status FROM retrieval.refresh_context_if_dirty();
    ASSERT status.refreshed;
    ASSERT (status.edition_count,status.objective_count,status.relationship_count)=(2,1,2);
END
$test$;

SET LOCAL ROLE retrieval_refresh_reader_test;
DO $test$
BEGIN
    ASSERT (SELECT count(*) FROM retrieval.related_editions(
        ARRAY['30000000-0000-0000-0000-000000000001'::uuid],'en-US',10))=1;
    BEGIN
        PERFORM * FROM retrieval.context_graph_refresh;
        RAISE EXCEPTION 'reader unexpectedly read graph refresh state';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
END
$test$;
RESET ROLE;

SET LOCAL ROLE retrieval_refresh_projector_test;
DO $test$
DECLARE status record;
BEGIN
    SELECT * INTO STRICT status FROM retrieval.refresh_context_if_dirty();
    ASSERT NOT status.refreshed;
    BEGIN
        PERFORM * FROM retrieval.context_graph_refresh;
        RAISE EXCEPTION 'projector unexpectedly read graph refresh state';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
END
$test$;
RESET ROLE;

-- Scheduling is an explicit operator action, not a migration side effect.
DO $test$
DECLARE scheduled_job_id bigint;
BEGIN
    SELECT cron.schedule(
        'matrix-retrieval-context-refresh','* * * * *',
        'SELECT * FROM retrieval.refresh_context_if_dirty()'
    ) INTO STRICT scheduled_job_id;
    ASSERT EXISTS(
        SELECT FROM cron.job scheduled
        WHERE scheduled.jobid=scheduled_job_id
          AND scheduled.jobname='matrix-retrieval-context-refresh'
          AND scheduled.command='SELECT * FROM retrieval.refresh_context_if_dirty()'
    );
    ASSERT cron.unschedule(scheduled_job_id);
    ASSERT NOT EXISTS(
        SELECT FROM cron.job scheduled WHERE scheduled.jobid=scheduled_job_id
    );
END
$test$;

ROLLBACK;
