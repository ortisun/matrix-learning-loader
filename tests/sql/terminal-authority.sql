BEGIN;

-- The real lab scenario and the synthetic learner sessions come from the browser harness.
SET LOCAL TIME ZONE 'UTC';
SELECT set_config('test.owner_token', :'owner_token', true) AS owner_context \gset
SELECT set_config('test.foreign_token', :'foreign_token', true) AS foreign_context \gset

CREATE ROLE terminal_broker_test;
GRANT USAGE ON SCHEMA simulation TO terminal_broker_test;
GRANT EXECUTE ON FUNCTION simulation.consume_terminal_ticket(bytea,text,uuid,uuid),
                          simulation.renew_terminal_lease(uuid,uuid,uuid) TO terminal_broker_test;
GRANT EXECUTE ON FUNCTION simulation.issue_terminal_ticket(text,uuid,bytea,text) TO web_test;

DO $test$
DECLARE
    owner_token text := current_setting('test.owner_token');
    foreign_token text := current_setting('test.foreign_token');
    peer_token text := repeat('a1',32);
    owner_tenant uuid;
    owner_learner uuid;
    attempt_id uuid := gen_random_uuid();
    runtime_generation uuid := gen_random_uuid();
    runtime_host uuid := gen_random_uuid();
    connection uuid := gen_random_uuid();
    source_scenario uuid;
    source_edition uuid;
    fingerprint bytea;
    attempt_deadline timestamptz := clock_timestamp() + interval '25 seconds';
    first_hash bytea := digest('terminal test ticket 1','sha256');
    second_hash bytea := digest('terminal test ticket 2','sha256');
    strict_hash bytea := digest('terminal strict examination ticket','sha256');
    origin text := 'https://learning.example.test';
    strict_blueprint uuid := '90000000-0000-4000-8000-000000000029';
    strict_lab uuid := gen_random_uuid();
    strict_generation uuid := gen_random_uuid();
    response record;
