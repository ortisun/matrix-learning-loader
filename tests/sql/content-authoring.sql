\set ON_ERROR_STOP on
BEGIN;

CREATE ROLE content_cli_test NOLOGIN;
GRANT USAGE ON SCHEMA curriculum,content TO content_cli_test;
GRANT SELECT,INSERT ON curriculum.inventory TO content_cli_test;
GRANT SELECT ON curriculum.objective TO content_cli_test;
GRANT SELECT,INSERT ON content.lesson TO content_cli_test;
GRANT EXECUTE ON FUNCTION curriculum.store_inventory(text,text,jsonb),
    content.store_lesson_draft(text,text,text,text,integer,text,text,text,text[])
TO content_cli_test;

CREATE ROLE content_browser_test NOLOGIN;
GRANT USAGE ON SCHEMA catalog,curriculum,content TO content_browser_test;
GRANT EXECUTE ON FUNCTION catalog.author_program(text,uuid),
    curriculum.author_curricula(text,uuid),
    curriculum.author_objectives(text,uuid,text),
    content.author_lessons(text,uuid),
    content.author_lesson(text,uuid,uuid),
    curriculum.author_store_inventory(text,uuid,text,jsonb),
    content.author_store_lesson(text,uuid,text,text,text,integer,text,text,text,text[])
TO content_browser_test;

INSERT INTO catalog.program(program_id,name,listed)
VALUES('authoring','Authoring fixture',false),('authoring-other','Other fixture',false);
INSERT INTO catalog.program(program_id,name,listed)
VALUES(' '||repeat('p',198)||' ','Long padded CLI fixture',false);
SELECT set_config('test.program_uuid',public_id::text,true)
FROM catalog.program WHERE program_id='authoring';

DO $test$
DECLARE
    manager_tenant uuid := '61000000-0000-0000-0000-000000000001';
    manager_user uuid := '62000000-0000-0000-0000-000000000001';
    peer_user uuid := '62000000-0000-0000-0000-000000000002';
    other_tenant uuid := '61000000-0000-0000-0000-000000000002';
    expired_user uuid := '62000000-0000-0000-0000-000000000003';
    revoked_user uuid := '62000000-0000-0000-0000-000000000004';
BEGIN
    INSERT INTO identity.membership(tenant_id,user_id) VALUES
        (manager_tenant,manager_user),(manager_tenant,peer_user),
        (other_tenant,manager_user),(manager_tenant,expired_user),
        (manager_tenant,revoked_user);
    INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at,revoked_at) VALUES
        (digest(repeat('71',32),'sha256'),manager_tenant,manager_user,clock_timestamp()+interval '1 hour',NULL),
        (digest(repeat('72',32),'sha256'),manager_tenant,peer_user,clock_timestamp()+interval '1 hour',NULL),
        (digest(repeat('73',32),'sha256'),other_tenant,manager_user,clock_timestamp()+interval '1 hour',NULL),
        (digest(repeat('74',32),'sha256'),manager_tenant,expired_user,clock_timestamp()-interval '1 second',NULL),
        (digest(repeat('75',32),'sha256'),manager_tenant,revoked_user,clock_timestamp()+interval '1 hour',clock_timestamp());
    INSERT INTO identity.platform_catalog_manager(tenant_id,user_id) VALUES
        (manager_tenant,manager_user),(manager_tenant,expired_user),(manager_tenant,revoked_user);
END
$test$;

SET LOCAL ROLE content_cli_test;
DO $test$
DECLARE
    inventory jsonb := '{
        "program":"authoring","version":"cli-v1",
        "domains":[{"id":"cli-domain","objectives":[
            {"id":"cli-objective","competency":"CLI objective"}
        ]}]
    }';
    changed jsonb := '{
        "program":"authoring","version":"cli-v1",
        "domains":[{"id":"cli-domain","objectives":[
            {"id":"cli-objective","competency":"Changed objective"}
        ]}]
    }';
    stored record;
    first_edition uuid;
    padded_program text := ' '||repeat('p',198)||' ';
    padded_version text := ' '||repeat('v',198)||' ';
    padded_objective text := ' '||repeat('o',198)||' ';
    padded_lesson text := ' '||repeat('l',198)||' ';
    padded_inventory jsonb;
