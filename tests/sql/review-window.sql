BEGIN;

-- ADR 0032: a graded Kubernetes mock exam's terminal opens again only inside
-- its review window, after the worker registers a review runtime, and only
-- for its owner; ending the review closes it at once.
SET LOCAL TIME ZONE 'UTC';
SELECT set_config('test.owner_token', :'owner_token', true) AS owner_context \gset
SELECT set_config('test.foreign_token', :'foreign_token', true) AS foreign_context \gset

DO $test$
DECLARE
    owner_token text := current_setting('test.owner_token');
    foreign_token text := current_setting('test.foreign_token');
    owner_tenant uuid;
    owner_learner uuid;
    exam_attempt uuid := gen_random_uuid();
    task_attempt uuid := gen_random_uuid();
    host uuid := gen_random_uuid();
    ready_connection uuid := gen_random_uuid();
    review_connection uuid := gen_random_uuid();
    source_scenario uuid;
    source_edition uuid;
    specification jsonb;
    fingerprint bytea;
    origin text := 'https://learning.example.test';
    registered record;
    review record;
BEGIN
    SELECT s.tenant_id,s.user_id INTO STRICT owner_tenant,owner_learner
    FROM identity.resolve_session(owner_token) s;
    SELECT l.id,l.edition_id INTO source_scenario,source_edition
    FROM simulation.lesson_lab l LIMIT 1;
    -- A synthetic exam document: the attempt's provider follows its format.
    specification := jsonb_build_object('format','kubernetes-exam/v1','id','qa-review-window');
    fingerprint := digest(specification::text,'sha256');
    INSERT INTO simulation.terminal_profile VALUES(fingerprint) ON CONFLICT DO NOTHING;

    -- A graded exam attempt, inside its window, before the review runtime.
    INSERT INTO simulation.attempt(id,tenant_id,learner_id,edition_id,scenario_id,specification,state,
                                   expires_at,execution_provider)
    VALUES(exam_attempt,owner_tenant,owner_learner,source_edition,source_scenario,specification,'ready',
           clock_timestamp()+interval '10 minutes','kubernetes-exam');
    INSERT INTO simulation.terminal_runtime VALUES(exam_attempt,gen_random_uuid(),fingerprint,host,repeat('a',64));
    ASSERT simulation.terminal_deadline((SELECT a FROM simulation.attempt a WHERE a.id=exam_attempt))
        =(SELECT expires_at FROM simulation.attempt WHERE id=exam_attempt), 'a ready attempt keeps its deadline';
    -- While ready, the terminal keeps the exam deadline end to end.
    ASSERT (SELECT status FROM simulation.issue_terminal_ticket(owner_token,exam_attempt,
        digest('ready ticket','sha256'),origin))='issued';
    ASSERT EXISTS(SELECT FROM simulation.consume_terminal_ticket(digest('ready ticket','sha256'),origin,host,ready_connection)
        WHERE attempt_expires_at=(SELECT expires_at FROM simulation.attempt WHERE id=exam_attempt));
    ASSERT EXISTS(SELECT FROM simulation.renew_terminal_lease(exam_attempt,ready_connection,host)),
        'a ready attempt renews its lease';
    INSERT INTO simulation.submission(attempt_id,sealed_at,evidence,execution_provider)
    VALUES(exam_attempt,clock_timestamp(),'{}'::jsonb,'kubernetes-exam');
    UPDATE simulation.attempt SET state='capturing',submission_requested_at=clock_timestamp() WHERE id=exam_attempt;
    UPDATE simulation.attempt SET state='assessing' WHERE id=exam_attempt;
    UPDATE simulation.attempt SET state='completed',result='{"score":1,"maximum":2,"criteria":[]}'::jsonb,
        review_until=clock_timestamp()+interval '60 minutes' WHERE id=exam_attempt;

    ASSERT simulation.terminal_deadline((SELECT a FROM simulation.attempt a WHERE a.id=exam_attempt)) IS NULL,
        'no terminal before the review runtime is registered';
    ASSERT (SELECT status FROM simulation.issue_terminal_ticket(owner_token,exam_attempt,
        digest('review ticket 0','sha256'),origin))='conflict';
    SELECT * INTO review FROM simulation.my_review_window(owner_token,exam_attempt);
    ASSERT FOUND AND NOT review.opened, 'the window shows before its terminal opens';

    SELECT * INTO registered FROM simulation.register_review_runtime(exam_attempt,host,repeat('b',64),fingerprint);
    ASSERT registered.status='registered';
    ASSERT (SELECT count(*) FROM simulation.terminal_runtime WHERE attempt_id=exam_attempt)=1;
    ASSERT (SELECT generation FROM simulation.terminal_runtime r WHERE r.attempt_id=exam_attempt)=registered.generation;
    ASSERT (SELECT opened FROM simulation.my_review_window(owner_token,exam_attempt));
    ASSERT NOT EXISTS(SELECT FROM simulation.my_review_window(foreign_token,exam_attempt)), 'only the owner sees the window';

    ASSERT (SELECT status FROM simulation.issue_terminal_ticket(owner_token,exam_attempt,
        digest('review ticket 1','sha256'),origin))='issued';
    ASSERT (SELECT status FROM simulation.issue_terminal_ticket(foreign_token,exam_attempt,
        digest('review ticket 2','sha256'),origin))='not_found';
    ASSERT EXISTS(SELECT FROM simulation.consume_terminal_ticket(digest('review ticket 1','sha256'),origin,host,review_connection)
        WHERE attempt_expires_at=(SELECT review_until FROM simulation.attempt WHERE id=exam_attempt)),
        'the broker connection ends with the window';
    ASSERT EXISTS(SELECT FROM simulation.renew_terminal_lease(exam_attempt,review_connection,host)),
        'a review renews its lease';

    -- A graded single task gets no window, even with review_until set.
    ASSERT (SELECT status FROM simulation.register_review_runtime(task_attempt,host,repeat('c',64),fingerprint))='not_reviewing';

    ASSERT simulation.end_review(foreign_token,exam_attempt)='not_found';
    ASSERT simulation.end_review(owner_token,exam_attempt)='ended';
    ASSERT NOT EXISTS(SELECT FROM simulation.terminal_lease WHERE attempt_id=exam_attempt);
    ASSERT NOT EXISTS(SELECT FROM simulation.renew_terminal_lease(exam_attempt,review_connection,host)),
        'an ended review renews nothing';
    ASSERT simulation.terminal_deadline((SELECT a FROM simulation.attempt a WHERE a.id=exam_attempt)) IS NULL;
    ASSERT (SELECT status FROM simulation.issue_terminal_ticket(owner_token,exam_attempt,
        digest('review ticket 3','sha256'),origin))='conflict', 'an ended review issues nothing';
    ASSERT NOT EXISTS(SELECT FROM simulation.my_review_window(owner_token,exam_attempt));
    ASSERT simulation.end_review(owner_token,exam_attempt)='not_found', 'ending twice changes nothing';
END
$test$;
ROLLBACK;
