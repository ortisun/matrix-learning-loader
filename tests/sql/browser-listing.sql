\set ON_ERROR_STOP on
BEGIN;

CREATE ROLE listing_browser_test NOLOGIN;
GRANT USAGE ON SCHEMA catalog TO listing_browser_test;
GRANT EXECUTE ON FUNCTION catalog.browser_listing(text,uuid),
    catalog.set_browser_listing(text,uuid,bigint,uuid,boolean,text)
TO listing_browser_test;

INSERT INTO identity.membership(tenant_id,user_id) VALUES
    ('81000000-0000-0000-0000-000000000001','82000000-0000-0000-0000-000000000001'),
    ('81000000-0000-0000-0000-000000000001','82000000-0000-0000-0000-000000000002'),
    ('81000000-0000-0000-0000-000000000002','82000000-0000-0000-0000-000000000001');
INSERT INTO identity.platform_catalog_manager(tenant_id,user_id) VALUES
    ('81000000-0000-0000-0000-000000000001','82000000-0000-0000-0000-000000000001');
INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at,revoked_at) VALUES
    (digest(repeat('91',32),'sha256'),'81000000-0000-0000-0000-000000000001',
        '82000000-0000-0000-0000-000000000001',clock_timestamp()+interval '1 hour',NULL),
    (digest(repeat('92',32),'sha256'),'81000000-0000-0000-0000-000000000001',
        '82000000-0000-0000-0000-000000000002',clock_timestamp()+interval '1 hour',NULL),
    (digest(repeat('93',32),'sha256'),'81000000-0000-0000-0000-000000000002',
        '82000000-0000-0000-0000-000000000001',clock_timestamp()+interval '1 hour',NULL),
    (digest(repeat('94',32),'sha256'),'81000000-0000-0000-0000-000000000001',
        '82000000-0000-0000-0000-000000000001',clock_timestamp()-interval '1 second',NULL),
    (digest(repeat('95',32),'sha256'),'81000000-0000-0000-0000-000000000001',
        '82000000-0000-0000-0000-000000000001',clock_timestamp()+interval '1 hour',clock_timestamp());

INSERT INTO catalog.program(program_id,name,public_id) VALUES
    ('listing-fixture','Listing fixture','83000000-0000-0000-0000-000000000001'),
    ('listing-empty','Empty fixture','83000000-0000-0000-0000-000000000002');
INSERT INTO curriculum.inventory(program_id,version,document) VALUES
    ('listing-fixture','1','{"program":"listing-fixture","version":"1","domains":[{"id":"d","objectives":[{"id":"o","competency":"Test objective"}]}]}');
INSERT INTO content.lesson(
    program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls
)
SELECT 'listing-fixture','1','o','lesson',revision,'en-US','Title','Body',
       ARRAY['https://example.test/reference']
FROM generate_series(1,2) revision;
INSERT INTO content.approval(program_id,curriculum_version,lesson_id,revision,locale,rationale)
VALUES ('listing-fixture','1','lesson',1,'en-US','Synthetic exact revision approval');

SELECT set_config('test.listing_generation',requested_generation::text,true)
FROM retrieval.context_graph_refresh WHERE singleton;

SET LOCAL ROLE listing_browser_test;
DO $test$
DECLARE
    token text := repeat('91',32);
    program uuid := '83000000-0000-0000-0000-000000000001';
    empty_program uuid := '83000000-0000-0000-0000-000000000002';
    publish_request uuid := '84000000-0000-0000-0000-000000000001';
    unpublish_request uuid := '84000000-0000-0000-0000-000000000002';
    status record;