BEGIN
    SELECT s.tenant_id,s.user_id INTO STRICT owner_tenant,owner_learner
    FROM identity.resolve_session(owner_token) s;
    WITH peer AS (INSERT INTO identity.membership VALUES(owner_tenant,gen_random_uuid()) RETURNING *)
    INSERT INTO identity.session SELECT digest(peer_token,'sha256'),tenant_id,user_id,now()+interval '5 minutes',NULL
    FROM peer;
    SELECT l.id,l.edition_id INTO source_scenario,source_edition
    FROM simulation.lesson_lab l JOIN content.published_lesson e USING(edition_id) WHERE e.locale='pt-BR'
    LIMIT 1;
    INSERT INTO simulation.attempt(id,tenant_id,learner_id,edition_id,scenario_id,specification,state,expires_at)
    SELECT attempt_id,owner_tenant,owner_learner,source_edition,source_scenario,s.specification,'ready',attempt_deadline
    FROM simulation.scenario s WHERE s.id=source_scenario;

    ASSERT NOT has_table_privilege('web_test','simulation.terminal_ticket','SELECT');
    ASSERT NOT has_table_privilege('terminal_broker_test','identity.session','SELECT');
    ASSERT NOT has_function_privilege('web_test','simulation.consume_terminal_ticket(bytea,text,uuid,uuid)','EXECUTE');
    ASSERT (SELECT status FROM simulation.issue_terminal_ticket(owner_token,attempt_id,first_hash,origin))='unavailable';

    SELECT digest(s.specification::text,'sha256') INTO fingerprint FROM simulation.scenario s WHERE s.id=source_scenario;
    INSERT INTO simulation.terminal_profile VALUES(fingerprint);
    INSERT INTO simulation.terminal_runtime VALUES(attempt_id,runtime_generation,fingerprint,runtime_host,repeat('b',64));

    SET LOCAL ROLE web_test;
    ASSERT (SELECT status FROM simulation.issue_terminal_ticket(foreign_token,attempt_id,first_hash,origin))='not_found';
    ASSERT (SELECT status FROM simulation.issue_terminal_ticket(peer_token,attempt_id,first_hash,origin))='not_found';
    SELECT * INTO response FROM simulation.issue_terminal_ticket(owner_token,attempt_id,first_hash,origin);
    ASSERT response.status='issued' AND response.ticket_expires_at=attempt_deadline;
    ASSERT (SELECT status FROM simulation.issue_terminal_ticket(owner_token,attempt_id,second_hash,origin))='issued';
    RESET ROLE;

    SET LOCAL ROLE terminal_broker_test;
    ASSERT NOT EXISTS(SELECT FROM simulation.consume_terminal_ticket(first_hash,origin,runtime_host,connection));
    ASSERT NOT EXISTS(SELECT FROM simulation.consume_terminal_ticket(second_hash,'https://foreign.example.test',runtime_host,connection));
    ASSERT NOT EXISTS(SELECT FROM simulation.consume_terminal_ticket(second_hash,origin,gen_random_uuid(),connection));
    SELECT * INTO response FROM simulation.consume_terminal_ticket(second_hash,origin,runtime_host,connection);
    ASSERT response.generation=runtime_generation AND response.container_id=repeat('b',64);
    ASSERT response.lease_expires_at<=response.authority_time+interval '10 seconds';
    ASSERT NOT EXISTS(SELECT FROM simulation.consume_terminal_ticket(second_hash,origin,runtime_host,gen_random_uuid()));
    ASSERT NOT EXISTS(SELECT FROM simulation.renew_terminal_lease(attempt_id,gen_random_uuid(),runtime_host));
    ASSERT EXISTS(SELECT FROM simulation.renew_terminal_lease(attempt_id,connection,runtime_host));
    RESET ROLE;

    ASSERT (SELECT status FROM simulation.issue_terminal_ticket(owner_token,attempt_id,first_hash,origin))='conflict';
    UPDATE identity.session SET revoked_at=clock_timestamp() WHERE token_hash=digest(owner_token,'sha256');
    ASSERT NOT EXISTS(SELECT FROM simulation.renew_terminal_lease(attempt_id,connection,runtime_host));
    UPDATE identity.session SET revoked_at=NULL WHERE token_hash=digest(owner_token,'sha256');

    PERFORM set_config('learning.tenant',owner_tenant::text,true);
    PERFORM set_config('learning.user',owner_learner::text,true);
    ASSERT simulation.submit_lab(attempt_id);
    ASSERT NOT EXISTS(SELECT FROM simulation.terminal_lease l WHERE l.connection_id=connection);
    ASSERT (SELECT status FROM simulation.issue_terminal_ticket(owner_token,attempt_id,first_hash,origin))='conflict';

    ASSERT (SELECT status FROM examination.start_attempt(owner_token,strict_blueprint))='busy',
        'an uncleaned laboratory must delay strict admission';
    UPDATE simulation.attempt SET cleaned_at=clock_timestamp() WHERE id=attempt_id;

    -- Represent an old registration after its cleanup acknowledgement in this
    -- disposable fixture. There is no container behind either registration.
    INSERT INTO simulation.attempt(id,tenant_id,learner_id,edition_id,scenario_id,specification,state,expires_at)
    SELECT strict_lab,owner_tenant,owner_learner,source_edition,source_scenario,s.specification,
           'ready',clock_timestamp()+interval '1 minute'
    FROM simulation.scenario s WHERE s.id=source_scenario;
    INSERT INTO simulation.terminal_runtime VALUES(strict_lab,strict_generation,fingerprint,runtime_host,repeat('c',64));
    ASSERT (SELECT status FROM simulation.issue_terminal_ticket(owner_token,strict_lab,strict_hash,origin))='issued';
    UPDATE simulation.attempt SET cleaned_at=clock_timestamp() WHERE id=strict_lab;
    INSERT INTO simulation.terminal_lease
    VALUES(strict_lab,strict_generation,digest(owner_token,'sha256'),connection,clock_timestamp()+interval '9 seconds');
    ASSERT (SELECT status FROM examination.start_attempt(owner_token,strict_blueprint))='busy',
        'a live terminal lease must delay strict admission';
    UPDATE simulation.terminal_lease SET expires_at=clock_timestamp()-interval '1 second'
    WHERE connection_id=connection;
    ASSERT (SELECT status FROM examination.start_attempt(owner_token,strict_blueprint))='created';

    SET LOCAL ROLE web_test;
    ASSERT (SELECT status FROM simulation.issue_terminal_ticket(owner_token,strict_lab,first_hash,origin))='restricted';
    BEGIN
        PERFORM simulation.request_lab(gen_random_uuid(),source_edition,source_scenario);
        RAISE EXCEPTION 'direct lab request succeeded in strict mode';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    RESET ROLE;

    SET LOCAL ROLE terminal_broker_test;
    ASSERT NOT EXISTS(SELECT FROM simulation.consume_terminal_ticket(strict_hash,origin,runtime_host,gen_random_uuid()));
    RESET ROLE;
    ASSERT (SELECT consumed_at FROM simulation.terminal_ticket WHERE hash=strict_hash) IS NULL;
    UPDATE simulation.terminal_lease SET expires_at=clock_timestamp()+interval '9 seconds'
    WHERE connection_id=connection;
    SET LOCAL ROLE terminal_broker_test;
    ASSERT NOT EXISTS(SELECT FROM simulation.renew_terminal_lease(strict_lab,connection,runtime_host));
    RESET ROLE;
END
$test$;
ROLLBACK;
