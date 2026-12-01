\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.scenario_manager', :'manager_token', true) AS manager_token \gset
SELECT set_config('test.scenario_reviewer', :'reviewer_token', true) AS reviewer_token \gset

CREATE ROLE scenario_fixture_operator;
GRANT USAGE ON SCHEMA simulation TO scenario_fixture_operator;
GRANT SELECT(id), UPDATE(approved) ON simulation.scenario TO scenario_fixture_operator;
-- Exercise the original exact recorder as a privileged internal operation.
-- This transaction rolls the isolated fixture grant back before browser use.
GRANT EXECUTE ON FUNCTION simulation.scenario_qualification_input(uuid),
    simulation.record_scenario_qualification(uuid,text,jsonb) TO qualification_test;
SELECT set_config('test.scenario_learner', :'learner_token', true) AS learner_token \gset

DO $test$
DECLARE
    manager_token text := current_setting('test.scenario_manager');
    reviewer_token text := current_setting('test.scenario_reviewer');
    learner_token text := current_setting('test.scenario_learner');
    manager record;
    reviewer record;
    cross_tenant uuid := gen_random_uuid();
    cross_tenant_token text := encode(gen_random_bytes(32),'hex');
    target_program_uuid uuid;
    edition uuid;
    scenario_uuid uuid := gen_random_uuid();
    missing_program uuid := gen_random_uuid();
    digest text;
    detail record;
    qualification record;
    qualification_report jsonb := '{
      "contract":"container-artifact-integrity/v1",
      "evaluator":"artifact-integrity/1",
      "scenario":"sql-passive-integrity",
      "version":1,
      "scenario_fingerprint":"pending",
      "image":"alpine@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf",
      "case_count":5,
      "maximum":100,
      "variants":[{
        "id":"default",
        "seeds":[
          "11111111-1111-4111-8111-111111111111",
          "22222222-2222-4222-8222-222222222222",
          "33333333-3333-4333-8333-333333333333",
          "44444444-4444-4444-8444-444444444444",
          "55555555-5555-4555-8555-555555555555"
        ],
        "initial_score":0,
        "incorrect_score":0,
        "partial_score":70,
        "reference_score":100,
        "alternative_score":100,
        "isolation_verified":true,
        "trusted_input_protected":true,
        "resource_limits_verified":true,
        "cleanup_verified":true
      }]
    }';
    document jsonb := '{
      "id":"sql-passive-integrity",
      "version":1,
      "objective":"cluster-hardening-1",
      "title":"Verify a passive release artifact",
      "instructions":"Compare the two plain-text release manifests with the trusted digest. Copy the matching text to /work/release and record its SHA-256 digest in /work/checksum. Do not execute either candidate.",
      "source":"https://kubernetes.io/docs/tasks/tools/install-kubectl-linux/#verify-the-binary",
      "files":[
        {"name":"candidate-a.txt","text":"release metadata v1\n"},
        {"name":"candidate-b.txt","text":"release metadata v2\n"}
      ],
      "reference_from":"candidate-b.txt",
      "reference_file":"reference.sha256",
      "criteria":[
        {"path":"release","kind":"matching_bytes","points":70},
        {"path":"checksum","kind":"recorded_digest","points":30}
      ]
    }';