BEGIN
    ASSERT curriculum.store_inventory('authoring','cli-v1',inventory)='created';
    ASSERT curriculum.store_inventory('authoring','cli-v1',inventory)='replayed';
    ASSERT curriculum.store_inventory('authoring','cli-v1',changed)='conflict';
    ASSERT curriculum.store_inventory(
        'authoring','bad-v1','{"program":"authoring","version":"bad-v1","domains":{}}'
    )='invalid';
    ASSERT curriculum.store_inventory(
        'missing','1','{"program":"missing","version":"1","domains":[]}'
    )='invalid';

    SELECT * INTO STRICT stored FROM content.store_lesson_draft(
        'authoring','cli-v1','cli-objective','cli-lesson',1,'en-US',
        'CLI lesson','CLI body',ARRAY['https://example.test/cli']
    );
    ASSERT stored.status='created' AND stored.edition_id IS NOT NULL;
    first_edition := stored.edition_id;
    SELECT * INTO STRICT stored FROM content.store_lesson_draft(
        'authoring','cli-v1','cli-objective','cli-lesson',1,'en-US',
        'CLI lesson','CLI body',ARRAY['https://example.test/cli']
    );
    ASSERT stored.status='replayed' AND stored.edition_id=first_edition;
    SELECT * INTO STRICT stored FROM content.store_lesson_draft(
        'authoring','cli-v1','cli-objective','cli-lesson',1,'en-US',
        'Changed title','CLI body',ARRAY['https://example.test/cli']
    );
    ASSERT stored.status='conflict' AND stored.edition_id IS NULL;
    SELECT * INTO STRICT stored FROM content.store_lesson_draft(
        'authoring','cli-v1','missing','invalid-lesson',1,'en-US',
        'Invalid','Invalid',ARRAY['https://example.test/invalid']
    );
    ASSERT stored.status='invalid' AND stored.edition_id IS NULL;

    padded_inventory := jsonb_build_object(
        'program',padded_program,'version',padded_version,
        'domains',jsonb_build_array(jsonb_build_object(
            'id',' padded-domain ',
            'objectives',jsonb_build_array(jsonb_build_object(
                'id',padded_objective,'competency','Padded compatibility'
            ))
        ))
    );
    ASSERT curriculum.store_inventory(
        padded_program,padded_version,padded_inventory
    )='created';
    SELECT * INTO STRICT stored FROM content.store_lesson_draft(
        padded_program,padded_version,padded_objective,padded_lesson,1,'en-US',
        'Padded lesson','Padded body',
        ARRAY['https://example.test/'||repeat('x',3000)]
    );
    ASSERT stored.status='created' AND stored.edition_id IS NOT NULL;

    SELECT * INTO STRICT stored FROM content.store_lesson_draft(
        'authoring','cli-v1','cli-objective','null-locale',1,NULL,
        'Invalid locale','Invalid locale body',ARRAY['https://example.test/invalid']
    );
    ASSERT stored.status='invalid' AND stored.edition_id IS NULL;

    -- Existing restricted direct grants remain usable; no catalog read is needed.
    INSERT INTO curriculum.inventory(program_id,version,document) VALUES(
        'authoring','direct-v1',
        '{"program":"authoring","version":"direct-v1","domains":[{"id":"direct-domain","objectives":[{"id":"direct-objective","competency":"Direct objective"}]}]}'
    );
    INSERT INTO content.lesson(
        program_id,curriculum_version,objective_id,lesson_id,revision,locale,
        title,body,source_urls
    ) VALUES(
        'authoring','direct-v1','direct-objective','direct-lesson',1,'pt-BR',
        'Direto','Corpo direto',ARRAY['https://example.test/direct']
    );
END
$test$;
RESET ROLE;

