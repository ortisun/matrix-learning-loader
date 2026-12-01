\set ON_ERROR_STOP on
BEGIN;

CREATE ROLE exam_objective_import_test NOLOGIN;
GRANT USAGE ON SCHEMA examination TO exam_objective_import_test;
GRANT EXECUTE ON FUNCTION examination.store_blueprint_draft(
    uuid,text,text,text,text,integer,smallint,jsonb
) TO exam_objective_import_test;

CREATE ROLE exam_objective_web_test NOLOGIN;
GRANT USAGE ON SCHEMA examination TO exam_objective_web_test;
GRANT EXECUTE ON FUNCTION examination.start_attempt(text,uuid),
    examination.save_answer(text,uuid,integer,integer,text,boolean),
    examination.read_attempt_with_completion(text,uuid)
TO exam_objective_web_test;

DO $test$
BEGIN
    ASSERT NOT has_function_privilege(
        'public',
        'examination.store_blueprint_draft(uuid,text,text,text,text,integer,smallint,jsonb)',
        'EXECUTE'
    );
    ASSERT NOT has_function_privilege(
        'exam_objective_web_test',
        'examination.store_blueprint_draft(uuid,text,text,text,text,integer,smallint,jsonb)',
        'EXECUTE'
    );
    ASSERT NOT has_table_privilege(
        'exam_objective_import_test','examination.blueprint','INSERT'
    );
    ASSERT NOT has_table_privilege(
        'exam_objective_import_test','examination.blueprint_item','INSERT'
    );
END
$test$;

INSERT INTO catalog.program(program_id,name,listed) VALUES
    ('objective-exam','Objective examination fixture',true),
    ('objective-exam-other','Other objective examination fixture',false);

INSERT INTO curriculum.inventory(program_id,version,document) VALUES
('objective-exam','1','{
  "program":"objective-exam","version":"1","domains":[{
    "id":"objective-domain","objectives":[
      {"id":"objective-a","competency":"First objective"},
      {"id":"objective-b","competency":"Second objective"}
    ]
  }]
}'),
('objective-exam','2','{
  "program":"objective-exam","version":"2","domains":[{
    "id":"objective-domain","objectives":[
      {"id":"objective-a","competency":"First objective v2"}
    ]
  }]
}'),
('objective-exam-other','1','{
  "program":"objective-exam-other","version":"1","domains":[{
    "id":"objective-domain","objectives":[
      {"id":"objective-a","competency":"Other program objective"}
    ]
  }]
}');

INSERT INTO assessment.item_version(
    program_id,curriculum_version,objective_id,item_id,revision,locale,
    stem,options,policy,authoritative_references
) VALUES
('objective-exam','1','objective-a','question-a',1,'en-US','Question one',
 '[{"id":"a","text":"A"},{"id":"b","text":"B"}]',
 'single-choice-exact/1',ARRAY['https://example.test/objective-a']),
('objective-exam','1','objective-b','question-b',2,'en-US','Question two',
 '[{"id":"a","text":"A"},{"id":"b","text":"B"}]',
 'single-choice-exact/1',ARRAY['https://example.test/objective-b']),
('objective-exam','1','objective-a','portuguese-only',1,'pt-BR','Pergunta',
 '[{"id":"a","text":"A"},{"id":"b","text":"B"}]',
 'single-choice-exact/1',ARRAY['https://example.test/portuguese']),
('objective-exam','2','objective-a','version-two-only',1,'en-US','Version two',
 '[{"id":"a","text":"A"},{"id":"b","text":"B"}]',
 'single-choice-exact/1',ARRAY['https://example.test/version-two']),
('objective-exam-other','1','objective-a','other-program-only',1,'en-US','Other program',
 '[{"id":"a","text":"A"},{"id":"b","text":"B"}]',
 'single-choice-exact/1',ARRAY['https://example.test/other-program']);

