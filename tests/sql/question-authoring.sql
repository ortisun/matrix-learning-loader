\set ON_ERROR_STOP on
BEGIN;

CREATE ROLE question_cli_test NOLOGIN;
GRANT USAGE ON SCHEMA curriculum,assessment TO question_cli_test;
GRANT SELECT ON curriculum.objective TO question_cli_test;
GRANT SELECT,INSERT ON assessment.item_version,assessment.item_key TO question_cli_test;
GRANT EXECUTE ON FUNCTION assessment.valid_single_choice_options(jsonb),
    assessment.valid_authoritative_references(text[]),
    assessment.store_practice_draft(text,text,text,text,integer,text,jsonb)
TO question_cli_test;

CREATE ROLE question_browser_test NOLOGIN;
GRANT USAGE ON SCHEMA assessment TO question_browser_test;
GRANT EXECUTE ON FUNCTION assessment.author_questions(text,uuid),
    assessment.author_question(text,uuid,uuid),
    assessment.author_store_question(text,uuid,text,text,text,integer,text,jsonb)
TO question_browser_test;

INSERT INTO catalog.program(program_id,name,listed)
VALUES ('question-authoring','Question authoring fixture',false),
       ('question-other','Question other fixture',false);
SELECT set_config('test.question_program_uuid',public_id::text,true)
FROM catalog.program WHERE program_id='question-authoring';
SELECT set_config('test.question_other_uuid',public_id::text,true)
FROM catalog.program WHERE program_id='question-other';

INSERT INTO curriculum.inventory(program_id,version,document) VALUES
('question-authoring','1','{
  "program":"question-authoring","version":"1","domains":[{
    "id":"question-domain","objectives":[
      {"id":"question-objective","competency":"Author questions"}
    ]
  }]
}'),
('question-other','1','{
  "program":"question-other","version":"1","domains":[{
    "id":"question-domain","objectives":[
      {"id":"question-objective","competency":"Other questions"}
    ]
  }]
}');

DO $test$
DECLARE
    manager_tenant uuid := '81000000-0000-0000-0000-000000000001';
    manager_user uuid := '82000000-0000-0000-0000-000000000001';
    peer_user uuid := '82000000-0000-0000-0000-000000000002';
    other_tenant uuid := '81000000-0000-0000-0000-000000000002';
    expired_user uuid := '82000000-0000-0000-0000-000000000003';
    revoked_user uuid := '82000000-0000-0000-0000-000000000004';
BEGIN
    INSERT INTO identity.membership(tenant_id,user_id) VALUES
        (manager_tenant,manager_user),(manager_tenant,peer_user),
        (other_tenant,manager_user),(manager_tenant,expired_user),
        (manager_tenant,revoked_user);
    INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at,revoked_at) VALUES
        (digest(repeat('91',32),'sha256'),manager_tenant,manager_user,clock_timestamp()+interval '1 hour',NULL),
        (digest(repeat('92',32),'sha256'),manager_tenant,peer_user,clock_timestamp()+interval '1 hour',NULL),
        (digest(repeat('93',32),'sha256'),other_tenant,manager_user,clock_timestamp()+interval '1 hour',NULL),
        (digest(repeat('94',32),'sha256'),manager_tenant,expired_user,clock_timestamp()-interval '1 second',NULL),
        (digest(repeat('95',32),'sha256'),manager_tenant,revoked_user,clock_timestamp()+interval '1 hour',clock_timestamp());
    INSERT INTO identity.platform_catalog_manager(tenant_id,user_id) VALUES
        (manager_tenant,manager_user),(manager_tenant,expired_user),
        (manager_tenant,revoked_user);
END
$test$;

SET LOCAL ROLE question_cli_test;
DO $test$
DECLARE
    material jsonb := '{
      "stem":"Which object scopes permissions?",
      "options":[{"id":"role","text":"Role"},{"id":"node","text":"Node"}],
      "references":["https://example.test/rbac","https://example.test/roles"],
      "correct_option_id":"role",
      "correct_feedback":"A Role is namespace scoped.",
      "incorrect_feedback":"Review RBAC scope."
    }';
    changed jsonb;
    stored record;
    first_uuid uuid;
