\set ON_ERROR_STOP on
BEGIN;

CREATE ROLE browser_review_test NOLOGIN;
GRANT USAGE ON SCHEMA content TO browser_review_test;
GRANT EXECUTE ON FUNCTION content.can_review(text),
    content.reviewer_queue(text),
    content.reviewer_edition(text,uuid,uuid),
    content.approve_browser_edition(text,uuid,uuid,text,text)
TO browser_review_test;

INSERT INTO catalog.program(program_id,name,listed)
VALUES ('review-fixture','Review fixture',false),
       ('review-other','Other review fixture',false);

INSERT INTO curriculum.inventory(program_id,version,document) VALUES
('review-fixture','1','{
  "program":"review-fixture","version":"1","domains":[{
    "id":"review-domain","objectives":[
      {"id":"review-objective","competency":"Review content"}
    ]
  }]
}'),
('review-other','1','{
  "program":"review-other","version":"1","domains":[{
    "id":"review-domain","objectives":[
      {"id":"review-objective","competency":"Review other content"}
    ]
  }]
}');

INSERT INTO content.lesson(
    program_id,curriculum_version,objective_id,lesson_id,revision,locale,
    title,body,source_urls
) VALUES
('review-fixture','1','review-objective','browser-target',1,'pt-BR',
 'Browser target','Exact browser body',ARRAY['https://example.test/browser']),
('review-fixture','1','review-objective','self-target',1,'en-US',
 'Self target','Exact self body',ARRAY['https://example.test/self']),
('review-fixture','1','review-objective','legacy-target',1,'en-US',
 'Legacy target','Exact legacy body',ARRAY['https://example.test/legacy']),
('review-fixture','1','review-objective','stale-target',1,'en-US',
 'Stale target','Original body',ARRAY['https://example.test/stale']),
('review-fixture','1','review-objective','expiry-target',1,'en-US',
 'Expiry target','Expiry body',ARRAY['https://example.test/expiry']),
('review-other','1','review-objective','other-target',1,'en-US',
 'Other target','Other body',ARRAY['https://example.test/other']);

INSERT INTO content.approval(
    program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale
) VALUES (
    'review-fixture','1','legacy-target','en-US',1,
    'legacy-cli-reviewer','Legacy CLI rationale'
);

DO $test$
DECLARE
    reviewer_tenant uuid := '71000000-0000-0000-0000-000000000001';
    reviewer_user uuid := '72000000-0000-0000-0000-000000000001';
    peer_user uuid := '72000000-0000-0000-0000-000000000002';
    author_user uuid := '72000000-0000-0000-0000-000000000003';
    other_tenant uuid := '71000000-0000-0000-0000-000000000002';
    expired_user uuid := '72000000-0000-0000-0000-000000000004';
    revoked_user uuid := '72000000-0000-0000-0000-000000000005';
BEGIN
    INSERT INTO identity.membership(tenant_id,user_id) VALUES
        (reviewer_tenant,reviewer_user),(reviewer_tenant,peer_user),
        (reviewer_tenant,author_user),(other_tenant,author_user),
        (reviewer_tenant,expired_user),(reviewer_tenant,revoked_user);
    INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at,revoked_at) VALUES
        (digest(repeat('81',32),'sha256'),reviewer_tenant,reviewer_user,clock_timestamp()+interval '1 hour',NULL),
        (digest(repeat('82',32),'sha256'),reviewer_tenant,peer_user,clock_timestamp()+interval '1 hour',NULL),
        (digest(repeat('83',32),'sha256'),other_tenant,author_user,clock_timestamp()+interval '1 hour',NULL),
        (digest(repeat('84',32),'sha256'),reviewer_tenant,expired_user,clock_timestamp()-interval '1 second',NULL),
        (digest(repeat('85',32),'sha256'),reviewer_tenant,revoked_user,clock_timestamp()+interval '1 hour',clock_timestamp());
    INSERT INTO identity.platform_content_reviewer(tenant_id,user_id) VALUES
        (reviewer_tenant,reviewer_user),(other_tenant,author_user),
        (reviewer_tenant,expired_user),(reviewer_tenant,revoked_user);

    INSERT INTO content.authoring_event(
        resource_kind,program_id,curriculum_version,objective_id,lesson_id,
        revision,locale,edition_id,actor_tenant_id,actor_user_id
    )
    SELECT 'lesson',lesson.program_id,lesson.curriculum_version,lesson.objective_id,
           lesson.lesson_id,lesson.revision,lesson.locale,lesson.edition_id,
           reviewer_tenant,author_user
    FROM content.lesson lesson
    WHERE lesson.program_id='review-fixture' AND lesson.lesson_id='self-target';
