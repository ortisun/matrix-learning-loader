BEGIN;

SELECT set_config('test.owner_token', :'owner_token', true) AS owner_context \gset
SELECT set_config('test.foreign_token', :'foreign_token', true) AS foreign_context \gset

DO $test$
DECLARE
    owner_tenant uuid;
    owner_learner uuid;
    foreign_tenant uuid;
    foreign_learner uuid;
    peer_learner uuid := gen_random_uuid();
    anchor uuid;
    note uuid;
BEGIN
    SELECT tenant_id,user_id INTO STRICT owner_tenant,owner_learner
    FROM identity.resolve_session(current_setting('test.owner_token'));
    SELECT tenant_id,user_id INTO STRICT foreign_tenant,foreign_learner
    FROM identity.resolve_session(current_setting('test.foreign_token'));
    SELECT edition_id INTO STRICT anchor FROM content.published_lesson WHERE lesson_id='qa-reader' AND locale='en-US';
    INSERT INTO identity.membership VALUES(owner_tenant,peer_learner);
    INSERT INTO workspace.note(tenant_id,author_id,edition_id,body)
    VALUES(owner_tenant,owner_learner,anchor,'quasar owneronly') RETURNING note_id INTO note;
    INSERT INTO workspace.note(tenant_id,author_id,edition_id,body)
    VALUES(owner_tenant,peer_learner,anchor,'quasar peeronly'),(foreign_tenant,foreign_learner,anchor,'quasar foreignonly');

    SET LOCAL ROLE web_test;
    ASSERT NOT EXISTS(SELECT FROM retrieval.lexical_candidates('quasar','en-US',NULL,NULL,1));
    PERFORM set_config('learning.tenant',owner_tenant::text,true);
    PERFORM set_config('learning.user',owner_learner::text,true);
    ASSERT (SELECT source_id FROM retrieval.lexical_candidates('quasar','en-US',NULL,NULL,1))=note;
    ASSERT (SELECT count(*) FROM retrieval.lexical_candidates('quasar','en-US',NULL,NULL,50))=1;
    ASSERT NOT EXISTS(SELECT FROM retrieval.lexical_candidates('foreignonly OR peeronly','en-US',NULL,NULL,10));
    ASSERT NOT EXISTS(SELECT FROM retrieval.lexical_candidates('quasar','pt-BR',NULL,NULL,10));
    ASSERT NOT EXISTS(SELECT FROM retrieval.lexical_candidates('quasar','en-US','other-program',NULL,10));
    ASSERT (SELECT kind FROM retrieval.lexical_candidates('synthetic paragraph','en-US',NULL,NULL,10))='lesson';
    ASSERT NOT EXISTS(SELECT FROM retrieval.lexical_candidates('sha256 checksum','en-US',NULL,NULL,10));
    PERFORM set_config('learning.user',peer_learner::text,true);
    ASSERT NOT EXISTS(SELECT FROM retrieval.lexical_candidates('owneronly','en-US',NULL,NULL,10));
    RESET ROLE;
END
$test$;

ROLLBACK;
