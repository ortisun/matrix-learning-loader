-- Disposable self-contained fixture. Prerequisites: all migrations through 0053,
-- pgcrypto and a setup role allowed to create rolled-back roles and fixture rows.
-- No browser tokens, published content or actual runtime are required.
BEGIN;
SET LOCAL TIME ZONE 'Pacific/Auckland';

CREATE ROLE terminal_io_gate_broker_test;
CREATE ROLE terminal_io_gate_web_test;
CREATE ROLE terminal_io_gate_worker_test;
GRANT USAGE ON SCHEMA simulation TO terminal_io_gate_broker_test,
    terminal_io_gate_web_test,terminal_io_gate_worker_test;
GRANT EXECUTE ON FUNCTION simulation.admit_terminal_io(uuid,uuid,uuid)
    TO terminal_io_gate_broker_test;
GRANT EXECUTE ON FUNCTION simulation.submit_lab(uuid) TO terminal_io_gate_web_test;
GRANT INSERT ON simulation.submission TO terminal_io_gate_worker_test;

DO $test$
DECLARE
    owner_tenant uuid:=gen_random_uuid();
    owner_learner uuid:=gen_random_uuid();
    foreign_tenant uuid:=gen_random_uuid();
    foreign_learner uuid:=gen_random_uuid();
    owner_hash bytea:=public.digest('terminal I/O fixture owner','sha256');
    foreign_hash bytea:=public.digest('terminal I/O fixture foreign','sha256');
    owner_attempt uuid:=gen_random_uuid();
    foreign_attempt uuid:=gen_random_uuid();
    legacy_attempt uuid:=gen_random_uuid();
    runtime_generation uuid:=gen_random_uuid();
    foreign_generation uuid:=gen_random_uuid();
    runtime_host uuid:=gen_random_uuid();
    writer_connection uuid:=gen_random_uuid();
    foreign_connection uuid:=gen_random_uuid();
    edition uuid;
    scenario uuid:=gen_random_uuid();
    fingerprint bytea;
    blueprint uuid:=gen_random_uuid();
    strict_attempt uuid:=gen_random_uuid();
    first_window record;
    later_window record;
    stored_watermark timestamptz;
    before_denial timestamptz;
    constraint_name text;
    specification jsonb:='{"id":"terminal-gate-fixture","version":1,"title":"Synthetic I/O gate"}';