END
$test$;

SELECT set_config('test.review_program_uuid',public_id::text,true)
FROM catalog.program WHERE program_id='review-fixture';
SELECT set_config('test.review_other_uuid',public_id::text,true)
FROM catalog.program WHERE program_id='review-other';
SELECT set_config('test.review_legacy_edition',edition_id::text,true)
FROM content.lesson WHERE program_id='review-fixture' AND lesson_id='legacy-target';

SET LOCAL ROLE browser_review_test;
DO $test$
DECLARE
    reviewer_token text := repeat('81',32);
    peer_token text := repeat('82',32);
    expired_token text := repeat('84',32);
    revoked_token text := repeat('85',32);
    program_uuid uuid := current_setting('test.review_program_uuid')::uuid;
    edition uuid;
    detail record;
BEGIN
    ASSERT content.can_review(reviewer_token);
    ASSERT NOT content.can_review('short');
    ASSERT NOT content.can_review(peer_token);
    ASSERT NOT content.can_review(expired_token);
    ASSERT NOT content.can_review(revoked_token);

    ASSERT (SELECT count(*) FROM content.reviewer_queue(reviewer_token))=5;
    ASSERT NOT EXISTS(
        SELECT FROM content.reviewer_queue(reviewer_token)
        WHERE lesson_id='legacy-target'
    );
    ASSERT (SELECT string_agg(lesson_id,',' ORDER BY ordinal)
            FROM (SELECT lesson_id,row_number() OVER () ordinal
                  FROM content.reviewer_queue(reviewer_token)) queue)
        ='browser-target,expiry-target,self-target,stale-target,other-target';

    SELECT queue.edition_id INTO STRICT edition
    FROM content.reviewer_queue(reviewer_token) queue
    WHERE queue.lesson_id='browser-target';
    SELECT * INTO STRICT detail
    FROM content.reviewer_edition(reviewer_token,program_uuid,edition);
    ASSERT detail.program_name='Review fixture'
       AND detail.objective_id='review-objective'
       AND detail.body='Exact browser body'
       AND detail.source_urls=ARRAY['https://example.test/browser']
       AND detail.material_digest ~ '^[0-9a-f]{64}$'
       AND detail.approval_rationale IS NULL
       AND NOT detail.own_draft;

    BEGIN
        PERFORM content.reviewer_queue(peer_token);
        RAISE EXCEPTION 'unprivileged reviewer queue read accepted';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    BEGIN
        PERFORM content.reviewer_edition('short',program_uuid,edition);
        RAISE EXCEPTION 'unauthenticated reviewer edition read accepted';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
END
$test$;
RESET ROLE;

SET LOCAL ROLE browser_review_test;
DO $test$
DECLARE
    reviewer_token text := repeat('81',32);
    peer_token text := repeat('82',32);
    same_user_other_tenant_token text := repeat('83',32);
    expired_token text := repeat('84',32);
    revoked_token text := repeat('85',32);
    program_uuid uuid := current_setting('test.review_program_uuid')::uuid;
    other_uuid uuid := current_setting('test.review_other_uuid')::uuid;
    missing_uuid uuid := '73000000-0000-0000-0000-000000000099';
    browser_edition uuid;
    self_edition uuid;
    legacy_edition uuid;
    browser_digest text;
    self_digest text;
    legacy_digest text;
    legacy_rationale text;
    detail record;
