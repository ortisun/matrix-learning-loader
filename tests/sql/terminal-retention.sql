-- Self-contained disposable fixture: migrations through 0054, pgcrypto, and a
-- setup role permitted to create rolled-back fixture rows and roles. No runtime
-- or browser tokens are required; the terminal registrations below are synthetic.
BEGIN;
SET LOCAL TIME ZONE 'America/Sao_Paulo';

CREATE ROLE terminal_retention_broker_test;
CREATE ROLE terminal_retention_web_test;
GRANT USAGE ON SCHEMA simulation TO terminal_retention_broker_test,terminal_retention_web_test;
GRANT EXECUTE ON FUNCTION simulation.read_terminal_retention(bytea,uuid,uuid,uuid),
    simulation.release_terminal_lease(uuid,uuid,uuid),
    simulation.consume_terminal_ticket(bytea,text,uuid,uuid) TO terminal_retention_broker_test;
GRANT EXECUTE ON FUNCTION simulation.issue_terminal_ticket(text,uuid,bytea,text),
    simulation.submit_lab(uuid) TO terminal_retention_web_test;

DO $test$
<<fixture>>
DECLARE
    owner_tenant uuid:=gen_random_uuid();
    owner_learner uuid:=gen_random_uuid();
    foreign_tenant uuid:=gen_random_uuid();
    foreign_learner uuid:=gen_random_uuid();
    owner_token text:=encode(public.gen_random_bytes(32),'hex');
    second_token text:=encode(public.gen_random_bytes(32),'hex');
    owner_hash bytea:=public.digest(owner_token,'sha256');
    second_hash bytea:=public.digest(second_token,'sha256');
    foreign_hash bytea:=public.digest('terminal retention foreign session','sha256');
    foreign_same_learner_hash bytea:=public.digest('terminal retention same learner foreign tenant','sha256');
    owner_attempt uuid:=gen_random_uuid();
    foreign_attempt uuid:=gen_random_uuid();
    generation uuid:=gen_random_uuid();
    foreign_generation uuid:=gen_random_uuid();
    runtime_host uuid:=gen_random_uuid();
    old_connection uuid:=gen_random_uuid();
    new_connection uuid:=gen_random_uuid();
    second_connection uuid:=gen_random_uuid();
    first_ticket bytea:=public.digest('terminal retention consumed owner ticket','sha256');
    same_session_ticket bytea:=public.digest('terminal retention same session ticket','sha256');
    second_ticket bytea:=public.digest('terminal retention consumed second session ticket','sha256');
    unspent_ticket bytea:=public.digest('terminal retention unspent ticket','sha256');
    fresh_ticket bytea:=public.digest('terminal retention fresh owner ticket','sha256');
    fresh_second_ticket bytea:=public.digest('terminal retention fresh second ticket','sha256');
    origin text:='https://learning.example.test';
    specification jsonb:='{"id":"terminal-retention-fixture","version":1,"title":"Synthetic terminal retention"}';
    edition uuid;
    scenario uuid:=gen_random_uuid();
    fingerprint bytea;
    blueprint uuid:=gen_random_uuid();
    strict_attempt uuid:=gen_random_uuid();
    watermark timestamptz;
    first_context record;
    second_context record;
    response record;