BEGIN
    SELECT * INTO STRICT stored FROM assessment.store_practice_draft(
        'question-authoring','1','question-objective','cli-question',1,'en-US',material
    );
    ASSERT stored.status='created' AND stored.item_uuid IS NOT NULL;
    first_uuid := stored.item_uuid;
    SELECT * INTO STRICT stored FROM assessment.store_practice_draft(
        'question-authoring','1','question-objective','cli-question',1,'en-US',material
    );
    ASSERT stored.status='replayed' AND stored.item_uuid=first_uuid;

    changed := jsonb_set(material,'{incorrect_feedback}','"Changed feedback"');
    SELECT * INTO STRICT stored FROM assessment.store_practice_draft(
        'question-authoring','1','question-objective','cli-question',1,'en-US',changed
    );
    ASSERT stored.status='conflict' AND stored.item_uuid IS NULL;
    changed := jsonb_set(material,'{references,0}','"https://example.test/changed"');
    SELECT * INTO STRICT stored FROM assessment.store_practice_draft(
        'question-authoring','1','question-objective','cli-question',1,'en-US',changed
    );
    ASSERT stored.status='conflict' AND stored.item_uuid IS NULL;
    changed := jsonb_set(material,'{correct_option_id}','"node"');
    SELECT * INTO STRICT stored FROM assessment.store_practice_draft(
        'question-authoring','1','question-objective','cli-question',1,'en-US',changed
    );
    ASSERT stored.status='conflict' AND stored.item_uuid IS NULL;

    SELECT * INTO STRICT stored FROM assessment.store_practice_draft(
        'question-authoring','1','question-objective','bad-extra',1,'en-US',
        material||'{"unexpected":true}'::jsonb
    );
    ASSERT stored.status='invalid' AND stored.item_uuid IS NULL;
    SELECT * INTO STRICT stored FROM assessment.store_practice_draft(
        'question-authoring','1','question-objective','bad-envelope',1,'en-US',
        '[]'::jsonb
    );
    ASSERT stored.status='invalid' AND stored.item_uuid IS NULL;
    SELECT * INTO STRICT stored FROM assessment.store_practice_draft(
        'question-authoring','1','question-objective','bad-references',1,'en-US',
        jsonb_set(material,'{references}','{}'::jsonb)
    );
    ASSERT stored.status='invalid' AND stored.item_uuid IS NULL;
    SELECT * INTO STRICT stored FROM assessment.store_practice_draft(
        'question-authoring','1','question-objective','bad-key',1,'en-US',
        jsonb_set(material,'{correct_option_id}','"missing"')
    );
    ASSERT stored.status='invalid' AND stored.item_uuid IS NULL;
    SELECT * INTO STRICT stored FROM assessment.store_practice_draft(
        'question-authoring','1','missing-objective','bad-objective',1,'en-US',material
    );
    ASSERT stored.status='invalid' AND stored.item_uuid IS NULL;

    -- Existing restricted direct grants remain sufficient after item_uuid is
    -- added; the CLI needs only EXECUTE on the new shared operation.
    INSERT INTO assessment.item_version(
        program_id,curriculum_version,objective_id,item_id,revision,locale,
        stem,options,policy,authoritative_references
    ) VALUES (
        'question-authoring','1','question-objective','direct-question',1,'pt-BR',
        'Qual objeto limita permissões?',
        '[{"id":"role","text":"Role"},{"id":"node","text":"Node"}]',
        'single-choice-exact/1',ARRAY['https://example.test/direct']
    );
    INSERT INTO assessment.item_key(
        program_id,curriculum_version,objective_id,item_id,revision,locale,
        correct_option_id,correct_feedback,incorrect_feedback
    ) VALUES (
        'question-authoring','1','question-objective','direct-question',1,'pt-BR',
        'role','Correto.','Revise o escopo.'
    );