DO $test$
BEGIN
    BEGIN
        INSERT INTO curriculum.inventory(program_id,version,document) VALUES(
            'authoring','malformed-v1',
            '{"program":"authoring","version":"malformed-v1","domains":{}}'
        );
        RAISE EXCEPTION 'malformed inventory inserted directly';
    EXCEPTION WHEN check_violation THEN NULL;
    END;
END
$test$;

SET LOCAL ROLE content_browser_test;
DO $test$
DECLARE
    token text := repeat('71',32);
    peer_token text := repeat('72',32);
    other_tenant_token text := repeat('73',32);
    expired_token text := repeat('74',32);
    revoked_token text := repeat('75',32);
    program_uuid uuid := current_setting('test.program_uuid')::uuid;
    missing_uuid uuid := '63000000-0000-0000-0000-000000000099';
    inventory jsonb;
    changed jsonb;
    stored record;
    first_edition uuid;
BEGIN
    SELECT jsonb_build_object(
        'program','authoring','version','web-v1','domains',jsonb_build_array(
            jsonb_build_object(
                'id','web-domain','objectives',
                (SELECT jsonb_agg(jsonb_build_object(
                    'id',format('web-%s',to_char(number,'FM00')),
                    'competency',format('Web objective %s',number)
                ) ORDER BY number) FROM generate_series(1,32) number)
            )
        )
    ) INTO inventory;
    changed := jsonb_set(inventory,'{domains,0,objectives,0,competency}','"Changed"');

    ASSERT curriculum.author_store_inventory('short',program_uuid,'web-v1',inventory)
        ='unauthenticated';
    ASSERT curriculum.author_store_inventory(peer_token,program_uuid,'web-v1',inventory)
        ='forbidden';
    ASSERT curriculum.author_store_inventory(other_tenant_token,program_uuid,'web-v1',inventory)
        ='forbidden';
    ASSERT curriculum.author_store_inventory(expired_token,program_uuid,'web-v1',inventory)
        ='unauthenticated';
    ASSERT curriculum.author_store_inventory(revoked_token,program_uuid,'web-v1',inventory)
        ='unauthenticated';
    ASSERT curriculum.author_store_inventory(token,missing_uuid,'web-v1',inventory)
        ='not_found';
    ASSERT curriculum.author_store_inventory(
        token,program_uuid,'invalid-v1',
        '{"program":"authoring","version":"invalid-v1","domains":{}}'
    )='invalid';
    ASSERT curriculum.author_store_inventory(token,program_uuid,'web-v1',inventory)='created';
    ASSERT curriculum.author_store_inventory(token,program_uuid,'web-v1',inventory)='replayed';
    ASSERT curriculum.author_store_inventory(token,program_uuid,'web-v1',changed)='conflict';

    SELECT * INTO STRICT stored FROM content.author_store_lesson(
        peer_token,program_uuid,'web-v1','web-01','web-lesson',1,'en-US',
        'Web lesson','Web body',ARRAY['https://example.test/web']
    );
    ASSERT stored.status='forbidden' AND stored.edition_id IS NULL;
    SELECT * INTO STRICT stored FROM content.author_store_lesson(
        token,missing_uuid,'web-v1','web-01','web-lesson',1,'en-US',
        'Web lesson','Web body',ARRAY['https://example.test/web']
    );
    ASSERT stored.status='not_found' AND stored.edition_id IS NULL;
    SELECT * INTO STRICT stored FROM content.author_store_lesson(
        token,program_uuid,'web-v1','missing','web-lesson',1,'en-US',
        'Web lesson','Web body',ARRAY['https://example.test/web']
    );
    ASSERT stored.status='invalid' AND stored.edition_id IS NULL;
    SELECT * INTO STRICT stored FROM content.author_store_lesson(
        token,program_uuid,'web-v1','web-01','web-lesson',1,'en-US',
        'Web lesson','Web body',ARRAY['https://example.test/web']
    );
    ASSERT stored.status='created' AND stored.edition_id IS NOT NULL;
    first_edition := stored.edition_id;
    SELECT * INTO STRICT stored FROM content.author_store_lesson(
        token,program_uuid,'web-v1','web-01','web-lesson',1,'en-US',
        'Web lesson','Web body',ARRAY['https://example.test/web']
    );
    ASSERT stored.status='replayed' AND stored.edition_id=first_edition;
    SELECT * INTO STRICT stored FROM content.author_store_lesson(
        token,program_uuid,'web-v1','web-01','web-lesson',1,'en-US',
        'Changed title','Web body',ARRAY['https://example.test/web']
    );
    ASSERT stored.status='conflict' AND stored.edition_id IS NULL;