INSERT INTO assessment.item_key(
    program_id,curriculum_version,objective_id,item_id,revision,locale,
    correct_option_id,correct_feedback,incorrect_feedback
)
SELECT program_id,curriculum_version,objective_id,item_id,revision,locale,
       CASE WHEN item_id='question-b' THEN 'b' ELSE 'a' END,
       'Correct feedback','Incorrect feedback'
FROM assessment.item_version
WHERE program_id IN ('objective-exam','objective-exam-other');

SET LOCAL ROLE exam_objective_import_test;
DO $test$
DECLARE
    configured_id uuid := '65000000-0000-4000-8000-000000000001';
    plain_id uuid := '65000000-0000-4000-8000-000000000002';
    recipe jsonb := '[
      {"objective_id":"objective-a","item_id":"question-a","revision":1},
      {"objective_id":"objective-b","item_id":"question-b","revision":2}
    ]';
    changed jsonb;
BEGIN
    ASSERT examination.store_blueprint_draft(
        configured_id,'objective-exam','1','en-US','Configured objective examination',
        1800,6667::smallint,recipe
    )='created';
    ASSERT examination.store_blueprint_draft(
        configured_id,'objective-exam','1','en-US','Configured objective examination',
        1800,6667::smallint,recipe
    )='replayed';
    ASSERT examination.store_blueprint_draft(
        plain_id,'objective-exam','1','en-US','Plain examination',
        1800,NULL,recipe
    )='created';

    ASSERT examination.store_blueprint_draft(
        configured_id,'objective-exam','1','en-US','Configured objective examination',
        1800,6666::smallint,recipe
    )='conflict';
    ASSERT examination.store_blueprint_draft(
        configured_id,'objective-exam','1','en-US','Configured objective examination',
        1800,6667::smallint,jsonb_build_array(recipe->1,recipe->0)
    )='conflict';

    ASSERT examination.store_blueprint_draft(
        '65000000-0000-4000-8000-000000000010',
        'objective-exam','1','en-US','Duplicate recipe',1800,5000::smallint,
        jsonb_build_array(recipe->0,recipe->0)
    )='invalid';
    ASSERT examination.store_blueprint_draft(
        '00000000-0000-0000-0000-000000000000',
        'objective-exam','1','en-US','Zero identifier',1800,5000::smallint,recipe
    )='invalid';
    ASSERT examination.store_blueprint_draft(
        '65000000-0000-4000-8000-000000000011',
        'objective-exam','1','en-US','Extra recipe key',1800,5000::smallint,
        jsonb_set(recipe,'{0,extra}','true'::jsonb)
    )='invalid';
    ASSERT examination.store_blueprint_draft(
        '65000000-0000-4000-8000-000000000012',
        'objective-exam','1','en-US','Missing recipe item',1800,5000::smallint,
        '[{"objective_id":"objective-a","item_id":"missing","revision":1}]'
    )='invalid';
    ASSERT examination.store_blueprint_draft(
        '65000000-0000-4000-8000-000000000013',
        'objective-exam','1','en-US','Wrong locale item',1800,5000::smallint,
        '[{"objective_id":"objective-a","item_id":"portuguese-only","revision":1}]'
    )='invalid';
    ASSERT examination.store_blueprint_draft(
        '65000000-0000-4000-8000-000000000014',
        'objective-exam','1','en-US','Wrong curriculum item',1800,5000::smallint,
        '[{"objective_id":"objective-a","item_id":"version-two-only","revision":1}]'
    )='invalid';
    ASSERT examination.store_blueprint_draft(
        '65000000-0000-4000-8000-000000000015',
        'objective-exam','1','en-US','Wrong program item',1800,5000::smallint,
        '[{"objective_id":"objective-a","item_id":"other-program-only","revision":1}]'
    )='invalid';
    ASSERT examination.store_blueprint_draft(
        '65000000-0000-4000-8000-000000000016',
        'objective-exam','1','en-US','Invalid minimum',1800,0::smallint,recipe
    )='invalid';
    ASSERT examination.store_blueprint_draft(
        '65000000-0000-4000-8000-000000000017',
        'objective-exam','1','en-US','Invalid minimum',1800,10001::smallint,recipe
    )='invalid';
    ASSERT examination.store_blueprint_draft(
        '65000000-0000-4000-8000-000000000018',
        'objective-exam','1','en-US','Scalar recipe entry',1800,5000::smallint,
        '["not-an-item-reference"]'
    )='invalid';
