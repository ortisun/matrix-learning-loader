\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.prereq_author', :'author_token', true) AS author_token \gset
SELECT set_config('test.prereq_reviewer', :'reviewer_token', true) AS reviewer_token \gset
SELECT set_config('test.prereq_learner', :'learner_token', true) AS learner_token \gset
SELECT set_config('test.prereq_foreign', :'foreign_token', true) AS foreign_token \gset
SELECT set_config('test.prereq_other_membership', :'author_other_token', true) AS author_other_token \gset

DO $test$
DECLARE
    author_token text:=current_setting('test.prereq_author');
    reviewer_token text:=current_setting('test.prereq_reviewer');
    learner_token text:=current_setting('test.prereq_learner');
    foreign_token text:=current_setting('test.prereq_foreign');
    author_other_token text:=current_setting('test.prereq_other_membership');
    objective_tree jsonb:='[
      {"objective_id":"a-applied","requires":[{"objective_id":"b-median","source":"https://example.test/curriculum#median","rationale":"Interpret the median before applying it."}]},
      {"objective_id":"b-median","requires":[{"objective_id":"z-sort","source":"https://example.test/curriculum#sort","rationale":"Order the data to find its middle position."}]},
      {"objective_id":"z-sort","requires":[]}
    ]';
    empty_tree jsonb:='[{"objective_id":"a-applied","requires":[]}]';
    cycle_tree jsonb;independent_tree jsonb;
    full_result jsonb:='{"policy":"single-choice-exact/1","prompt_id":"practice-check",
      "selected_option_id":"yes","correct_option_id":"yes","score":1,"maximum":1,
      "feedback":{"outcome":"correct","message":"Correct"}}';
    actor record;other_membership record;foreign_actor record;
    program uuid;foundations uuid;middle uuid;attempt uuid;old_plan uuid:=gen_random_uuid();
    plan uuid:=gen_random_uuid();other_plan uuid:=gen_random_uuid();other_version_plan uuid:=gen_random_uuid();
    review_doc jsonb;report jsonb;digest text;new_digest text;