END
$test$;
RESET ROLE;

INSERT INTO content.approval(
    program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale
) VALUES('authoring','cli-v1','cli-lesson','en-US',1,'authoring-reviewer','Fixture approval');

SET LOCAL ROLE content_browser_test;
DO $test$
DECLARE
    token text := repeat('71',32);
    peer_token text := repeat('72',32);
    program_uuid uuid := current_setting('test.program_uuid')::uuid;
    web_edition uuid;
    lesson record;
BEGIN
    ASSERT (SELECT program_id FROM catalog.author_program(token,program_uuid))='authoring';
    ASSERT (SELECT count(*) FROM curriculum.author_curricula(token,program_uuid))=3;
    ASSERT (SELECT objective_count FROM curriculum.author_curricula(token,program_uuid)
            WHERE version='web-v1')=32;
    ASSERT (SELECT count(*) FROM curriculum.author_objectives(token,program_uuid,'web-v1'))=32;
    ASSERT (SELECT count(*) FROM content.author_lessons(token,program_uuid))=3;
    ASSERT (SELECT approved FROM content.author_lessons(token,program_uuid)
            WHERE lesson_id='cli-lesson');
    ASSERT NOT (SELECT approved FROM content.author_lessons(token,program_uuid)
                WHERE lesson_id='web-lesson');
    SELECT edition_id INTO STRICT web_edition
    FROM content.author_lessons(token,program_uuid) WHERE lesson_id='web-lesson';
    SELECT * INTO STRICT lesson FROM content.author_lesson(token,program_uuid,web_edition);
    ASSERT lesson.body='Web body'
       AND lesson.source_urls=ARRAY['https://example.test/web'];

    BEGIN
        PERFORM catalog.author_program(peer_token,program_uuid);
        RAISE EXCEPTION 'unauthorized program read accepted';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    BEGIN
        PERFORM content.author_lessons('short',program_uuid);
        RAISE EXCEPTION 'unauthenticated lesson read accepted';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
END
$test$;
RESET ROLE;

-- Force expiry after each shared insert but before its wrapper returns. The
-- wrapper's subtransaction must roll back both the draft and its audit event.
CREATE FUNCTION pg_temp.expire_author_session()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog AS $function$
BEGIN
    IF TG_TABLE_SCHEMA='curriculum' THEN
        IF NEW.version='expire-v1' THEN
            UPDATE identity.session SET expires_at=clock_timestamp()-interval '1 second'
            WHERE token_hash=public.digest(repeat('71',32),'sha256');
        END IF;
    ELSIF TG_TABLE_SCHEMA='content' THEN
        IF NEW.lesson_id='expire-lesson' THEN
            UPDATE identity.session SET expires_at=clock_timestamp()-interval '1 second'
            WHERE token_hash=public.digest(repeat('71',32),'sha256');
        END IF;
    END IF;
    RETURN NEW;
END
$function$;
CREATE TRIGGER zz_expire_author_session
BEFORE INSERT ON curriculum.inventory
FOR EACH ROW EXECUTE FUNCTION pg_temp.expire_author_session();
CREATE TRIGGER zz_expire_author_session
BEFORE INSERT ON content.lesson
FOR EACH ROW EXECUTE FUNCTION pg_temp.expire_author_session();