END
$test$;
RESET ROLE;

INSERT INTO assessment.approval(
    program_id,curriculum_version,objective_id,item_id,revision,locale,rationale
) VALUES (
    'question-authoring','1','question-objective','cli-question',1,'en-US',
    'Approved CLI fixture'
);

SET LOCAL ROLE question_browser_test;
DO $test$
DECLARE
    token text := repeat('91',32);
    peer_token text := repeat('92',32);
    other_tenant_token text := repeat('93',32);
    expired_token text := repeat('94',32);
    revoked_token text := repeat('95',32);
    program_uuid uuid := current_setting('test.question_program_uuid')::uuid;
    missing_uuid uuid := '83000000-0000-0000-0000-000000000099';
    material jsonb := '{
      "stem":"What is exact evaluation?",
      "options":[{"id":"a","text":"One key"},{"id":"b","text":"Many keys"}],
      "references":["https://example.test/exact"],
      "correct_option_id":"a",
      "correct_feedback":"Exactly one key is correct.",
      "incorrect_feedback":"Choose the single exact key."
    }';
    stored record;
    first_uuid uuid;
BEGIN
    SELECT * INTO STRICT stored FROM assessment.author_store_question(
        'short',program_uuid,'1','question-objective','web-question',1,'en-US',material
    );
    ASSERT stored.status='unauthenticated' AND stored.item_uuid IS NULL;
    SELECT * INTO STRICT stored FROM assessment.author_store_question(
        peer_token,program_uuid,'1','question-objective','web-question',1,'en-US',material
    );
    ASSERT stored.status='forbidden' AND stored.item_uuid IS NULL;
    SELECT * INTO STRICT stored FROM assessment.author_store_question(
        other_tenant_token,program_uuid,'1','question-objective','web-question',1,'en-US',material
    );
    ASSERT stored.status='forbidden' AND stored.item_uuid IS NULL;
    SELECT * INTO STRICT stored FROM assessment.author_store_question(
        expired_token,program_uuid,'1','question-objective','web-question',1,'en-US',material
    );
    ASSERT stored.status='unauthenticated' AND stored.item_uuid IS NULL;
    SELECT * INTO STRICT stored FROM assessment.author_store_question(
        revoked_token,program_uuid,'1','question-objective','web-question',1,'en-US',material
    );
    ASSERT stored.status='unauthenticated' AND stored.item_uuid IS NULL;
    SELECT * INTO STRICT stored FROM assessment.author_store_question(
        token,missing_uuid,'1','question-objective','web-question',1,'en-US',material
    );
    ASSERT stored.status='not_found' AND stored.item_uuid IS NULL;
    SELECT * INTO STRICT stored FROM assessment.author_store_question(
        token,program_uuid,'1','question-objective','web-question',1,'en-US',
        material||'{"extra":false}'::jsonb
    );
    ASSERT stored.status='invalid' AND stored.item_uuid IS NULL;

    SELECT * INTO STRICT stored FROM assessment.author_store_question(
        token,program_uuid,'1','question-objective','web-question',1,'en-US',material
    );
    ASSERT stored.status='created' AND stored.item_uuid IS NOT NULL;
    first_uuid := stored.item_uuid;
    SELECT * INTO STRICT stored FROM assessment.author_store_question(
        token,program_uuid,'1','question-objective','web-question',1,'en-US',material
    );
    ASSERT stored.status='replayed' AND stored.item_uuid=first_uuid;
    SELECT * INTO STRICT stored FROM assessment.author_store_question(
        token,program_uuid,'1','question-objective','web-question',1,'en-US',
        jsonb_set(material,'{stem}','"Changed stem"')
    );
    ASSERT stored.status='conflict' AND stored.item_uuid IS NULL;
    PERFORM set_config('test.web_question_uuid',first_uuid::text,true);
END
$test$;
RESET ROLE;

