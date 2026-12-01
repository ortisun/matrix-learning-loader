\set ON_ERROR_STOP on
BEGIN;

CREATE ROLE catalog_browser_test NOLOGIN;
GRANT USAGE ON SCHEMA catalog TO catalog_browser_test;
GRANT SELECT ON catalog.public_program TO catalog_browser_test;
GRANT EXECUTE ON FUNCTION catalog.can_manage_programs(text),
    catalog.admin_programs(text,text,integer),
    catalog.admin_create_program(text,text,text)
TO catalog_browser_test;

INSERT INTO catalog.program(program_id,name,listed) VALUES
    ('Z-legacy','Uppercase legacy program',true),
    ('alpha','Alpha public program',true),
    ('beta','Beta draft program',false),
    ('ábaco','Accented legacy program',true);

DO $test$
DECLARE
    manager_tenant uuid := '41000000-0000-0000-0000-000000000001';
    manager_user uuid := '42000000-0000-0000-0000-000000000001';
    peer_user uuid := '42000000-0000-0000-0000-000000000002';
    other_tenant uuid := '41000000-0000-0000-0000-000000000002';
    expired_user uuid := '42000000-0000-0000-0000-000000000003';
    revoked_user uuid := '42000000-0000-0000-0000-000000000004';
    manager_token text := repeat('11',32);
    peer_token text := repeat('22',32);
    other_tenant_token text := repeat('33',32);
    expired_token text := repeat('44',32);
    revoked_token text := repeat('55',32);
    ordered_programs text[];
    audit record;
BEGIN
    INSERT INTO identity.membership(tenant_id,user_id) VALUES
        (manager_tenant,manager_user),
        (manager_tenant,peer_user),
        (other_tenant,manager_user),
        (manager_tenant,expired_user),
        (manager_tenant,revoked_user);
    INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at,revoked_at) VALUES
        (digest(manager_token,'sha256'),manager_tenant,manager_user,
            clock_timestamp()+interval '1 hour',NULL),
        (digest(peer_token,'sha256'),manager_tenant,peer_user,
            clock_timestamp()+interval '1 hour',NULL),
        (digest(other_tenant_token,'sha256'),other_tenant,manager_user,
            clock_timestamp()+interval '1 hour',NULL),
        (digest(expired_token,'sha256'),manager_tenant,expired_user,
            clock_timestamp()-interval '1 second',NULL),
        (digest(revoked_token,'sha256'),manager_tenant,revoked_user,
            clock_timestamp()+interval '1 hour',clock_timestamp());

    -- This is the complete manual platform grant: one exact membership tuple.
    INSERT INTO identity.platform_catalog_manager(tenant_id,user_id) VALUES
        (manager_tenant,manager_user),
        (manager_tenant,expired_user),
        (manager_tenant,revoked_user);

    ASSERT catalog.can_manage_programs(manager_token);
    ASSERT NOT catalog.can_manage_programs(peer_token);
    ASSERT NOT catalog.can_manage_programs(other_tenant_token);
    ASSERT NOT catalog.can_manage_programs(expired_token);
    ASSERT NOT catalog.can_manage_programs(revoked_token);
    ASSERT NOT catalog.can_manage_programs(repeat('9',64));
    ASSERT NOT catalog.can_manage_programs('short');
    ASSERT NOT catalog.can_manage_programs(NULL);

    SELECT array_agg(program_id ORDER BY position) INTO ordered_programs
    FROM catalog.admin_programs(manager_token,NULL,3) WITH ORDINALITY
         AS page(program_id,name,listed,public_id,position);
    ASSERT ordered_programs=ARRAY['Z-legacy','alpha','beta'];
    ASSERT (SELECT program_id FROM catalog.admin_programs(manager_token,'alpha',1))='beta';
    ASSERT (SELECT count(*) FROM catalog.admin_programs(manager_token,NULL,100))=4;
    BEGIN
        PERFORM catalog.admin_programs(manager_token,NULL,0);
        RAISE EXCEPTION 'zero page limit accepted';
    EXCEPTION WHEN invalid_parameter_value THEN NULL;
    END;
    BEGIN
        PERFORM catalog.admin_programs(manager_token,NULL,101);
        RAISE EXCEPTION 'oversized page limit accepted';
    EXCEPTION WHEN invalid_parameter_value THEN NULL;
    END;
    BEGIN
        PERFORM catalog.admin_programs(peer_token,NULL,0);
        RAISE EXCEPTION 'unauthorized listing accepted';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    BEGIN
        PERFORM catalog.admin_programs(expired_token,NULL,10);
        RAISE EXCEPTION 'expired listing accepted';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    BEGIN
        PERFORM catalog.admin_programs(revoked_token,NULL,10);
        RAISE EXCEPTION 'revoked listing accepted';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;

    ASSERT catalog.admin_create_program('short','course-one','Course One')='unauthenticated';
    ASSERT catalog.admin_create_program(repeat('9',64),'course-one','Course One')='unauthenticated';
    ASSERT catalog.admin_create_program(expired_token,'course-one','Course One')='unauthenticated';
    ASSERT catalog.admin_create_program(revoked_token,'course-one','Course One')='unauthenticated';
    ASSERT catalog.admin_create_program(peer_token,'course-one','Course One')='forbidden';
    ASSERT catalog.admin_create_program(other_tenant_token,'course-one','Course One')='forbidden';
    ASSERT catalog.admin_create_program(manager_token,'ab','Course One')='invalid';
    ASSERT catalog.admin_create_program(manager_token,'Course-One','Course One')='invalid';
    ASSERT catalog.admin_create_program(manager_token,'course--one','Course One')='invalid';
    ASSERT catalog.admin_create_program(manager_token,'course_one','Course One')='invalid';
    ASSERT catalog.admin_create_program(manager_token,'course-one','   ')='invalid';
    ASSERT catalog.admin_create_program(manager_token,'course-one',U&'\00A0\2003')='invalid';
    ASSERT catalog.admin_create_program(manager_token,'course-one',U&'Bad\2028Name')='invalid';
    ASSERT catalog.admin_create_program(manager_token,'course-one',E'Bad\nName')='invalid';
    ASSERT catalog.admin_create_program(manager_token,'course-one',repeat('x',121))='invalid';

    ASSERT catalog.admin_create_program(manager_token,'course-one','  Course One  ')='created';
    ASSERT (SELECT (name,listed) FROM catalog.program WHERE program_id='course-one')
        =ROW('Course One'::text,false);
    ASSERT NOT EXISTS(SELECT FROM catalog.public_program WHERE program_id='course-one');
    ASSERT catalog.admin_create_program(manager_token,'course-one','Course One')='replayed';
    ASSERT catalog.admin_create_program(manager_token,'course-one',' Course One ')='replayed';
    ASSERT catalog.admin_create_program(manager_token,'course-one',U&'\00A0Course One\2003')='replayed';
    ASSERT catalog.admin_create_program(manager_token,'course-one','Changed Name')='conflict';

    SELECT * INTO STRICT audit FROM catalog.program_creation_audit
    WHERE program_id='course-one';
    ASSERT audit.program_name='Course One';
    ASSERT (audit.actor_tenant_id,audit.actor_user_id)=(manager_tenant,manager_user);
    ASSERT (SELECT count(*) FROM catalog.program_creation_audit
            WHERE program_id='course-one')=1;
    BEGIN
        UPDATE catalog.program_creation_audit SET program_name='tampered'
        WHERE program_id='course-one';
        RAISE EXCEPTION 'audit update accepted';
    EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;
    END;
    BEGIN
        DELETE FROM catalog.program_creation_audit WHERE program_id='course-one';
        RAISE EXCEPTION 'audit deletion accepted';
    EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;
    END;

    UPDATE catalog.program SET listed=true WHERE program_id='course-one';
    ASSERT (SELECT (name,public_id IS NOT NULL) FROM catalog.public_program
            WHERE program_id='course-one')=ROW('Course One'::text,true);
    ASSERT catalog.admin_create_program(manager_token,'course-one','Course One')='replayed';
    ASSERT (SELECT count(*) FROM catalog.program_creation_audit
            WHERE program_id='course-one')=1;