BEGIN
    SELECT * INTO STRICT status FROM catalog.browser_listing(token,program);
    ASSERT (status.program_name,status.listed,status.listing_version,status.approved_editions)
        =ROW('Listing fixture'::text,false,0::bigint,1::bigint);
    ASSERT NOT EXISTS(SELECT FROM catalog.browser_listing(token,gen_random_uuid()));
    ASSERT catalog.set_browser_listing(NULL,program,0,gen_random_uuid(),true,'Reason')='unauthenticated';
    ASSERT catalog.set_browser_listing('bad',program,0,gen_random_uuid(),true,'Reason')='unauthenticated';
    ASSERT catalog.set_browser_listing(repeat('94',32),program,0,gen_random_uuid(),true,'Reason')='unauthenticated';
    ASSERT catalog.set_browser_listing(repeat('95',32),program,0,gen_random_uuid(),true,'Reason')='unauthenticated';
    ASSERT catalog.set_browser_listing(repeat('92',32),program,0,gen_random_uuid(),true,'Reason')='forbidden';
    ASSERT catalog.set_browser_listing(repeat('93',32),program,0,gen_random_uuid(),true,'Reason')='forbidden';
    BEGIN
        PERFORM * FROM catalog.browser_listing(repeat('92',32),program);
        RAISE EXCEPTION 'non-manager read listing controls';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    ASSERT catalog.set_browser_listing(token,NULL,0,gen_random_uuid(),true,'Reason')='invalid';
    ASSERT catalog.set_browser_listing(token,program,NULL,gen_random_uuid(),true,'Reason')='invalid';
    ASSERT catalog.set_browser_listing(token,program,-1,gen_random_uuid(),true,'Reason')='invalid';
    ASSERT catalog.set_browser_listing(token,program,0,NULL,true,'Reason')='invalid';
    ASSERT catalog.set_browser_listing(token,program,0,gen_random_uuid(),NULL,'Reason')='invalid';
    ASSERT catalog.set_browser_listing(token,program,0,gen_random_uuid(),true,E' \n\t')='invalid';
    ASSERT catalog.set_browser_listing(token,program,0,gen_random_uuid(),true,repeat('x',2001))='invalid';
    ASSERT catalog.set_browser_listing(token,gen_random_uuid(),0,gen_random_uuid(),true,'Reason')='not_found';
    ASSERT catalog.set_browser_listing(token,empty_program,0,gen_random_uuid(),true,'Reason')='needs_approval';
    ASSERT catalog.set_browser_listing(token,program,0,gen_random_uuid(),false,'Already hidden')='no_change';
    ASSERT catalog.set_browser_listing(token,program,0,gen_random_uuid(),false,repeat('x',2000))='no_change';
    ASSERT catalog.set_browser_listing(token,program,0,gen_random_uuid(),false,E'Reviewed editions\n\tReady for listing')='no_change';

    ASSERT catalog.set_browser_listing(token,program,0,publish_request,true,'Publish reviewed edition')='changed';
    ASSERT catalog.set_browser_listing(token,program,0,publish_request,true,'Publish reviewed edition')='replayed';
    ASSERT catalog.set_browser_listing(token,program,0,publish_request,false,'Publish reviewed edition')='conflict';
    ASSERT catalog.set_browser_listing(token,program,1,publish_request,true,'Publish reviewed edition')='conflict';
    ASSERT catalog.set_browser_listing(token,program,0,publish_request,true,'Changed rationale')='conflict';
    ASSERT catalog.set_browser_listing(token,empty_program,0,publish_request,true,'Publish reviewed edition')='conflict';
    ASSERT catalog.set_browser_listing(token,program,0,gen_random_uuid(),false,'Old form')='stale';
    ASSERT catalog.set_browser_listing(token,program,1,unpublish_request,false,'Withdraw listing')='changed';
    -- A delayed retry of the original publish never publishes again.
    ASSERT catalog.set_browser_listing(token,program,0,publish_request,true,'Publish reviewed edition')='replayed';
    SELECT * INTO STRICT status FROM catalog.browser_listing(token,program);
    ASSERT NOT status.listed AND status.listing_version=2 AND status.approved_editions=1;
    ASSERT catalog.set_browser_listing(token,program,2,gen_random_uuid(),false,'Already hidden')='no_change';
    BEGIN
        PERFORM * FROM catalog.listing_event;
        RAISE EXCEPTION 'browser read raw listing audit';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    BEGIN
        UPDATE catalog.program AS target SET listed=true WHERE target.public_id=program;
        RAISE EXCEPTION 'browser updated raw listing';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
END
$test$;
RESET ROLE;

DO $test$
DECLARE event record;
BEGIN
    ASSERT (SELECT count(*) FROM catalog.listing_event WHERE program_id='listing-fixture')=2;
    SELECT * INTO STRICT event FROM catalog.listing_event
    WHERE request_id='84000000-0000-0000-0000-000000000001';
    ASSERT (event.previous_listed,event.new_listed,event.expected_version,event.listing_version)
        =ROW(false,true,0::bigint,1::bigint);
    ASSERT (event.actor_tenant_id,event.actor_user_id)=
        ROW('81000000-0000-0000-0000-000000000001'::uuid,'82000000-0000-0000-0000-000000000001'::uuid);
    ASSERT event.rationale='Publish reviewed edition';
    ASSERT (SELECT requested_generation FROM retrieval.context_graph_refresh WHERE singleton)
        =current_setting('test.listing_generation')::bigint+2;
    BEGIN
        UPDATE catalog.listing_event SET rationale='tampered';
        RAISE EXCEPTION 'listing audit update accepted';
    EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;
    END;
    BEGIN
        DELETE FROM catalog.listing_event;
        RAISE EXCEPTION 'listing audit deletion accepted';
    EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;
    END;