END
$test$;
RESET ROLE;

DO $test$
BEGIN
    ASSERT (SELECT (objective_minimum_bps,available,scoring_policy)=
                   (6667::smallint,false,'fixed-single-choice-sum/1')
            FROM examination.blueprint
            WHERE id='65000000-0000-4000-8000-000000000001');
    ASSERT (SELECT objective_minimum_bps IS NULL AND NOT available
            FROM examination.blueprint
            WHERE id='65000000-0000-4000-8000-000000000002');
    ASSERT (SELECT array_agg(item.item_id ORDER BY recipe.ordinal)=
                   ARRAY['question-a','question-b']
            FROM examination.blueprint_item recipe
            JOIN assessment.item_version item ON item.item_uuid=recipe.item_uuid
            WHERE recipe.blueprint_id='65000000-0000-4000-8000-000000000001');
    ASSERT NOT EXISTS (
        SELECT FROM examination.blueprint
        WHERE id BETWEEN '65000000-0000-4000-8000-000000000010'
                     AND '65000000-0000-4000-8000-000000000018'
    ), 'invalid commands must not leave parent or recipe rows';
END
$test$;

UPDATE examination.blueprint SET available=true
WHERE id IN ('65000000-0000-4000-8000-000000000001',
             '65000000-0000-4000-8000-000000000002');

-- Import replay neither changes the operator-controlled release nor needs
-- approved questions. The existing start gate still rejects unapproved refs.
SET LOCAL ROLE exam_objective_import_test;
DO $test$
BEGIN
    ASSERT examination.store_blueprint_draft(
        '65000000-0000-4000-8000-000000000001',
        'objective-exam','1','en-US','Configured objective examination',1800,6667::smallint,
        '[
          {"objective_id":"objective-a","item_id":"question-a","revision":1},
          {"objective_id":"objective-b","item_id":"question-b","revision":2}
        ]'
    )='replayed';
END
$test$;
RESET ROLE;

DO $test$
BEGIN
    BEGIN
        UPDATE examination.blueprint SET objective_minimum_bps=7000
        WHERE id='65000000-0000-4000-8000-000000000001';
        RAISE EXCEPTION 'released objective minimum changed';
    EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;
    END;
    ASSERT (SELECT available FROM examination.blueprint
            WHERE id='65000000-0000-4000-8000-000000000001');
END
$test$;

DO $test$
BEGIN
    INSERT INTO identity.membership(tenant_id,user_id) VALUES
        ('65100000-0000-4000-8000-000000000001',
         '65200000-0000-4000-8000-000000000001'),
        ('65100000-0000-4000-8000-000000000001',
         '65200000-0000-4000-8000-000000000002');
    INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at) VALUES
        (digest(repeat('65',32),'sha256'),
         '65100000-0000-4000-8000-000000000001',
         '65200000-0000-4000-8000-000000000001',clock_timestamp()+interval '1 hour'),
        (digest(repeat('66',32),'sha256'),
         '65100000-0000-4000-8000-000000000001',
         '65200000-0000-4000-8000-000000000002',clock_timestamp()+interval '1 hour');
END
$test$;

SET LOCAL ROLE exam_objective_web_test;
DO $test$
DECLARE started record;
BEGIN
    SELECT * INTO STRICT started FROM examination.start_attempt(
        repeat('65',32),'65000000-0000-4000-8000-000000000001'
    );
    ASSERT started.status='invalid' AND started.attempt_id IS NULL,
           'release must not bypass the existing approval gate';