END
$test$;

DO $test$
BEGIN
    ASSERT NOT has_table_privilege('catalog_browser_test','catalog.program','SELECT');
    ASSERT NOT has_table_privilege('catalog_browser_test',
        'identity.platform_catalog_manager','SELECT');
    ASSERT NOT has_table_privilege('catalog_browser_test',
        'catalog.program_creation_audit','SELECT');
    ASSERT has_table_privilege('catalog_browser_test','catalog.public_program','SELECT');
    ASSERT NOT has_table_privilege('public','catalog.public_program','SELECT');
    ASSERT NOT has_function_privilege('public',
        'catalog.can_manage_programs(text)','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'catalog.admin_programs(text,text,integer)','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'catalog.admin_create_program(text,text,text)','EXECUTE');
    ASSERT (SELECT count(*) FROM catalog.public_program)=4;
    ASSERT NOT EXISTS(SELECT FROM catalog.public_program WHERE program_id='beta');
END
$test$;

SET LOCAL ROLE catalog_browser_test;
DO $test$
DECLARE manager_token text := repeat('11',32);
BEGIN
    ASSERT catalog.can_manage_programs(manager_token);
    ASSERT (SELECT count(*) FROM catalog.admin_programs(manager_token,NULL,100))=5;
    ASSERT (SELECT count(*) FROM catalog.public_program)=4;
    BEGIN
        PERFORM count(*) FROM catalog.program;
        RAISE EXCEPTION 'browser role read raw catalog';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    BEGIN
        PERFORM count(*) FROM identity.platform_catalog_manager;
        RAISE EXCEPTION 'browser role read manager grants';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    BEGIN
        PERFORM count(*) FROM catalog.program_creation_audit;
        RAISE EXCEPTION 'browser role read audit events';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
END
$test$;
RESET ROLE;

-- Account deletion removes the capability and sessions but retains the minimal
-- immutable audit attribution snapshot without a session correlator.
DELETE FROM identity.membership
WHERE tenant_id='41000000-0000-0000-0000-000000000001'
  AND user_id='42000000-0000-0000-0000-000000000001';
DO $test$
BEGIN
    ASSERT NOT EXISTS(
        SELECT FROM identity.platform_catalog_manager
        WHERE tenant_id='41000000-0000-0000-0000-000000000001'
          AND user_id='42000000-0000-0000-0000-000000000001'
    );
    ASSERT NOT EXISTS(
        SELECT FROM identity.session
        WHERE tenant_id='41000000-0000-0000-0000-000000000001'
          AND user_id='42000000-0000-0000-0000-000000000001'
    );
    ASSERT EXISTS(
        SELECT FROM catalog.program_creation_audit
        WHERE program_id='course-one'
          AND actor_tenant_id='41000000-0000-0000-0000-000000000001'
          AND actor_user_id='42000000-0000-0000-0000-000000000001'
    );
END
$test$;

ROLLBACK;