BEGIN
    INSERT INTO identity.membership(tenant_id,user_id) VALUES
        (owner_tenant,owner_learner),(foreign_tenant,foreign_learner),
        (foreign_tenant,owner_learner);
    INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at) VALUES
        (owner_hash,owner_tenant,owner_learner,clock_timestamp()+interval '10 minutes'),
        (foreign_hash,foreign_tenant,foreign_learner,clock_timestamp()+interval '10 minutes');
    INSERT INTO catalog.program(program_id,name) VALUES('qa-terminal-io-gate','Synthetic terminal gate');
    INSERT INTO curriculum.inventory(program_id,version,document) VALUES(
        'qa-terminal-io-gate','1',
        '{"program":"qa-terminal-io-gate","version":"1","domains":[{"id":"test","objectives":[{"id":"gate","competency":"Respect the submission gate"}]}]}'
    );
    INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,
        revision,locale,title,body,source_urls)
    VALUES('qa-terminal-io-gate','1','gate','gate',1,'en-US','Synthetic gate',
        'Synthetic fixture only',ARRAY['https://kubernetes.io/docs/'])
    RETURNING edition_id INTO edition;
    INSERT INTO simulation.scenario(id,program_id,curriculum_version,objective_id,specification,ttl_seconds)
    VALUES(scenario,'qa-terminal-io-gate','1','gate',specification,600);
    INSERT INTO simulation.attempt(id,tenant_id,learner_id,edition_id,scenario_id,
        specification,state,expires_at) VALUES
        (owner_attempt,owner_tenant,owner_learner,edition,scenario,specification,'ready',clock_timestamp()+interval '5 minutes'),
        (foreign_attempt,foreign_tenant,foreign_learner,edition,scenario,specification,'ready',clock_timestamp()+interval '5 minutes'),
        (legacy_attempt,owner_tenant,owner_learner,edition,scenario,specification,'ready',clock_timestamp()+interval '5 minutes');
    fingerprint:=public.digest(specification::text,'sha256');
    INSERT INTO simulation.terminal_profile(scenario_fingerprint) VALUES(fingerprint);
    INSERT INTO simulation.terminal_runtime(attempt_id,generation,scenario_fingerprint,host_id,container_id) VALUES
        (owner_attempt,runtime_generation,fingerprint,runtime_host,repeat('d',64)),
        (foreign_attempt,foreign_generation,fingerprint,runtime_host,repeat('e',64));
    INSERT INTO simulation.terminal_lease(attempt_id,generation,session_hash,connection_id,expires_at) VALUES
        (owner_attempt,runtime_generation,owner_hash,writer_connection,clock_timestamp()+interval '9 seconds'),
        (foreign_attempt,foreign_generation,foreign_hash,foreign_connection,clock_timestamp()+interval '9 seconds');

    ASSERT NOT has_table_privilege('terminal_io_gate_broker_test','simulation.attempt','SELECT');
    ASSERT NOT has_column_privilege('terminal_io_gate_broker_test','simulation.attempt','terminal_io_until','UPDATE');
    ASSERT NOT has_table_privilege('terminal_io_gate_broker_test','identity.session','SELECT');
    ASSERT NOT has_function_privilege('terminal_io_gate_web_test','simulation.admit_terminal_io(uuid,uuid,uuid)','EXECUTE');
    ASSERT NOT has_function_privilege('terminal_io_gate_broker_test','simulation.renew_terminal_lease(uuid,uuid,uuid)','EXECUTE');
    ASSERT NOT has_function_privilege('terminal_io_gate_broker_test','simulation.require_terminal_io_before_seal()','EXECUTE');
    ASSERT NOT has_table_privilege('terminal_io_gate_worker_test','simulation.attempt','SELECT');

    SET LOCAL ROLE terminal_io_gate_web_test;
    BEGIN
        PERFORM simulation.admit_terminal_io(owner_attempt,writer_connection,runtime_host);
        RAISE EXCEPTION 'web caller admitted terminal I/O';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    RESET ROLE;

    SET LOCAL ROLE terminal_io_gate_broker_test;
    ASSERT NOT EXISTS(SELECT FROM simulation.admit_terminal_io(NULL,writer_connection,runtime_host));
    ASSERT NOT EXISTS(SELECT FROM simulation.admit_terminal_io(gen_random_uuid(),writer_connection,runtime_host));
    ASSERT NOT EXISTS(SELECT FROM simulation.admit_terminal_io(owner_attempt,foreign_connection,runtime_host));
    ASSERT NOT EXISTS(SELECT FROM simulation.admit_terminal_io(foreign_attempt,writer_connection,runtime_host));
    ASSERT NOT EXISTS(SELECT FROM simulation.admit_terminal_io(owner_attempt,writer_connection,gen_random_uuid()));
    ASSERT NOT EXISTS(SELECT FROM simulation.admit_terminal_io(legacy_attempt,writer_connection,runtime_host));
    SELECT * INTO first_window FROM simulation.admit_terminal_io(owner_attempt,writer_connection,runtime_host);
    ASSERT first_window.io_expires_at>first_window.authority_time;
    ASSERT first_window.io_expires_at=first_window.authority_time+interval '1 second';
    RESET ROLE;
    SELECT a.terminal_io_until INTO stored_watermark FROM simulation.attempt a WHERE a.id=owner_attempt;
    ASSERT stored_watermark=first_window.io_expires_at;
    ASSERT (SELECT a.terminal_io_until IS NULL FROM simulation.attempt a WHERE a.id=foreign_attempt);
    ASSERT (SELECT a.terminal_io_until IS NULL FROM simulation.attempt a WHERE a.id=legacy_attempt);

    -- A later admission cannot erase an earlier window. A deliberately larger
    -- owner-written watermark also proves that the individual return value is
    -- not the accumulated ceiling, which the worker must read independently.
    stored_watermark:=stored_watermark+interval '2 seconds';
    UPDATE simulation.attempt SET terminal_io_until=stored_watermark WHERE id=owner_attempt;
    SET LOCAL ROLE terminal_io_gate_broker_test;
    SELECT * INTO later_window FROM simulation.admit_terminal_io(owner_attempt,writer_connection,runtime_host);
    ASSERT later_window.io_expires_at=later_window.authority_time+interval '1 second';
    RESET ROLE;
    ASSERT (SELECT a.terminal_io_until>=stored_watermark FROM simulation.attempt a WHERE a.id=owner_attempt);

    -- A valid lease with a mismatched session owner cannot establish authority.
    UPDATE simulation.terminal_lease SET session_hash=foreign_hash WHERE attempt_id=owner_attempt;
    SELECT a.terminal_io_until INTO before_denial FROM simulation.attempt a WHERE a.id=owner_attempt;
    SET LOCAL ROLE terminal_io_gate_broker_test;
    ASSERT NOT EXISTS(SELECT FROM simulation.admit_terminal_io(owner_attempt,writer_connection,runtime_host));
    RESET ROLE;
    ASSERT (SELECT a.terminal_io_until=before_denial FROM simulation.attempt a WHERE a.id=owner_attempt);
    UPDATE simulation.terminal_lease SET session_hash=owner_hash WHERE attempt_id=owner_attempt;

    UPDATE identity.session SET revoked_at=clock_timestamp() WHERE token_hash=owner_hash;
    SET LOCAL ROLE terminal_io_gate_broker_test;
    ASSERT NOT EXISTS(SELECT FROM simulation.admit_terminal_io(owner_attempt,writer_connection,runtime_host));
    RESET ROLE;
    ASSERT (SELECT a.terminal_io_until=before_denial FROM simulation.attempt a WHERE a.id=owner_attempt);
    UPDATE identity.session SET revoked_at=NULL WHERE token_hash=owner_hash;

    UPDATE identity.session SET expires_at=clock_timestamp()-interval '1 second' WHERE token_hash=owner_hash;
    SET LOCAL ROLE terminal_io_gate_broker_test;
    ASSERT NOT EXISTS(SELECT FROM simulation.admit_terminal_io(owner_attempt,writer_connection,runtime_host));
    RESET ROLE;
    UPDATE identity.session SET expires_at=clock_timestamp()+interval '10 minutes' WHERE token_hash=owner_hash;

    UPDATE simulation.attempt SET expires_at=clock_timestamp()-interval '1 second' WHERE id=owner_attempt;
    SET LOCAL ROLE terminal_io_gate_broker_test;
    ASSERT NOT EXISTS(SELECT FROM simulation.admit_terminal_io(owner_attempt,writer_connection,runtime_host));
    RESET ROLE;
    UPDATE simulation.attempt SET expires_at=clock_timestamp()+interval '5 minutes' WHERE id=owner_attempt;
    ASSERT (SELECT a.terminal_io_until=before_denial FROM simulation.attempt a WHERE a.id=owner_attempt);

    UPDATE simulation.terminal_lease SET expires_at=clock_timestamp()-interval '1 second' WHERE attempt_id=owner_attempt;
    SET LOCAL ROLE terminal_io_gate_broker_test;
    ASSERT NOT EXISTS(SELECT FROM simulation.admit_terminal_io(owner_attempt,writer_connection,runtime_host));
    RESET ROLE;
    UPDATE simulation.terminal_lease SET expires_at=clock_timestamp()+interval '9 seconds' WHERE attempt_id=owner_attempt;

    -- A stable learner's strict attempt in a different tenant also blocks I/O.
    INSERT INTO examination.blueprint(id,program_id,curriculum_version,locale,title,duration_seconds,access_profile)
    VALUES(blueprint,'qa-terminal-io-gate','1','en-US','Synthetic strict guard',60,'strict-theory-closed-book/1');
    INSERT INTO examination.attempt(id,blueprint_id,tenant_id,learner_id,title,locale,duration_seconds,
        scoring_policy,started_at,deadline_at,access_profile)
    VALUES(strict_attempt,blueprint,foreign_tenant,owner_learner,'Synthetic strict guard','en-US',60,
        'fixed-single-choice-sum/1',clock_timestamp(),clock_timestamp()+interval '1 minute','strict-theory-closed-book/1');
    SET LOCAL ROLE terminal_io_gate_broker_test;
    ASSERT NOT EXISTS(SELECT FROM simulation.admit_terminal_io(owner_attempt,writer_connection,runtime_host));
    RESET ROLE;
    DELETE FROM examination.attempt WHERE id=strict_attempt;
    ASSERT (SELECT a.terminal_io_until=before_denial FROM simulation.attempt a WHERE a.id=owner_attempt);

    -- Short session authority bounds the individual I/O window below a second.
    UPDATE identity.session SET expires_at=clock_timestamp()+interval '500 milliseconds' WHERE token_hash=owner_hash;
    SET LOCAL ROLE terminal_io_gate_broker_test;
    SELECT * INTO later_window FROM simulation.admit_terminal_io(owner_attempt,writer_connection,runtime_host);
    ASSERT later_window.io_expires_at>later_window.authority_time;
    ASSERT later_window.io_expires_at<later_window.authority_time+interval '1 second';
    RESET ROLE;
    ASSERT later_window.io_expires_at=(SELECT s.expires_at FROM identity.session s WHERE s.token_hash=owner_hash);
    UPDATE identity.session SET expires_at=clock_timestamp()+interval '10 minutes' WHERE token_hash=owner_hash;
    UPDATE simulation.terminal_lease SET expires_at=clock_timestamp()+interval '9 seconds' WHERE attempt_id=owner_attempt;

    PERFORM set_config('learning.tenant',owner_tenant::text,true);
    PERFORM set_config('learning.user',owner_learner::text,true);
    SELECT a.terminal_io_until INTO stored_watermark FROM simulation.attempt a WHERE a.id=owner_attempt;
    SET LOCAL ROLE terminal_io_gate_web_test;
    ASSERT simulation.submit_lab(owner_attempt);
    ASSERT simulation.submit_lab(owner_attempt),'submit replay remains valid';
    RESET ROLE;
    ASSERT (SELECT a.state='capturing' AND a.terminal_io_until=stored_watermark
        FROM simulation.attempt a WHERE a.id=owner_attempt);
    ASSERT NOT EXISTS(SELECT FROM simulation.terminal_lease WHERE attempt_id=owner_attempt);
    SET LOCAL ROLE terminal_io_gate_broker_test;
    ASSERT NOT EXISTS(SELECT FROM simulation.admit_terminal_io(owner_attempt,writer_connection,runtime_host));
    RESET ROLE;

    -- Represent a stale writer record after capture began. State authority must
    -- still deny even when all lease identifiers and its timestamp look valid.
    INSERT INTO simulation.terminal_lease(attempt_id,generation,session_hash,connection_id,expires_at)
    VALUES(owner_attempt,runtime_generation,owner_hash,writer_connection,clock_timestamp()+interval '9 seconds');
    SET LOCAL ROLE terminal_io_gate_broker_test;
    ASSERT NOT EXISTS(SELECT FROM simulation.admit_terminal_io(owner_attempt,writer_connection,runtime_host));
    RESET ROLE;
    ASSERT (SELECT a.terminal_io_until=stored_watermark FROM simulation.attempt a WHERE a.id=owner_attempt);
    DELETE FROM simulation.terminal_lease WHERE attempt_id=owner_attempt;

    -- Even an insert-only runtime role cannot persist evidence sealed before
    -- admitted I/O ended. Trigger errors expose neither identity nor runtime ID.
    SET LOCAL ROLE terminal_io_gate_worker_test;
    BEGIN
        INSERT INTO simulation.submission(attempt_id,evidence,sealed_at)
        VALUES(owner_attempt,'{"synthetic":true}',stored_watermark-interval '1 microsecond');
        RAISE EXCEPTION 'early evidence snapshot was accepted';
    EXCEPTION WHEN check_violation THEN
        GET STACKED DIAGNOSTICS constraint_name=CONSTRAINT_NAME;
        ASSERT constraint_name='submission_after_terminal_io';
    END;
    INSERT INTO simulation.submission(attempt_id,evidence,sealed_at)
    VALUES(owner_attempt,'{"synthetic":true}',stored_watermark);
    RESET ROLE;
    ASSERT (SELECT s.sealed_at=stored_watermark FROM simulation.submission s WHERE s.attempt_id=owner_attempt);
    UPDATE simulation.attempt SET state='assessing' WHERE id=owner_attempt;
    SET CONSTRAINTS simulation.attempt_assessment_has_evidence IMMEDIATE;

    -- Old attempts with no admission watermark keep the previous capture path.
    ASSERT simulation.submit_lab(legacy_attempt);
    SET LOCAL ROLE terminal_io_gate_worker_test;
    INSERT INTO simulation.submission(attempt_id,evidence,sealed_at)
    VALUES(legacy_attempt,'{"synthetic":true}',clock_timestamp());
    RESET ROLE;
    ASSERT (SELECT a.terminal_io_until IS NULL FROM simulation.attempt a WHERE a.id=legacy_attempt);
END
$test$;

ROLLBACK;