END
$test$;
RESET ROLE;

INSERT INTO assessment.approval(
    program_id,curriculum_version,objective_id,item_id,revision,locale,rationale
)
SELECT program_id,curriculum_version,objective_id,item_id,revision,locale,
       'Objective examination fixture approval'
FROM assessment.item_version
WHERE program_id='objective-exam' AND curriculum_version='1'
  AND locale='en-US' AND item_id IN ('question-a','question-b');

SET LOCAL ROLE exam_objective_web_test;
DO $test$
DECLARE
    configured record;
    plain record;
    viewed record;
BEGIN
    SELECT * INTO STRICT configured FROM examination.start_attempt(
        repeat('65',32),'65000000-0000-4000-8000-000000000001'
    );
    ASSERT configured.status='created';
    SELECT * INTO STRICT plain FROM examination.start_attempt(
        repeat('65',32),'65000000-0000-4000-8000-000000000002'
    );
    ASSERT plain.status='created';
    ASSERT examination.save_answer(
        repeat('65',32),configured.attempt_id,1,0,'a',false
    )='saved';
    ASSERT examination.save_answer(
        repeat('65',32),plain.attempt_id,1,0,'a',false
    )='saved';
    SELECT * INTO STRICT viewed FROM examination.read_attempt_with_completion(
        repeat('65',32),configured.attempt_id
    );
    ASSERT viewed.state='active' AND viewed.result IS NULL;
    PERFORM set_config('test.objective_configured_attempt',configured.attempt_id::text,true);
    PERFORM set_config('test.objective_plain_attempt',plain.attempt_id::text,true);
END
$test$;
RESET ROLE;

DO $test$
DECLARE
    raw_result jsonb := '{
      "score":1,"maximum":2,"items":[
        {"ordinal":1,"stem":"Question one","selected":"A","correct":"A","earned":1,"feedback":"Correct feedback"},
        {"ordinal":2,"stem":"Question two","selected":null,"correct":"B","earned":0,"feedback":null}
      ]
    }';
BEGIN
    UPDATE examination.attempt
    SET state='submitted',result=raw_result,submitted_at=clock_timestamp()
    WHERE id IN (current_setting('test.objective_configured_attempt')::uuid,
                 current_setting('test.objective_plain_attempt')::uuid);
    ASSERT (SELECT result=raw_result FROM examination.attempt
            WHERE id=current_setting('test.objective_configured_attempt')::uuid),
           'the immutable grading outcome must remain undecorated';
END
$test$;

SET LOCAL ROLE exam_objective_web_test;
DO $test$
DECLARE
    configured_view record;
    plain_view record;
    raw_result jsonb := '{
      "score":1,"maximum":2,"items":[
        {"ordinal":1,"stem":"Question one","selected":"A","correct":"A","earned":1,"feedback":"Correct feedback"},
        {"ordinal":2,"stem":"Question two","selected":null,"correct":"B","earned":0,"feedback":null}
      ]
    }';
BEGIN
    SELECT * INTO STRICT configured_view
    FROM examination.read_attempt_with_completion(
        repeat('65',32),current_setting('test.objective_configured_attempt')::uuid
    );
    ASSERT configured_view.result=raw_result||'{"objective_minimum_bps":6667}'::jsonb;
    ASSERT configured_view.result-'objective_minimum_bps'=raw_result;

    SELECT * INTO STRICT plain_view
    FROM examination.read_attempt_with_completion(
        repeat('65',32),current_setting('test.objective_plain_attempt')::uuid
    );
    ASSERT plain_view.result=raw_result
       AND NOT (plain_view.result ? 'objective_minimum_bps');

    ASSERT NOT EXISTS (
        SELECT FROM examination.read_attempt_with_completion(
            repeat('66',32),current_setting('test.objective_configured_attempt')::uuid
        )
    ), 'objective configuration must not weaken attempt ownership';
END
$test$;
RESET ROLE;

ROLLBACK;