SET LOCAL ROLE content_browser_test;
DO $test$
DECLARE
    token text := repeat('71',32);
    program_uuid uuid := current_setting('test.program_uuid')::uuid;
    inventory jsonb := '{
        "program":"authoring","version":"expire-v1",
        "domains":[{"id":"expire-domain","objectives":[
            {"id":"expire-objective","competency":"Expire objective"}
        ]}]
    }';
    stored record;
BEGIN
    ASSERT curriculum.author_store_inventory(token,program_uuid,'expire-v1',inventory)
        ='unauthenticated';
    ASSERT NOT EXISTS(SELECT FROM curriculum.author_curricula(token,program_uuid)
                      WHERE version='expire-v1');
    -- The trigger-side expiry update was rolled back with the insert.
    ASSERT EXISTS(SELECT FROM catalog.author_program(token,program_uuid));

    SELECT * INTO STRICT stored FROM content.author_store_lesson(
        token,program_uuid,'web-v1','web-01','expire-lesson',1,'en-US',
        'Expire lesson','Expire body',ARRAY['https://example.test/expire']
    );
    ASSERT stored.status='unauthenticated' AND stored.edition_id IS NULL;
    ASSERT NOT EXISTS(SELECT FROM content.author_lessons(token,program_uuid)
                      WHERE lesson_id='expire-lesson');
END
$test$;
RESET ROLE;

DROP TRIGGER zz_expire_author_session ON curriculum.inventory;
DROP TRIGGER zz_expire_author_session ON content.lesson;

DO $test$
DECLARE event record;
BEGIN
    ASSERT (SELECT count(*) FROM content.authoring_event)=2;
    ASSERT (SELECT count(*) FROM content.authoring_event
            WHERE resource_kind='curriculum' AND program_id='authoring'
              AND curriculum_version='web-v1')=1;
    SELECT * INTO STRICT event FROM content.authoring_event WHERE resource_kind='lesson';
    ASSERT event.program_id='authoring' AND event.curriculum_version='web-v1'
       AND event.objective_id='web-01' AND event.lesson_id='web-lesson'
       AND event.revision=1 AND event.locale='en-US' AND event.edition_id IS NOT NULL
       AND event.actor_tenant_id='61000000-0000-0000-0000-000000000001'
       AND event.actor_user_id='62000000-0000-0000-0000-000000000001';
    ASSERT NOT EXISTS(SELECT FROM content.authoring_event
                      WHERE curriculum_version='expire-v1' OR lesson_id='expire-lesson');
    BEGIN
        UPDATE content.authoring_event SET program_id='tampered';
        RAISE EXCEPTION 'authoring audit update accepted';
    EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;
    END;
    BEGIN
        DELETE FROM content.authoring_event;
        RAISE EXCEPTION 'authoring audit deletion accepted';
    EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;
    END;
END
$test$;

DO $test$
BEGIN
    ASSERT NOT has_table_privilege('content_browser_test','curriculum.inventory','SELECT');
    ASSERT NOT has_table_privilege('content_browser_test','content.lesson','SELECT');
    ASSERT NOT has_table_privilege('content_browser_test','content.approval','SELECT');
    ASSERT NOT has_table_privilege('content_browser_test','content.authoring_event','SELECT');
    ASSERT NOT has_function_privilege('content_browser_test',
        'curriculum.store_inventory(text,text,jsonb)','EXECUTE');
    ASSERT NOT has_function_privilege('content_browser_test',
        'content.store_lesson_draft(text,text,text,text,integer,text,text,text,text[])','EXECUTE');
    ASSERT NOT has_table_privilege('content_cli_test','catalog.program','SELECT');
    ASSERT NOT has_table_privilege('content_cli_test','content.approval','INSERT');
    ASSERT NOT has_function_privilege('public',
        'curriculum.author_store_inventory(text,uuid,text,jsonb)','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'content.author_store_lesson(text,uuid,text,text,text,integer,text,text,text,text[])','EXECUTE');
END
$test$;

ROLLBACK;