BEGIN
    SELECT * INTO STRICT manager FROM identity.resolve_session(manager_token);
    SELECT * INTO STRICT reviewer FROM identity.resolve_session(reviewer_token);
    ASSERT manager.user_id<>reviewer.user_id,
        'scenario approval requires an independent user';
    SELECT public_id INTO STRICT target_program_uuid
    FROM catalog.program WHERE program_id='cks';
    SELECT approved.edition_id INTO STRICT edition
    FROM content.approved_edition approved
    WHERE approved.program_id='cks'
      AND approved.curriculum_version='1.37'
      AND approved.objective_id='cluster-hardening-1'
      AND approved.lesson_id='qa-reader'
      AND approved.locale='pt-BR';

    ASSERT has_function_privilege('web_test',
        'simulation.author_scenarios(text,uuid)','EXECUTE');
    ASSERT has_function_privilege('web_test',
        'simulation.author_scenario(text,uuid,uuid)','EXECUTE');
    ASSERT has_function_privilege('web_test',
        'simulation.author_store_scenario(text,uuid,uuid,text,text,integer,jsonb)','EXECUTE');
    ASSERT has_function_privilege('web_test',
        'simulation.reviewer_scenarios(text)','EXECUTE');
    ASSERT has_function_privilege('web_test',
        'simulation.reviewer_scenario(text,uuid)','EXECUTE');
    ASSERT has_function_privilege('web_test',
        'simulation.approve_browser_scenario(text,uuid,text,text)','EXECUTE');
    ASSERT has_function_privilege('web_test',
        'simulation.visible_scenario_qualification_status(text,uuid)','EXECUTE');
    ASSERT NOT has_function_privilege('web_test',
        'simulation.scenario_qualification_input(uuid)','EXECUTE');
    ASSERT NOT has_function_privilege('web_test',
        'simulation.record_scenario_qualification(uuid,text,jsonb)','EXECUTE');
    ASSERT has_function_privilege('qualification_test',
        'simulation.scenario_qualification_input(uuid)','EXECUTE');
    ASSERT has_function_privilege('qualification_test',
        'simulation.record_scenario_qualification(uuid,text,jsonb)','EXECUTE');
    ASSERT NOT has_function_privilege('qualification_test',
        'simulation.visible_scenario_qualification_status(text,uuid)','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'simulation.scenario_qualification_input(uuid)','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'simulation.record_scenario_qualification(uuid,text,jsonb)','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'simulation.visible_scenario_qualification_status(text,uuid)','EXECUTE');
    ASSERT NOT has_table_privilege('web_test','simulation.scenario',
        'SELECT,INSERT,UPDATE,DELETE');
    ASSERT NOT has_table_privilege('web_test',
        'simulation.browser_scenario_author_event','SELECT,INSERT,UPDATE,DELETE');
    ASSERT NOT has_table_privilege('web_test',
        'simulation.browser_scenario_review_event','SELECT,INSERT,UPDATE,DELETE');
    ASSERT NOT has_table_privilege('web_test',
        'simulation.browser_scenario_qualification_event','SELECT,INSERT,UPDATE,DELETE');
    ASSERT NOT has_table_privilege('web_test',
        'simulation.browser_scenario_qualification_hold','SELECT,INSERT,UPDATE,DELETE');
    ASSERT NOT has_table_privilege('qualification_test',
        'simulation.browser_scenario_qualification_event','SELECT,INSERT,UPDATE,DELETE');
    ASSERT NOT has_table_privilege('qualification_test',
        'simulation.browser_scenario_qualification_hold','SELECT,INSERT,UPDATE,DELETE');
    ASSERT NOT has_table_privilege('qualification_test','simulation.scenario',
        'SELECT,INSERT,UPDATE,DELETE');

    -- Give the author an otherwise valid reviewer grant. Identity separation,
    -- rather than merely holding a second platform role, prevents self-review.
    INSERT INTO identity.platform_content_reviewer(tenant_id,user_id)
    VALUES(manager.tenant_id,manager.user_id)
    ON CONFLICT DO NOTHING;
    INSERT INTO identity.membership(tenant_id,user_id)
    VALUES(cross_tenant,manager.user_id);
    INSERT INTO identity.platform_content_reviewer(tenant_id,user_id)
    VALUES(cross_tenant,manager.user_id);
    INSERT INTO identity.session(
        token_hash,tenant_id,user_id,expires_at,revoked_at
    ) VALUES (
        digest(cross_tenant_token,'sha256'),cross_tenant,manager.user_id,
        clock_timestamp()+interval '1 hour',NULL
    );
    ASSERT (SELECT resolved.user_id=manager.user_id
                 AND resolved.tenant_id<>manager.tenant_id
        FROM identity.resolve_session(cross_tenant_token) AS resolved),
        'cross-membership reviewer fixture must preserve the author user identity';

    ASSERT document::text !~ '#!|/bin/(ba)?sh',
        'scenario studio fixtures must remain passive plain text';

    SET LOCAL ROLE web_test;
    BEGIN
        PERFORM simulation.author_scenarios(learner_token,target_program_uuid);
        RAISE EXCEPTION 'ordinary learner read the scenario author register';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    BEGIN
        PERFORM simulation.reviewer_scenarios(learner_token);
        RAISE EXCEPTION 'ordinary learner read the scenario review queue';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    ASSERT simulation.author_store_scenario(
        'short',target_program_uuid,gen_random_uuid(),'1.37','cluster-hardening-1',120,document
    )='unauthenticated';
    ASSERT simulation.author_store_scenario(
        learner_token,target_program_uuid,gen_random_uuid(),'1.37','cluster-hardening-1',120,document
    )='forbidden';
    ASSERT simulation.author_store_scenario(
        reviewer_token,target_program_uuid,gen_random_uuid(),'1.37','cluster-hardening-1',120,document
    )='forbidden';
    ASSERT simulation.author_store_scenario(
        manager_token,missing_program,gen_random_uuid(),'1.37','cluster-hardening-1',120,document
    )='not_found';
    ASSERT simulation.author_store_scenario(
        manager_token,target_program_uuid,gen_random_uuid(),'missing','cluster-hardening-1',120,document
    )='not_found';
    ASSERT simulation.author_store_scenario(
        manager_token,target_program_uuid,gen_random_uuid(),'1.37','setup-5',120,document
    )='invalid';
    ASSERT simulation.author_store_scenario(
        manager_token,target_program_uuid,gen_random_uuid(),'1.37','cluster-hardening-1',120,
        jsonb_set(document,'{source}','"http://example.test/untrusted"')
    )='invalid';
    ASSERT simulation.author_store_scenario(
        manager_token,target_program_uuid,scenario_uuid,'1.37','cluster-hardening-1',120,document
    )='created';
    ASSERT simulation.author_store_scenario(
        manager_token,target_program_uuid,scenario_uuid,'1.37','cluster-hardening-1',120,document
    )='replayed';
    ASSERT simulation.author_store_scenario(
        manager_token,target_program_uuid,gen_random_uuid(),'1.37','cluster-hardening-1',120,document
    )='conflict', 'a canonical revision only replays for its exact requester UUID';
    ASSERT simulation.author_store_scenario(
        manager_token,target_program_uuid,scenario_uuid,'1.37','cluster-hardening-1',121,document
    )='conflict';
    ASSERT simulation.author_store_scenario(
        manager_token,target_program_uuid,scenario_uuid,'1.37','cluster-hardening-1',120,
        jsonb_set(document,'{title}','"Changed replay"')
    )='conflict';

    SELECT * INTO STRICT detail
    FROM simulation.author_scenario(manager_token,target_program_uuid,scenario_uuid);
    ASSERT detail.scenario_id=scenario_uuid
       AND detail.program_uuid=target_program_uuid
       AND detail.program_name='Certified Kubernetes Security Specialist'
       AND detail.curriculum_version='1.37'
       AND detail.objective_id='cluster-hardening-1'
       AND detail.scenario_code='sql-passive-integrity'
       AND detail.revision=1
       AND detail.title='Verify a passive release artifact'
       AND detail.ttl_seconds=120
       AND NOT detail.approved
       AND NOT detail.terminal_enabled
       AND detail.document::jsonb=document
       AND detail.digest ~ '^[0-9a-f]{64}$'
       AND detail.rationale IS NULL;
    digest := detail.digest;
    qualification_report := jsonb_set(
        qualification_report,'{scenario_fingerprint}',
        to_jsonb(encode(public.digest(convert_to(document::text,'UTF8'),'sha256'),'hex'))
    );
    ASSERT EXISTS(
        SELECT FROM simulation.author_scenarios(manager_token,target_program_uuid) listed
        WHERE listed.scenario_id=scenario_uuid
          AND listed.scenario_code='sql-passive-integrity'
          AND listed.revision=1
          AND NOT listed.approved
          AND NOT listed.terminal_enabled
    );
    ASSERT NOT EXISTS(
        SELECT FROM simulation.author_scenario(manager_token,missing_program,scenario_uuid)
    );
    ASSERT NOT EXISTS(
        SELECT FROM simulation.lesson_lab lab
        WHERE lab.edition_id=edition AND lab.id=scenario_uuid
    ), 'an unreviewed draft must not enter learner laboratory files';
    ASSERT simulation.visible_scenario_qualification_status(
        manager_token,scenario_uuid
    )='pending';
    ASSERT simulation.visible_scenario_qualification_status(
        reviewer_token,scenario_uuid
    )='pending';
    ASSERT simulation.visible_scenario_qualification_status(
        learner_token,scenario_uuid
    ) IS NULL;
    ASSERT simulation.visible_scenario_qualification_status(
        manager_token,gen_random_uuid()
    ) IS NULL;

    SELECT * INTO STRICT detail
    FROM simulation.reviewer_scenario(reviewer_token,scenario_uuid);
    ASSERT detail.scenario_id=scenario_uuid
       AND detail.program_uuid=target_program_uuid
       AND detail.program_name='Certified Kubernetes Security Specialist'
       AND detail.curriculum_version='1.37'
       AND detail.objective_id='cluster-hardening-1'
       AND detail.scenario_code='sql-passive-integrity'
       AND detail.revision=1
       AND detail.document::jsonb=document
       AND detail.digest=digest
       AND detail.rationale IS NULL
       AND NOT detail.approved
       AND NOT detail.terminal_enabled;
    ASSERT EXISTS(
        SELECT FROM simulation.reviewer_scenarios(reviewer_token) queued
        WHERE queued.scenario_id=scenario_uuid
          AND queued.program_uuid=target_program_uuid
          AND queued.scenario_code='sql-passive-integrity'
    );
    ASSERT simulation.approve_browser_scenario(
        learner_token,scenario_uuid,digest,'Learners cannot review scenarios.'
    )='forbidden';
    ASSERT simulation.approve_browser_scenario(
        manager_token,scenario_uuid,digest,'An author cannot approve their own revision.'
    )='self_review';
    ASSERT simulation.approve_browser_scenario(
        cross_tenant_token,scenario_uuid,digest,
        'A second tenant membership cannot make the author independent.'
    )='self_review';
    ASSERT simulation.approve_browser_scenario(
        reviewer_token,gen_random_uuid(),digest,'Missing scenario.'
    )='not_found';
    ASSERT simulation.approve_browser_scenario(
        reviewer_token,scenario_uuid,'invalid','Invalid digest.'
    )='invalid';
    ASSERT simulation.approve_browser_scenario(
        reviewer_token,scenario_uuid,repeat('0',64),'Stale material.'
    )='conflict';
    ASSERT simulation.approve_browser_scenario(
        reviewer_token,scenario_uuid,digest,E' \n\t'
    )='invalid';
    ASSERT simulation.approve_browser_scenario(
        reviewer_token,scenario_uuid,digest,
        'Exact passive integrity definition and plain-text fixtures reviewed.'
    )='qualification_required';
    ASSERT EXISTS(
        SELECT FROM simulation.reviewer_scenarios(reviewer_token) queued
        WHERE queued.scenario_id=scenario_uuid
    ), 'a review cannot publish an unqualified provider recipe';
    ASSERT NOT EXISTS(
        SELECT FROM simulation.lesson_lab lab
        WHERE lab.edition_id=edition AND lab.id=scenario_uuid
    ), 'qualification is required before a reviewed recipe becomes a learner lab';
    RESET ROLE;

    SET LOCAL ROLE qualification_test;
    SELECT * INTO STRICT qualification
    FROM simulation.scenario_qualification_input(scenario_uuid);
    ASSERT qualification.document=document::text
       AND qualification.material_digest=digest,
       'the provider must receive the exact canonical recipe and scoped material digest';
    ASSERT NOT EXISTS(
        SELECT FROM simulation.scenario_qualification_input(gen_random_uuid())
    ), 'the provider must not receive an unrelated recipe';
    ASSERT simulation.record_scenario_qualification(
        scenario_uuid,'invalid',qualification_report
    )='invalid';
    ASSERT simulation.record_scenario_qualification(
        gen_random_uuid(),digest,qualification_report
    )='not_found';
    ASSERT simulation.record_scenario_qualification(
        scenario_uuid,repeat('0',64),qualification_report
    )='stale';
    ASSERT simulation.record_scenario_qualification(
        scenario_uuid,digest,
        jsonb_set(qualification_report,'{scenario_fingerprint}',to_jsonb(repeat('0',64)))
    )='invalid', 'a report for different canonical bytes must not qualify the recipe';
    ASSERT simulation.record_scenario_qualification(
        scenario_uuid,digest,qualification_report
    )='created';
    ASSERT simulation.record_scenario_qualification(
        scenario_uuid,digest,qualification_report
    )='replayed';
    ASSERT simulation.record_scenario_qualification(
        scenario_uuid,digest,
        jsonb_set(qualification_report,'{variants,0,seeds}',
          '["aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
            "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
            "cccccccc-cccc-4ccc-8ccc-cccccccccccc",
            "dddddddd-dddd-4ddd-8ddd-dddddddddddd",
            "eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee"]'::jsonb)
    )='conflict', 'a replay must preserve the exact provider report';
    ASSERT NOT EXISTS(
        SELECT FROM simulation.scenario_qualification_input(scenario_uuid)
    ), 'a passed immutable revision must leave the provider queue';
    RESET ROLE;

    SET LOCAL ROLE web_test;
    ASSERT simulation.visible_scenario_qualification_status(
        manager_token,scenario_uuid
    )='passed';
    ASSERT simulation.visible_scenario_qualification_status(
        reviewer_token,scenario_uuid
    )='passed';
    ASSERT simulation.visible_scenario_qualification_status(
        learner_token,scenario_uuid
    ) IS NULL;
    ASSERT simulation.approve_browser_scenario(
        reviewer_token,scenario_uuid,digest,
        'Exact passive integrity definition and plain-text fixtures reviewed.'
    )='created';
    -- Run the deferred atomicity check with the restricted web role before
    -- rolling back the fixture. Production executes it at commit.
    SET CONSTRAINTS simulation.browser_scenario_review_applied IMMEDIATE;
    ASSERT simulation.approve_browser_scenario(
        reviewer_token,scenario_uuid,digest,
        'Exact passive integrity definition and plain-text fixtures reviewed.'
    )='replayed';
    ASSERT simulation.approve_browser_scenario(
        reviewer_token,scenario_uuid,digest,'Changed rationale.'
    )='conflict';
    ASSERT NOT EXISTS(
        SELECT FROM simulation.reviewer_scenarios(reviewer_token) queued
        WHERE queued.scenario_id=scenario_uuid
    );
    RESET ROLE;

    ASSERT EXISTS(
        SELECT FROM simulation.lesson_lab lab
        WHERE lab.edition_id=edition AND lab.id=scenario_uuid
          AND lab.title='Verify a passive release artifact'
    ), 'an independently approved scenario must enter the existing lesson lab list';
    ASSERT NOT EXISTS(
        SELECT FROM simulation.terminal_profile profile
        WHERE profile.scenario_fingerprint=digest(document::text,'sha256')
    ), 'content approval must not grant terminal execution';

    SET LOCAL ROLE web_test;
    SELECT * INTO STRICT detail
    FROM simulation.author_scenario(manager_token,target_program_uuid,scenario_uuid);
    ASSERT detail.approved AND NOT detail.terminal_enabled
       AND detail.rationale=
        'Exact passive integrity definition and plain-text fixtures reviewed.';
    RESET ROLE;

    -- A separate privileged operator may allowlist only this exact canonical
    -- definition. That decision is deliberately outside the author/reviewer RPCs.
    INSERT INTO simulation.terminal_profile(scenario_fingerprint)
    SELECT digest(specification::text,'sha256')
    FROM simulation.scenario WHERE id=scenario_uuid;
    SET LOCAL ROLE web_test;
    SELECT * INTO STRICT detail
    FROM simulation.author_scenario(manager_token,target_program_uuid,scenario_uuid);
    ASSERT detail.approved AND detail.terminal_enabled;
    RESET ROLE;

    ASSERT (SELECT count(*) FROM simulation.browser_scenario_author_event AS event
        WHERE event.scenario_id=scenario_uuid
          AND event.actor_tenant_id=manager.tenant_id
          AND event.actor_user_id=manager.user_id
          AND event.document=(SELECT scenario.specification
              FROM simulation.scenario AS scenario WHERE scenario.id=scenario_uuid))=1;
    ASSERT (SELECT count(*) FROM simulation.browser_scenario_review_event
        WHERE scenario_id=scenario_uuid
          AND actor_tenant_id=reviewer.tenant_id
          AND actor_user_id=reviewer.user_id
          AND rationale='Exact passive integrity definition and plain-text fixtures reviewed.')=1;

    BEGIN
        UPDATE simulation.scenario
        SET specification=jsonb_set(specification,'{title}','"Retrospective edit"')
        WHERE id=scenario_uuid;
        RAISE EXCEPTION 'scenario revision accepted mutation';
    EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;
    END;
    BEGIN
        UPDATE simulation.browser_scenario_author_event
        SET actor_user_id=gen_random_uuid() WHERE scenario_id=scenario_uuid;
        RAISE EXCEPTION 'scenario author audit accepted mutation';
    EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;
    END;
    BEGIN
        DELETE FROM simulation.browser_scenario_review_event
        WHERE scenario_id=scenario_uuid;
        RAISE EXCEPTION 'scenario review audit accepted deletion';
    EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;
    END;

    SET LOCAL ROLE scenario_fixture_operator;
    UPDATE simulation.scenario SET approved=false WHERE id=scenario_uuid;
    RESET ROLE;
    SET LOCAL ROLE qualification_test;
    ASSERT NOT EXISTS(
        SELECT FROM simulation.scenario_qualification_input(scenario_uuid)
    ), 'withdrawing a reviewed recipe must not enqueue it for revival';
    ASSERT simulation.record_scenario_qualification(
        scenario_uuid,digest,qualification_report
    )='replayed', 'exact provider replay must preserve immutable qualification evidence';
    RESET ROLE;
    SET LOCAL ROLE web_test;
    ASSERT simulation.visible_scenario_qualification_status(
        manager_token,scenario_uuid
    )='withdrawn';
    ASSERT simulation.visible_scenario_qualification_status(
        reviewer_token,scenario_uuid
    )='withdrawn';
    ASSERT simulation.approve_browser_scenario(
        reviewer_token,scenario_uuid,digest,
        'Exact passive integrity definition and plain-text fixtures reviewed.'
    )='replayed';
    ASSERT simulation.visible_scenario_qualification_status(
        reviewer_token,scenario_uuid
    )='withdrawn', 'qualification replay must not revive a withdrawn recipe';
    SELECT * INTO STRICT detail FROM simulation.reviewer_scenario(reviewer_token,scenario_uuid);
    ASSERT NOT detail.approved AND detail.rationale IS NOT NULL;
    ASSERT NOT EXISTS(SELECT FROM simulation.reviewer_scenarios(reviewer_token) queued
        WHERE queued.scenario_id=scenario_uuid);
    RESET ROLE;
    ASSERT NOT EXISTS(SELECT FROM simulation.lesson_lab lab WHERE lab.id=scenario_uuid);
END
$test$;

ROLLBACK;