BEGIN
    SELECT edition_id INTO STRICT browser_edition
    FROM content.reviewer_queue(reviewer_token) WHERE lesson_id='browser-target';
    SELECT edition_id,material_digest INTO STRICT detail
    FROM content.reviewer_edition(reviewer_token,program_uuid,browser_edition);
    browser_digest := detail.material_digest;
    SELECT edition_id INTO STRICT self_edition
    FROM content.reviewer_queue(reviewer_token) WHERE lesson_id='self-target';
    SELECT material_digest INTO STRICT self_digest
    FROM content.reviewer_edition(reviewer_token,program_uuid,self_edition);
    SELECT * INTO STRICT detail
    FROM content.reviewer_edition(
        same_user_other_tenant_token,program_uuid,self_edition
    );
    ASSERT detail.own_draft;
    legacy_edition := current_setting('test.review_legacy_edition')::uuid;
    SELECT material_digest,approval_rationale
    INTO STRICT legacy_digest,legacy_rationale
    FROM content.reviewer_edition(reviewer_token,program_uuid,legacy_edition);
    ASSERT legacy_rationale='Legacy CLI rationale';

    ASSERT content.approve_browser_edition('short',program_uuid,browser_edition,
        browser_digest,'Browser rationale')='unauthenticated';
    ASSERT content.approve_browser_edition(peer_token,program_uuid,browser_edition,
        browser_digest,'Browser rationale')='forbidden';
    ASSERT content.approve_browser_edition(expired_token,program_uuid,browser_edition,
        browser_digest,'Browser rationale')='unauthenticated';
    ASSERT content.approve_browser_edition(revoked_token,program_uuid,browser_edition,
        browser_digest,'Browser rationale')='unauthenticated';
    ASSERT content.approve_browser_edition(reviewer_token,missing_uuid,browser_edition,
        browser_digest,'Browser rationale')='not_found';
    ASSERT content.approve_browser_edition(reviewer_token,other_uuid,browser_edition,
        browser_digest,'Browser rationale')='not_found';
    ASSERT content.approve_browser_edition(reviewer_token,program_uuid,browser_edition,
        'not-a-digest','Browser rationale')='invalid';
    ASSERT content.approve_browser_edition(reviewer_token,program_uuid,browser_edition,
        browser_digest,'  ')='invalid';
    ASSERT content.approve_browser_edition(reviewer_token,program_uuid,browser_edition,
        browser_digest,repeat('r',2001))='invalid';
    ASSERT content.approve_browser_edition(reviewer_token,program_uuid,browser_edition,
        repeat('0',64),E'Line one\nLine two\tcontext')='stale';
    ASSERT content.approve_browser_edition(reviewer_token,program_uuid,browser_edition,
        repeat('0',64),'Browser rationale')='stale';
    ASSERT content.approve_browser_edition(same_user_other_tenant_token,program_uuid,self_edition,
        self_digest,'Cannot self review')='self_review';
    ASSERT content.approve_browser_edition(reviewer_token,program_uuid,legacy_edition,
        legacy_digest,'Legacy CLI rationale')='conflict';

    ASSERT content.approve_browser_edition(reviewer_token,program_uuid,browser_edition,
        browser_digest,'Browser rationale')='created';
    ASSERT content.approve_browser_edition(reviewer_token,program_uuid,browser_edition,
        browser_digest,'Browser rationale')='replayed';
    ASSERT content.approve_browser_edition(reviewer_token,program_uuid,browser_edition,
        browser_digest,'Changed rationale')='conflict';
    SELECT * INTO STRICT detail
    FROM content.reviewer_edition(reviewer_token,program_uuid,browser_edition);
    ASSERT detail.approval_rationale='Browser rationale';
END
$test$;
RESET ROLE;

-- A previously rendered digest must not approve material changed by another
-- trusted writer before the reviewer command acquires its edition lock.
DO $test$
DECLARE
    token text := repeat('81',32);
    program_uuid uuid := current_setting('test.review_program_uuid')::uuid;
    stale_edition uuid;
    old_digest text;
BEGIN
    SELECT lesson.edition_id INTO STRICT stale_edition FROM content.lesson lesson
    WHERE lesson.program_id='review-fixture' AND lesson.lesson_id='stale-target';
    SELECT material_digest INTO STRICT old_digest
    FROM content.reviewer_edition(token,program_uuid,stale_edition);
    UPDATE content.lesson SET body='Changed after render'
    WHERE edition_id=stale_edition;
    SET LOCAL ROLE browser_review_test;
    ASSERT content.approve_browser_edition(token,program_uuid,stale_edition,
        old_digest,'Stale rationale')='stale';
    RESET ROLE;
END
$test$;