BEGIN
    INSERT INTO catalog.program(program_id,name,listed)
    VALUES('prerequisite-test','Synthetic statistics sequence',true) RETURNING public_id INTO program;
    INSERT INTO curriculum.inventory(program_id,version,document)
    SELECT 'prerequisite-test',version,jsonb_build_object(
        'program','prerequisite-test','version',version,'domains','[{"id":"statistics","objectives":[
          {"id":"a-applied","competency":"Interpret a distribution"},
          {"id":"b-median","competency":"Find the median"},
          {"id":"z-sort","competency":"Order values"}]}]'::jsonb)
    FROM unnest(ARRAY['1.0','2.0']) version;
    INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls)
    SELECT objective.program_id,objective.version,objective.objective_id,objective.objective_id,
           1,'en-US',objective.competency,'Synthetic curriculum lesson',ARRAY['https://example.test/curriculum']
    FROM curriculum.objective objective WHERE objective.program_id='prerequisite-test';
    INSERT INTO content.approval(program_id,curriculum_version,lesson_id,locale,revision,rationale)
    SELECT program_id,curriculum_version,lesson_id,locale,revision,'Synthetic statistics lesson'
    FROM content.lesson WHERE program_id='prerequisite-test';
    SELECT edition_id INTO STRICT foundations FROM content.lesson
    WHERE program_id='prerequisite-test' AND curriculum_version='1.0' AND lesson_id='z-sort';
    SELECT edition_id INTO STRICT middle FROM content.lesson
    WHERE program_id='prerequisite-test' AND curriculum_version='1.0' AND lesson_id='b-median';

    INSERT INTO assessment.item_version(program_id,curriculum_version,objective_id,item_id,revision,locale,
        stem,options,policy,authoritative_references)
    SELECT 'prerequisite-test','1.0',objective_id,'practice-check',1,'en-US','Which step is correct?',
           '[{"id":"yes","text":"Correct choice"},{"id":"no","text":"Incorrect choice"}]',
           'single-choice-exact/1',ARRAY['https://example.test/curriculum']
    FROM unnest(ARRAY['z-sort','b-median']) objective_id;
    INSERT INTO assessment.item_key(program_id,curriculum_version,objective_id,item_id,revision,locale,
        correct_option_id,correct_feedback,incorrect_feedback)
    SELECT program_id,curriculum_version,objective_id,item_id,revision,locale,'yes','Correct','Try again'
    FROM assessment.item_version WHERE program_id='prerequisite-test';
    INSERT INTO assessment.approval(program_id,curriculum_version,objective_id,item_id,revision,locale,reviewer,rationale)
    SELECT program_id,curriculum_version,objective_id,item_id,revision,locale,'fixture','Synthetic practice item'
    FROM assessment.item_version WHERE program_id='prerequisite-test';

    SELECT * INTO STRICT actor FROM identity.resolve_session(learner_token);
    SELECT * INTO STRICT other_membership FROM identity.resolve_session(author_other_token);
    SELECT * INTO STRICT foreign_actor FROM identity.resolve_session(foreign_token);
    ASSERT actor.user_id=other_membership.user_id AND actor.tenant_id<>other_membership.tenant_id;
    INSERT INTO identity.platform_content_reviewer(tenant_id,user_id)
    VALUES(other_membership.tenant_id,other_membership.user_id);
    ASSERT NOT has_function_privilege('web_test','curriculum.published_prerequisites(text,text)','EXECUTE');

    SET LOCAL ROLE web_test;
    ASSERT curriculum.author_store_prerequisites(reviewer_token,program,'1.0',1,objective_tree)='forbidden';
    ASSERT curriculum.reviewer_prerequisites(author_token,program,'1.0',1)->>'status'='forbidden';
    ASSERT curriculum.author_store_prerequisites(author_token,program,'unknown',1,objective_tree)='not_found';
    cycle_tree:=jsonb_set(objective_tree,'{2,requires}',
        '[{"objective_id":"a-applied","source":"https://example.test/curriculum","rationale":"Cycle"}]');
    ASSERT curriculum.author_store_prerequisites(author_token,program,'1.0',1,cycle_tree)='invalid';
    ASSERT curriculum.author_store_prerequisites(author_token,program,'1.0',1,
        jsonb_set(objective_tree,'{0,requires,0,objective_id}','"unknown"'))='invalid';
    ASSERT curriculum.author_store_prerequisites(author_token,program,'1.0',1,
        '[false]')='invalid';
    ASSERT curriculum.author_store_prerequisites(author_token,program,'1.0',1,
        jsonb_set(objective_tree,'{0,requires,0,source}','"https://user@example.test/statistics"'))='invalid';
    ASSERT curriculum.author_store_prerequisites(author_token,program,'1.0',1,
        objective_tree||jsonb_build_array(objective_tree->0))='invalid';
    ASSERT curriculum.author_store_prerequisites(author_token,program,'1.0',1,objective_tree)='created';
    ASSERT curriculum.author_store_prerequisites(author_token,program,'1.0',1,objective_tree)='replayed';
    ASSERT curriculum.author_store_prerequisites(author_token,program,'1.0',1,empty_tree)='conflict';
    ASSERT study_planner.save_daily_plan(learner_token,program,'1.0',10,'',0,old_plan,2,5,'en-US')='saved';
    report:=study_planner.read_daily_plan(learner_token,'en-US');
    ASSERT report->'plan'->'activity'->>'objective'='a-applied','unapproved prerequisites must not modify planner ranking';

    review_doc:=curriculum.reviewer_prerequisites(reviewer_token,program,'1.0',1);
    digest:=review_doc->>'digest';
    ASSERT review_doc->>'status'='found' AND review_doc->'objectives'=objective_tree
       AND review_doc->>'can_approve'='true' AND review_doc->>'approved'='false';
    ASSERT curriculum.approve_prerequisites(author_other_token,program,'1.0',1,digest,'Self review')='forbidden';
    ASSERT curriculum.approve_prerequisites(reviewer_token,program,'1.0',1,repeat('0',64),'Different digest')='conflict';
    ASSERT curriculum.approve_prerequisites(reviewer_token,program,'1.0',1,digest,'Reviewed sequence')='created';
    ASSERT curriculum.approve_prerequisites(reviewer_token,program,'1.0',1,digest,'Reviewed sequence')='replayed';
    report:=study_planner.read_daily_plan(learner_token,'en-US');
    ASSERT report->'plan'->>'id'=old_plan::text AND report->'plan'->>'activity_refreshed'='true';
    ASSERT report->'plan'->'activity'->>'objective'='z-sort'
       AND report->'plan'->'activity'->>'reason'='prerequisite',
       'transitive prerequisite before the original preferred objective';
    ASSERT report->'upcoming_inputs'->'activities'->0->>'objective_id'='b-median'
       AND report->'upcoming_inputs'->'activities'->1->>'objective_id'='a-applied';

    ASSERT study_planner.save_daily_plan(learner_token,program,'1.0',10,'',1,plan,2,5,'en-US')='saved';
    ASSERT study_planner.read_daily_plan(learner_token,'en-US')->'plan'->>'activity_refreshed'='false',
       'generation and refresh use the same ordering';
    ASSERT study_planner.save_daily_plan(foreign_token,program,'1.0',10,'',0,other_plan,2,5,'en-US')='saved';
    PERFORM set_config('learning.tenant',actor.tenant_id::text,true),
            set_config('learning.user',actor.user_id::text,true);
    attempt:=assessment.start_attempt(gen_random_uuid(),foundations,'practice-check',1);
    ASSERT assessment.record_response(attempt,'{"choice_id":"yes"}',full_result);
    ASSERT study_planner.read_daily_plan(learner_token,'en-US')->'plan'->'activity'->>'objective'='b-median';
    ASSERT study_planner.read_daily_plan(foreign_token,'en-US')->'plan'->'activity'->>'objective'='z-sort',
       'another learner cannot inherit prerequisite evidence';
    PERFORM set_config('learning.tenant',actor.tenant_id::text,true),
            set_config('learning.user',actor.user_id::text,true);
    attempt:=assessment.start_attempt(gen_random_uuid(),middle,'practice-check',1);
    ASSERT assessment.record_response(attempt,'{"choice_id":"yes"}',full_result);
    ASSERT study_planner.read_daily_plan(learner_token,'en-US')->'plan'->'activity'->>'objective'='a-applied';

    PERFORM set_config('learning.tenant',foreign_actor.tenant_id::text,true),
            set_config('learning.user',foreign_actor.user_id::text,true);
    attempt:=assessment.start_attempt(gen_random_uuid(),middle,'practice-check',1);
    ASSERT assessment.record_response(attempt,'{"choice_id":"yes"}',full_result);
    ASSERT study_planner.read_daily_plan(foreign_token,'en-US')->'plan'->'activity'->>'objective'='a-applied',
       'full credit for the intermediate stops transitive priority along that path';
    independent_tree:=jsonb_set(objective_tree,'{0,requires}',
        (objective_tree#>'{0,requires}')||
        '[{"objective_id":"z-sort","source":"https://example.test/curriculum","rationale":"Ordering has an independent role in this application."}]');
    ASSERT curriculum.author_store_prerequisites(author_token,program,'1.0',2,independent_tree)='created';
    new_digest:=curriculum.reviewer_prerequisites(reviewer_token,program,'1.0',2)->>'digest';
    ASSERT curriculum.approve_prerequisites(reviewer_token,program,'1.0',2,new_digest,'Independent relationship')='created';
    ASSERT study_planner.read_daily_plan(foreign_token,'en-US')->'plan'->'activity'->>'objective'='z-sort',
       'a separate approved path still promotes the unaddressed foundation';
    ASSERT study_planner.read_daily_plan(learner_token,'en-US')->'plan'->'activity'->>'objective'='a-applied';
    ASSERT study_planner.save_daily_plan(foreign_token,program,'2.0',10,'',1,other_version_plan,2,5,'en-US')='saved';
    ASSERT study_planner.read_daily_plan(foreign_token,'en-US')->'plan'->'activity'->>'objective'='a-applied',
       'approval never crosses curriculum versions';
    ASSERT curriculum.author_store_prerequisites(author_token,program,'1.0',3,empty_tree)='created';
    new_digest:=curriculum.reviewer_prerequisites(reviewer_token,program,'1.0',3)->>'digest';
    ASSERT digest<>new_digest;
    ASSERT curriculum.approve_prerequisites(reviewer_token,program,'1.0',3,new_digest,'Revision replaces relationships')='created';
    ASSERT curriculum.approve_prerequisites(reviewer_token,program,'1.0',1,digest,'Reviewed sequence')='replayed';
    RESET ROLE;
    ASSERT (SELECT count(*) FROM curriculum.published_prerequisites('prerequisite-test','1.0'))=0,
       'empty reviewed set supersedes prior approved relationships without deleting history';
END
$test$;
ROLLBACK;