BEGIN
    INSERT INTO identity.membership(tenant_id,user_id) VALUES
        (owner_tenant,owner_learner),(foreign_tenant,foreign_learner),
        (foreign_tenant,owner_learner);
    INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at) VALUES
        (owner_hash,owner_tenant,owner_learner,clock_timestamp()+interval '10 minutes'),
        (second_hash,owner_tenant,owner_learner,clock_timestamp()+interval '10 minutes'),
        (foreign_hash,foreign_tenant,foreign_learner,clock_timestamp()+interval '10 minutes'),
        (foreign_same_learner_hash,foreign_tenant,owner_learner,clock_timestamp()+interval '10 minutes');
    INSERT INTO catalog.program(program_id,name) VALUES('qa-terminal-retention','Synthetic terminal retention');
    INSERT INTO curriculum.inventory(program_id,version,document) VALUES(
        'qa-terminal-retention','1',
        '{"program":"qa-terminal-retention","version":"1","domains":[{"id":"test","objectives":[{"id":"retention","competency":"Retain only authorized session state"}]}]}'
    );
    INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,
        revision,locale,title,body,source_urls)
    VALUES('qa-terminal-retention','1','retention','retention',1,'en-US','Synthetic retention',
        'Synthetic fixture only',ARRAY['https://kubernetes.io/docs/'])
    RETURNING edition_id INTO edition;
    INSERT INTO simulation.scenario(id,program_id,curriculum_version,objective_id,specification,ttl_seconds)
    VALUES(scenario,'qa-terminal-retention','1','retention',specification,600);
    INSERT INTO simulation.attempt(id,tenant_id,learner_id,edition_id,scenario_id,specification,state,expires_at)
    VALUES(owner_attempt,owner_tenant,owner_learner,edition,scenario,specification,'ready',clock_timestamp()+interval '5 minutes'),
          (foreign_attempt,foreign_tenant,foreign_learner,edition,scenario,specification,'ready',clock_timestamp()+interval '5 minutes');
    fingerprint:=public.digest(specification::text,'sha256');
    INSERT INTO simulation.terminal_profile(scenario_fingerprint) VALUES(fingerprint);
    INSERT INTO simulation.terminal_runtime(attempt_id,generation,scenario_fingerprint,host_id,container_id) VALUES
        (owner_attempt,generation,fingerprint,runtime_host,repeat('7',64)),
        (foreign_attempt,foreign_generation,fingerprint,runtime_host,repeat('8',64));
    -- These tickets were consumed within their original validity period, which
    -- has since ended. Retention is bounded by live session/attempt authority.
    INSERT INTO simulation.terminal_ticket(hash,attempt_id,generation,session_hash,origin,issued_at,expires_at,consumed_at) VALUES
        (first_ticket,owner_attempt,generation,owner_hash,origin,clock_timestamp()-interval '2 minutes',clock_timestamp()-interval '1 minute',clock_timestamp()-interval '90 seconds'),
        (same_session_ticket,owner_attempt,generation,owner_hash,origin,clock_timestamp()-interval '2 minutes',clock_timestamp()-interval '1 minute',clock_timestamp()-interval '90 seconds'),
        (second_ticket,owner_attempt,generation,second_hash,origin,clock_timestamp()-interval '2 minutes',clock_timestamp()-interval '1 minute',clock_timestamp()-interval '90 seconds');
    INSERT INTO simulation.terminal_ticket(hash,attempt_id,generation,session_hash,origin,issued_at,expires_at)
    VALUES(unspent_ticket,owner_attempt,generation,owner_hash,origin,clock_timestamp(),clock_timestamp()+interval '30 seconds');
    INSERT INTO simulation.terminal_lease(attempt_id,generation,session_hash,connection_id,expires_at)
    VALUES(owner_attempt,generation,owner_hash,old_connection,clock_timestamp()+interval '9 seconds');
    SELECT gate.io_expires_at INTO watermark
    FROM simulation.admit_terminal_io(owner_attempt,old_connection,runtime_host) AS gate;
    ASSERT watermark IS NOT NULL;

    ASSERT NOT has_table_privilege('terminal_retention_broker_test','simulation.terminal_ticket','SELECT');
    ASSERT NOT has_table_privilege('terminal_retention_broker_test','simulation.terminal_lease','DELETE');
    ASSERT NOT has_table_privilege('terminal_retention_broker_test','identity.session','SELECT');
    ASSERT NOT has_column_privilege('terminal_retention_broker_test','simulation.attempt','terminal_io_until','UPDATE');
    ASSERT NOT has_function_privilege('terminal_retention_web_test','simulation.read_terminal_retention(bytea,uuid,uuid,uuid)','EXECUTE');
    ASSERT NOT has_function_privilege('terminal_retention_web_test','simulation.release_terminal_lease(uuid,uuid,uuid)','EXECUTE');
    SET LOCAL ROLE terminal_retention_web_test;
    BEGIN
        PERFORM simulation.read_terminal_retention(first_ticket,owner_attempt,generation,runtime_host);
        RAISE EXCEPTION 'web caller read retained terminal authority';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    BEGIN
        PERFORM simulation.release_terminal_lease(owner_attempt,old_connection,runtime_host);
        RAISE EXCEPTION 'web caller released a broker writer lease';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    RESET ROLE;

    SET LOCAL ROLE terminal_retention_broker_test;
    SELECT * INTO first_context FROM simulation.read_terminal_retention(first_ticket,owner_attempt,generation,runtime_host);
    SELECT * INTO second_context FROM simulation.read_terminal_retention(second_ticket,owner_attempt,generation,runtime_host);
    ASSERT first_context.session_scope ~ '^[0-9a-f]{64}$';
    ASSERT second_context.session_scope ~ '^[0-9a-f]{64}$';
    ASSERT first_context.session_scope<>second_context.session_scope;
    ASSERT first_context.retention_expires_at=first_context.authority_time+interval '30 seconds';
    ASSERT (SELECT retained.session_scope=first_context.session_scope
        FROM simulation.read_terminal_retention(same_session_ticket,owner_attempt,generation,runtime_host) AS retained);
    ASSERT NOT EXISTS(SELECT FROM simulation.read_terminal_retention(unspent_ticket,owner_attempt,generation,runtime_host));
    ASSERT NOT EXISTS(SELECT FROM simulation.read_terminal_retention(NULL,owner_attempt,generation,runtime_host));
    ASSERT NOT EXISTS(SELECT FROM simulation.read_terminal_retention('\x00'::bytea,owner_attempt,generation,runtime_host));
    ASSERT NOT EXISTS(SELECT FROM simulation.read_terminal_retention(first_ticket,foreign_attempt,generation,runtime_host));
    ASSERT NOT EXISTS(SELECT FROM simulation.read_terminal_retention(first_ticket,owner_attempt,foreign_generation,runtime_host));
    ASSERT NOT EXISTS(SELECT FROM simulation.read_terminal_retention(first_ticket,owner_attempt,generation,gen_random_uuid()));
    ASSERT NOT simulation.release_terminal_lease(owner_attempt,old_connection,gen_random_uuid());
    ASSERT NOT simulation.release_terminal_lease(foreign_attempt,old_connection,runtime_host);
    ASSERT NOT simulation.release_terminal_lease(owner_attempt,gen_random_uuid(),runtime_host);
    RESET ROLE;
    ASSERT first_context.session_scope<>encode(owner_hash,'hex');
    ASSERT first_context.session_scope=encode(public.digest(
        convert_to('matrix-terminal-retention/session-scope/v1:','UTF8')||owner_hash,'sha256'),'hex');
    ASSERT (SELECT terminal_io_until=watermark FROM simulation.attempt WHERE id=owner_attempt);
    ASSERT (SELECT connection_id=old_connection FROM simulation.terminal_lease WHERE attempt_id=owner_attempt);

    -- Original-session and registration checks cannot be replaced by same-user
    -- ownership of some other live session or runtime.
    UPDATE simulation.terminal_ticket SET session_hash=foreign_hash WHERE hash=first_ticket;
    SET LOCAL ROLE terminal_retention_broker_test;
    ASSERT NOT EXISTS(SELECT FROM simulation.read_terminal_retention(first_ticket,owner_attempt,generation,runtime_host));
    RESET ROLE;
    UPDATE simulation.terminal_ticket SET session_hash=foreign_same_learner_hash WHERE hash=first_ticket;
    SET LOCAL ROLE terminal_retention_broker_test;
    ASSERT NOT EXISTS(SELECT FROM simulation.read_terminal_retention(first_ticket,owner_attempt,generation,runtime_host));
    RESET ROLE;
    UPDATE simulation.terminal_ticket SET session_hash=owner_hash WHERE hash=first_ticket;
    UPDATE simulation.terminal_ticket SET generation=foreign_generation WHERE hash=first_ticket;
    SET LOCAL ROLE terminal_retention_broker_test;
    ASSERT NOT EXISTS(SELECT FROM simulation.read_terminal_retention(first_ticket,owner_attempt,foreign_generation,runtime_host));
    RESET ROLE;
    UPDATE simulation.terminal_ticket SET generation=fixture.generation WHERE hash=first_ticket;
    UPDATE simulation.attempt AS attempt SET specification=attempt.specification||'{"changed":true}'::jsonb
    WHERE attempt.id=owner_attempt;
    SET LOCAL ROLE terminal_retention_broker_test;
    ASSERT NOT EXISTS(SELECT FROM simulation.read_terminal_retention(first_ticket,owner_attempt,generation,runtime_host));
    RESET ROLE;
    UPDATE simulation.attempt SET specification=fixture.specification WHERE id=owner_attempt;

    UPDATE simulation.terminal_ticket SET revoked_at=clock_timestamp() WHERE hash=first_ticket;
    SET LOCAL ROLE terminal_retention_broker_test;
    ASSERT NOT EXISTS(SELECT FROM simulation.read_terminal_retention(first_ticket,owner_attempt,generation,runtime_host));
    RESET ROLE;
    UPDATE simulation.terminal_ticket SET revoked_at=NULL WHERE hash=first_ticket;
    UPDATE identity.session SET expires_at=clock_timestamp()-interval '1 second' WHERE token_hash=owner_hash;
    SET LOCAL ROLE terminal_retention_broker_test;
    ASSERT NOT EXISTS(SELECT FROM simulation.read_terminal_retention(first_ticket,owner_attempt,generation,runtime_host));
    ASSERT EXISTS(SELECT FROM simulation.read_terminal_retention(second_ticket,owner_attempt,generation,runtime_host));
    RESET ROLE;
    UPDATE identity.session SET expires_at=clock_timestamp()+interval '10 minutes' WHERE token_hash=owner_hash;
    UPDATE simulation.attempt SET expires_at=clock_timestamp()-interval '1 second' WHERE id=owner_attempt;
    SET LOCAL ROLE terminal_retention_broker_test;
    ASSERT NOT EXISTS(SELECT FROM simulation.read_terminal_retention(first_ticket,owner_attempt,generation,runtime_host));
    RESET ROLE;
    UPDATE simulation.attempt SET expires_at=clock_timestamp()+interval '5 minutes' WHERE id=owner_attempt;

    UPDATE simulation.terminal_lease SET expires_at=clock_timestamp()-interval '1 second' WHERE attempt_id=owner_attempt;
    SET LOCAL ROLE terminal_retention_broker_test;
    ASSERT NOT simulation.release_terminal_lease(owner_attempt,old_connection,runtime_host);
    ASSERT EXISTS(SELECT FROM simulation.read_terminal_retention(first_ticket,owner_attempt,generation,runtime_host));
    RESET ROLE;
    ASSERT EXISTS(SELECT FROM simulation.terminal_lease WHERE attempt_id=owner_attempt AND connection_id=old_connection);
    UPDATE simulation.terminal_lease SET expires_at=clock_timestamp()+interval '9 seconds' WHERE attempt_id=owner_attempt;

    SET LOCAL ROLE terminal_retention_web_test;
    ASSERT (SELECT status FROM simulation.issue_terminal_ticket(owner_token,owner_attempt,fresh_ticket,origin))='conflict';
    RESET ROLE;
    SET LOCAL ROLE terminal_retention_broker_test;
    ASSERT simulation.release_terminal_lease(owner_attempt,old_connection,runtime_host);
    ASSERT NOT simulation.release_terminal_lease(owner_attempt,old_connection,runtime_host);
    ASSERT EXISTS(SELECT FROM simulation.read_terminal_retention(first_ticket,owner_attempt,generation,runtime_host));
    RESET ROLE;
    ASSERT (SELECT terminal_io_until=watermark FROM simulation.attempt WHERE id=owner_attempt);
    SET LOCAL ROLE terminal_retention_web_test;
    ASSERT (SELECT status FROM simulation.issue_terminal_ticket(owner_token,owner_attempt,fresh_ticket,origin))='issued';
    RESET ROLE;
    SET LOCAL ROLE terminal_retention_broker_test;
    ASSERT EXISTS(SELECT FROM simulation.consume_terminal_ticket(fresh_ticket,origin,runtime_host,new_connection));
    ASSERT NOT simulation.release_terminal_lease(owner_attempt,old_connection,runtime_host);
    ASSERT (SELECT retained.session_scope=first_context.session_scope
        FROM simulation.read_terminal_retention(fresh_ticket,owner_attempt,generation,runtime_host) AS retained);
    RESET ROLE;
    ASSERT (SELECT connection_id=new_connection FROM simulation.terminal_lease WHERE attempt_id=owner_attempt);
    ASSERT (SELECT terminal_io_until=watermark FROM simulation.attempt WHERE id=owner_attempt);

    -- Revocation denies retention; exact cleanup can still reduce authority.
    UPDATE identity.session SET revoked_at=clock_timestamp() WHERE token_hash=owner_hash;
    SET LOCAL ROLE terminal_retention_broker_test;
    ASSERT NOT EXISTS(SELECT FROM simulation.read_terminal_retention(first_ticket,owner_attempt,generation,runtime_host));
    ASSERT EXISTS(SELECT FROM simulation.read_terminal_retention(second_ticket,owner_attempt,generation,runtime_host));
    ASSERT simulation.release_terminal_lease(owner_attempt,new_connection,runtime_host);
    RESET ROLE;
    UPDATE identity.session SET revoked_at=NULL WHERE token_hash=owner_hash;
    SET LOCAL ROLE terminal_retention_web_test;
    ASSERT (SELECT status FROM simulation.issue_terminal_ticket(second_token,owner_attempt,fresh_second_ticket,origin))='issued';
    RESET ROLE;
    SET LOCAL ROLE terminal_retention_broker_test;
    ASSERT EXISTS(SELECT FROM simulation.consume_terminal_ticket(fresh_second_ticket,origin,runtime_host,second_connection));
    ASSERT (SELECT retained.session_scope=second_context.session_scope
        FROM simulation.read_terminal_retention(fresh_second_ticket,owner_attempt,generation,runtime_host) AS retained);
    ASSERT NOT simulation.release_terminal_lease(owner_attempt,new_connection,runtime_host);
    RESET ROLE;

    UPDATE identity.session SET expires_at=clock_timestamp()+interval '10 seconds' WHERE token_hash=owner_hash;
    SELECT * INTO response FROM simulation.read_terminal_retention(first_ticket,owner_attempt,generation,runtime_host);
    ASSERT response.retention_expires_at=(SELECT expires_at FROM identity.session WHERE token_hash=owner_hash);
    UPDATE identity.session SET expires_at=clock_timestamp()+interval '10 minutes' WHERE token_hash=owner_hash;
    UPDATE simulation.attempt SET expires_at=clock_timestamp()+interval '7 seconds' WHERE id=owner_attempt;
    SELECT * INTO response FROM simulation.read_terminal_retention(second_ticket,owner_attempt,generation,runtime_host);
    ASSERT response.retention_expires_at=(SELECT expires_at FROM simulation.attempt WHERE id=owner_attempt);
    UPDATE simulation.attempt SET expires_at=clock_timestamp()+interval '5 minutes' WHERE id=owner_attempt;

    INSERT INTO examination.blueprint(id,program_id,curriculum_version,locale,title,duration_seconds,access_profile)
    VALUES(blueprint,'qa-terminal-retention','1','en-US','Synthetic strict retention guard',60,'strict-theory-closed-book/1');
    INSERT INTO examination.attempt(id,blueprint_id,tenant_id,learner_id,title,locale,duration_seconds,
        scoring_policy,started_at,deadline_at,access_profile)
    VALUES(strict_attempt,blueprint,foreign_tenant,owner_learner,'Synthetic strict retention guard','en-US',60,
        'fixed-single-choice-sum/1',clock_timestamp(),clock_timestamp()+interval '1 minute','strict-theory-closed-book/1');
    SET LOCAL ROLE terminal_retention_broker_test;
    ASSERT NOT EXISTS(SELECT FROM simulation.read_terminal_retention(first_ticket,owner_attempt,generation,runtime_host));
    ASSERT NOT EXISTS(SELECT FROM simulation.read_terminal_retention(second_ticket,owner_attempt,generation,runtime_host));
    ASSERT simulation.release_terminal_lease(owner_attempt,second_connection,runtime_host);
    RESET ROLE;
    DELETE FROM examination.attempt WHERE id=strict_attempt;

    PERFORM set_config('learning.tenant',owner_tenant::text,true);
    PERFORM set_config('learning.user',owner_learner::text,true);
    SET LOCAL ROLE terminal_retention_web_test;
    ASSERT simulation.submit_lab(owner_attempt);
    RESET ROLE;
    ASSERT (SELECT state='capturing' AND terminal_io_until=watermark FROM simulation.attempt WHERE id=owner_attempt);
    SET LOCAL ROLE terminal_retention_broker_test;
    ASSERT NOT EXISTS(SELECT FROM simulation.read_terminal_retention(first_ticket,owner_attempt,generation,runtime_host));
    ASSERT NOT EXISTS(SELECT FROM simulation.read_terminal_retention(second_ticket,owner_attempt,generation,runtime_host));
    ASSERT NOT EXISTS(SELECT FROM simulation.read_terminal_retention(fresh_second_ticket,owner_attempt,generation,runtime_host));
    ASSERT NOT simulation.release_terminal_lease(owner_attempt,second_connection,runtime_host);
    RESET ROLE;
    ASSERT (SELECT terminal_io_until=watermark FROM simulation.attempt WHERE id=owner_attempt);
END
$test$;

ROLLBACK;