-- Force expiry after approval insertion. The wrapper subtransaction must roll
-- back both canonical approval and browser review event.
CREATE FUNCTION pg_temp.expire_reviewer_session()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog AS $function$
BEGIN
    IF NEW.lesson_id='expiry-target' THEN
        UPDATE identity.session SET expires_at=clock_timestamp()-interval '1 second'
        WHERE token_hash=public.digest(repeat('81',32),'sha256');
    END IF;
    RETURN NEW;
END
$function$;
CREATE TRIGGER zz_expire_reviewer_session
BEFORE INSERT ON content.approval
FOR EACH ROW EXECUTE FUNCTION pg_temp.expire_reviewer_session();

SET LOCAL ROLE browser_review_test;
DO $test$
DECLARE
    token text := repeat('81',32);
    program_uuid uuid := current_setting('test.review_program_uuid')::uuid;
    edition uuid;
    digest_value text;
BEGIN
    SELECT queue.edition_id INTO STRICT edition
    FROM content.reviewer_queue(token) queue WHERE lesson_id='expiry-target';
    SELECT material_digest INTO STRICT digest_value
    FROM content.reviewer_edition(token,program_uuid,edition);
    ASSERT content.approve_browser_edition(token,program_uuid,edition,
        digest_value,'Expiry rationale')='unauthenticated';
END
$test$;
RESET ROLE;
DROP TRIGGER zz_expire_reviewer_session ON content.approval;

DO $test$
DECLARE review_event record;
BEGIN
    ASSERT NOT EXISTS(
        SELECT FROM content.approval WHERE lesson_id='expiry-target'
    );
    ASSERT (SELECT count(*) FROM content.browser_review_event)=1;
    SELECT * INTO STRICT review_event FROM content.browser_review_event;
    ASSERT review_event.actor_tenant_id='71000000-0000-0000-0000-000000000001'
       AND review_event.actor_user_id='72000000-0000-0000-0000-000000000001'
       AND review_event.material_digest ~ '^[0-9a-f]{64}$'
       AND review_event.rationale='Browser rationale';
    ASSERT (SELECT reviewer FROM content.approval
            WHERE lesson_id='legacy-target')='legacy-cli-reviewer';
    ASSERT NOT EXISTS(
        SELECT FROM content.browser_review_event event
        JOIN content.lesson lesson ON lesson.edition_id=event.edition_id
        WHERE lesson.lesson_id='legacy-target'
    );
    BEGIN
        UPDATE content.browser_review_event SET rationale='tampered';
        RAISE EXCEPTION 'browser review event update accepted';
    EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;
    END;
    BEGIN
        DELETE FROM content.browser_review_event;
        RAISE EXCEPTION 'browser review event deletion accepted';
    EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;
    END;
END
$test$;

-- Queue work is bounded even when more pending editions exist.
INSERT INTO content.lesson(
    program_id,curriculum_version,objective_id,lesson_id,revision,locale,
    title,body,source_urls
)
SELECT 'review-other','1','review-objective',
       format('bulk-%s',to_char(number,'FM00')),1,'en-US',
       format('Bulk %s',number),format('Bulk body %s',number),
       ARRAY[format('https://example.test/bulk/%s',number)]
FROM generate_series(1,51) number;
SET LOCAL ROLE browser_review_test;
DO $test$
BEGIN
    ASSERT (SELECT count(*) FROM content.reviewer_queue(repeat('81',32)))=50;
END
$test$;
RESET ROLE;

DO $test$
BEGIN
    ASSERT NOT has_table_privilege('browser_review_test','identity.platform_content_reviewer','SELECT');
    ASSERT NOT has_table_privilege('browser_review_test','content.lesson','SELECT');
    ASSERT NOT has_table_privilege('browser_review_test','content.approval','SELECT');
    ASSERT NOT has_table_privilege('browser_review_test','content.authoring_event','SELECT');
    ASSERT NOT has_table_privilege('browser_review_test','content.browser_review_event','SELECT');
    ASSERT NOT has_function_privilege('public','content.can_review(text)','EXECUTE');
    ASSERT NOT has_function_privilege('public','content.reviewer_queue(text)','EXECUTE');
    ASSERT NOT has_function_privilege('public','content.reviewer_edition(text,uuid,uuid)','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'content.approve_browser_edition(text,uuid,uuid,text,text)','EXECUTE');
END
$test$;

ROLLBACK;