SET LOCAL ROLE question_browser_test;
DO $test$
DECLARE
    token text := repeat('91',32);
    peer_token text := repeat('92',32);
    program_uuid uuid := current_setting('test.question_program_uuid')::uuid;
    question_uuid uuid := current_setting('test.web_question_uuid')::uuid;
    question record;
BEGIN
    ASSERT (SELECT count(*) FROM assessment.author_questions(token,program_uuid))=3;
    ASSERT (SELECT approved FROM assessment.author_questions(token,program_uuid)
            WHERE item_id='cli-question');
    ASSERT NOT (SELECT approved FROM assessment.author_questions(token,program_uuid)
                WHERE item_id='web-question');
    SELECT * INTO STRICT question
    FROM assessment.author_question(token,program_uuid,question_uuid);
    ASSERT question.item_id='web-question'
       AND question.stem='What is exact evaluation?'
       AND question.material='{ 
         "stem":"What is exact evaluation?",
         "options":[{"id":"a","text":"One key"},{"id":"b","text":"Many keys"}],
         "references":["https://example.test/exact"],
         "correct_option_id":"a",
         "correct_feedback":"Exactly one key is correct.",
         "incorrect_feedback":"Choose the single exact key."
       }'::jsonb;
    ASSERT NOT EXISTS(
        SELECT FROM assessment.author_question(token,
            current_setting('test.question_other_uuid')::uuid,question_uuid)
    );
    BEGIN
        PERFORM assessment.author_questions(peer_token,program_uuid);
        RAISE EXCEPTION 'unprivileged question list accepted';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    BEGIN
        PERFORM assessment.author_question('short',program_uuid,question_uuid);
        RAISE EXCEPTION 'unauthenticated private question read accepted';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
END
$test$;
RESET ROLE;

-- Expiry after the prompt insert must roll back prompt, key, and browser audit.
CREATE FUNCTION pg_temp.expire_question_author_session()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog AS $function$
BEGIN
    IF NEW.item_id='expiry-question' THEN
        UPDATE identity.session SET expires_at=clock_timestamp()-interval '1 second'
        WHERE token_hash=public.digest(repeat('91',32),'sha256');
    END IF;
    RETURN NEW;
END
$function$;
CREATE TRIGGER zz_expire_question_author_session
BEFORE INSERT ON assessment.item_version
FOR EACH ROW EXECUTE FUNCTION pg_temp.expire_question_author_session();

SET LOCAL ROLE question_browser_test;
DO $test$
DECLARE
    material jsonb := '{
      "stem":"Will this roll back?",
      "options":[{"id":"yes","text":"Yes"},{"id":"no","text":"No"}],
      "references":["https://example.test/expiry"],
      "correct_option_id":"yes",
      "correct_feedback":"Yes.",
      "incorrect_feedback":"It must roll back."
    }';
    stored record;
BEGIN
    SELECT * INTO STRICT stored FROM assessment.author_store_question(
        repeat('91',32),current_setting('test.question_program_uuid')::uuid,
        '1','question-objective','expiry-question',1,'en-US',material
    );
    ASSERT stored.status='unauthenticated' AND stored.item_uuid IS NULL;
    ASSERT NOT EXISTS(
        SELECT FROM assessment.author_questions(
            repeat('91',32),current_setting('test.question_program_uuid')::uuid
        ) WHERE item_id='expiry-question'
    );
END
$test$;
RESET ROLE;
DROP TRIGGER zz_expire_question_author_session ON assessment.item_version;

DO $test$
DECLARE
    event record;
    material jsonb;