END
$test$;

-- Legacy operator updates still work and invalidate optimistic browser versions.
UPDATE catalog.program SET listed=true WHERE program_id='listing-fixture';
UPDATE catalog.program SET listing_version=0 WHERE program_id='listing-fixture';
DO $test$
BEGIN
    ASSERT (SELECT (listed,listing_version) FROM catalog.program WHERE program_id='listing-fixture')
        =ROW(true,3::bigint);
    ASSERT catalog.set_browser_listing(repeat('91',32),'83000000-0000-0000-0000-000000000001',
        2,gen_random_uuid(),false,'Stale after operator change')='stale';
END
$test$;
-- Unlisting is allowed even if an operator has withdrawn the last approval.
DELETE FROM content.approval WHERE program_id='listing-fixture';
DO $test$
BEGIN
    ASSERT catalog.set_browser_listing(repeat('91',32),'83000000-0000-0000-0000-000000000001',
        3,gen_random_uuid(),false,'Withdraw empty listing')='changed';
    ASSERT catalog.set_browser_listing(repeat('91',32),'83000000-0000-0000-0000-000000000001',
        4,gen_random_uuid(),true,'No approved editions')='needs_approval';
END
$test$;

-- Simulate expiry during the write, after the 0021 graph invalidation trigger.
-- The entire mutation, audit and graph generation must roll back together.
CREATE FUNCTION pg_temp.expire_listing_session() RETURNS trigger
LANGUAGE plpgsql AS $function$
BEGIN
    UPDATE identity.session SET expires_at=clock_timestamp()-interval '1 second'
    WHERE token_hash=public.digest(repeat('91',32),'sha256');
    RETURN NEW;
END
$function$;
CREATE TRIGGER zz_expire_listing_session AFTER UPDATE OF listed ON catalog.program
FOR EACH ROW WHEN (OLD.listed IS DISTINCT FROM NEW.listed)
EXECUTE FUNCTION pg_temp.expire_listing_session();
INSERT INTO content.approval(program_id,curriculum_version,lesson_id,revision,locale,rationale)
VALUES ('listing-fixture','1','lesson',1,'en-US','Restore fixture approval');
SELECT set_config('test.listing_generation',requested_generation::text,true)
FROM retrieval.context_graph_refresh WHERE singleton;
DO $test$
DECLARE before_count bigint;
BEGIN
    SELECT count(*) INTO before_count FROM catalog.listing_event;
    ASSERT catalog.set_browser_listing(repeat('91',32),'83000000-0000-0000-0000-000000000001',
        4,'84000000-0000-0000-0000-000000000003',true,'Expired during mutation')='unauthenticated';
    ASSERT (SELECT (listed,listing_version) FROM catalog.program WHERE program_id='listing-fixture')
        =ROW(false,4::bigint);
    ASSERT (SELECT count(*) FROM catalog.listing_event)=before_count;
    ASSERT (SELECT requested_generation FROM retrieval.context_graph_refresh WHERE singleton)
        =current_setting('test.listing_generation')::bigint;
    ASSERT EXISTS(SELECT FROM catalog.browser_listing(repeat('91',32),
        '83000000-0000-0000-0000-000000000001'));
END
$test$;
DROP TRIGGER zz_expire_listing_session ON catalog.program;

DELETE FROM identity.platform_catalog_manager
WHERE tenant_id='81000000-0000-0000-0000-000000000001'
  AND user_id='82000000-0000-0000-0000-000000000001';
DO $test$
BEGIN
    ASSERT catalog.set_browser_listing(repeat('91',32),'83000000-0000-0000-0000-000000000001',
        0,'84000000-0000-0000-0000-000000000001',true,'Publish reviewed edition')='forbidden';
    ASSERT NOT has_function_privilege('public','catalog.browser_listing(text,uuid)','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'catalog.set_browser_listing(text,uuid,bigint,uuid,boolean,text)','EXECUTE');
    ASSERT NOT has_table_privilege('listing_browser_test','catalog.listing_event','SELECT');
    ASSERT NOT has_table_privilege('listing_browser_test','catalog.program','UPDATE');
    ASSERT NOT EXISTS(SELECT FROM information_schema.columns
        WHERE table_schema='catalog' AND table_name='listing_event' AND column_name LIKE '%token%');
END
$test$;
DELETE FROM identity.membership WHERE tenant_id='81000000-0000-0000-0000-000000000001';
DO $test$
BEGIN
    ASSERT EXISTS(SELECT FROM catalog.listing_event
        WHERE actor_tenant_id='81000000-0000-0000-0000-000000000001'
          AND actor_user_id='82000000-0000-0000-0000-000000000001');
END
$test$;

ROLLBACK;