BEGIN
    ASSERT (SELECT count(*) FROM assessment.browser_question_author_event)=1;
    SELECT * INTO STRICT event FROM assessment.browser_question_author_event;
    ASSERT event.item_uuid=current_setting('test.web_question_uuid')::uuid
       AND event.actor_tenant_id='81000000-0000-0000-0000-000000000001'
       AND event.actor_user_id='82000000-0000-0000-0000-000000000001';
    SELECT assessment.private_question_material(event.item_uuid) INTO STRICT material;
    ASSERT material->>'correct_option_id'='a'
       AND material->>'correct_feedback'='Exactly one key is correct.';
    ASSERT NOT EXISTS(
        SELECT FROM assessment.item_version WHERE item_id='expiry-question'
    );
    ASSERT NOT EXISTS(
        SELECT FROM assessment.item_key WHERE item_id='expiry-question'
    );
    BEGIN
        UPDATE assessment.browser_question_author_event
        SET actor_user_id=gen_random_uuid();
        RAISE EXCEPTION 'question author event update accepted';
    EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;
    END;
    BEGIN
        DELETE FROM assessment.browser_question_author_event;
        RAISE EXCEPTION 'question author event deletion accepted';
    EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;
    END;
END
$test$;

-- The browser list remains deterministic and bounded under a larger catalog.
INSERT INTO assessment.item_version(
    program_id,curriculum_version,objective_id,item_id,revision,locale,
    stem,options,policy,authoritative_references
)
SELECT 'question-other','1','question-objective',
       format('bulk-%s',to_char(number,'FM000')),1,'en-US',
       format('Bulk question %s',number),
       '[{"id":"a","text":"A"},{"id":"b","text":"B"}]'::jsonb,
       'single-choice-exact/1',ARRAY['https://example.test/bulk']
FROM generate_series(1,105) number;
INSERT INTO assessment.item_key(
    program_id,curriculum_version,objective_id,item_id,revision,locale,
    correct_option_id,correct_feedback,incorrect_feedback
)
SELECT item.program_id,item.curriculum_version,item.objective_id,item.item_id,
       item.revision,item.locale,'a','Correct.','Try again.'
FROM assessment.item_version item
WHERE item.program_id='question-other' AND item.item_id LIKE 'bulk-%';

SET LOCAL ROLE question_browser_test;
DO $test$
BEGIN
    ASSERT (SELECT count(*) FROM assessment.author_questions(
        repeat('91',32),current_setting('test.question_other_uuid')::uuid
    ))=100;
    ASSERT (SELECT item_id FROM assessment.author_questions(
        repeat('91',32),current_setting('test.question_other_uuid')::uuid
    ) LIMIT 1)='bulk-001';
    ASSERT NOT EXISTS(
        SELECT FROM assessment.author_questions(
            repeat('91',32),current_setting('test.question_other_uuid')::uuid
        ) WHERE item_id>'bulk-100'
    );
END
$test$;
RESET ROLE;

DO $test$
BEGIN
    ASSERT NOT has_table_privilege('question_cli_test','catalog.program','SELECT');
    ASSERT NOT has_function_privilege('question_cli_test',
        'assessment.private_question_material(uuid)','EXECUTE');
    ASSERT NOT has_table_privilege('question_browser_test','assessment.item_version','SELECT');
    ASSERT NOT has_table_privilege('question_browser_test','assessment.item_key','SELECT');
    ASSERT NOT has_table_privilege('question_browser_test',
        'assessment.browser_question_author_event','SELECT');
    ASSERT NOT has_function_privilege('question_browser_test',
        'assessment.store_practice_draft(text,text,text,text,integer,text,jsonb)','EXECUTE');
    ASSERT NOT has_function_privilege('question_browser_test',
        'assessment.private_question_material(uuid)','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'assessment.store_practice_draft(text,text,text,text,integer,text,jsonb)','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'assessment.author_questions(text,uuid)','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'assessment.author_question(text,uuid,uuid)','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'assessment.author_store_question(text,uuid,text,text,text,integer,text,jsonb)','EXECUTE');
    ASSERT NOT EXISTS(
        SELECT FROM information_schema.columns
        WHERE table_schema='assessment'
          AND table_name IN ('approved_prompt','my_prompt','my_result')
          AND column_name IN ('correct_option_id','correct_feedback','incorrect_feedback')
    );
END
$test$;

ROLLBACK;
