\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.hl_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.hl_other', :'other_token', true) AS other_token \gset

DO $test$
BEGIN
 ASSERT has_function_privilege('web_test','workspace.save_highlight(text,uuid,text,text,text,text,text,text,text,smallint)','EXECUTE');
 ASSERT has_function_privilege('web_test','workspace.change_highlight(text,uuid,text,text,text,text)','EXECUTE');
 ASSERT has_function_privilege('web_test','workspace.lesson_highlights(text,uuid)','EXECUTE');
 ASSERT has_function_privilege('web_test','workspace.highlight_library(text,text[],uuid,text,boolean,boolean,text,integer)','EXECUTE');
 ASSERT has_function_privilege('web_test','workspace.read_highlight(text,uuid)','EXECUTE');
 ASSERT NOT has_table_privilege('web_test','workspace.highlight','SELECT,INSERT,UPDATE,DELETE');
 INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls)
 VALUES('cks','1.37','cluster-hardening-1','qa-hl',1,'en-US','Highlight A','A certificate binds a name to a key.',ARRAY['https://kubernetes.io/docs/']),
       ('cks','1.37','cluster-hardening-1','qa-hl',2,'en-US','Highlight A v2','A certificate binds a name to a public key.',ARRAY['https://kubernetes.io/docs/']),
       ('cks','1.37','cluster-hardening-1','qa-hl-other',1,'en-US','Highlight B','Other lesson.',ARRAY['https://kubernetes.io/docs/']),
       ('cks','1.37','cluster-hardening-1','qa-hl-draft',1,'en-US','Draft','Draft.',ARRAY['https://kubernetes.io/docs/']);
 INSERT INTO content.approval(program_id,curriculum_version,lesson_id,locale,revision,rationale)
 VALUES('cks','1.37','qa-hl','en-US',1,'Highlight fixture'),('cks','1.37','qa-hl','en-US',2,'Highlight fixture'),
       ('cks','1.37','qa-hl-other','en-US',1,'Highlight fixture');
 PERFORM set_config('test.hl_v1',(SELECT edition_id::text FROM content.lesson WHERE lesson_id='qa-hl' AND revision=1),true);
 PERFORM set_config('test.hl_v2',(SELECT edition_id::text FROM content.lesson WHERE lesson_id='qa-hl' AND revision=2),true);
 PERFORM set_config('test.hl_b',(SELECT edition_id::text FROM content.lesson WHERE lesson_id='qa-hl-other'),true);
 PERFORM set_config('test.hl_program',(SELECT public_id::text FROM catalog.program WHERE program_id='cks'),true);
 PERFORM set_config('test.hl_draft',(SELECT edition_id::text FROM content.lesson WHERE lesson_id='qa-hl-draft'),true);
END $test$;

SET LOCAL ROLE web_test;
DO $test$
DECLARE owner text:=current_setting('test.hl_owner'); other text:=current_setting('test.hl_other');
 v1 uuid:=current_setting('test.hl_v1')::uuid; v2 uuid:=current_setting('test.hl_v2')::uuid;
 b uuid:=current_setting('test.hl_b')::uuid; result jsonb; first uuid; second uuid; library jsonb;
BEGIN
 result:=workspace.save_highlight(owner,v1,'  binds a name  ','certificate ',' to a key','concept',NULL,' ','first-section',12::smallint);
 ASSERT result->>'status'='created', result::text;
 ASSERT result#>>'{highlight,quote}'='binds a name','the passage is trimmed';
 ASSERT result#>'{highlight,note}'='null'::jsonb,'a blank note is stored as no note';
 ASSERT result#>>'{highlight,style}'='highlight' AND result#>>'{highlight,section}'='first-section'
    AND (result#>>'{highlight,position}')::int=12 AND (result#>>'{highlight,age_days}')::int=0;
 ASSERT result#>>'{highlight,edition}'=v2::text,'links point to the newest approved revision';
 ASSERT result#>>'{highlight,lesson_title}'='Highlight A v2';
 first:=(result#>>'{highlight,id}')::uuid;
 result:=workspace.save_highlight(owner,v2,'public key','a ','.','command','underline','Asymmetric pair',NULL,80::smallint);
 second:=(result#>>'{highlight,id}')::uuid;
 PERFORM workspace.save_highlight(owner,b,'Other lesson','','','doubt',NULL,NULL,NULL,NULL);
 ASSERT workspace.save_highlight(owner,v1,'x','','','purple',NULL,NULL,NULL,NULL)->>'status'='invalid','unknown category';
 ASSERT workspace.save_highlight(owner,v1,'x','','','trap','bold',NULL,NULL,NULL)->>'status'='invalid','unknown style';
 ASSERT workspace.save_highlight(owner,v1,'x','','','trap',NULL,NULL,'Bad Section',NULL)->>'status'='invalid','section must be a heading id';
 ASSERT workspace.save_highlight(owner,v1,'x','','','trap',NULL,NULL,NULL,101::smallint)->>'status'='invalid','position is a percentage';
 ASSERT workspace.save_highlight(owner,v1,'   ','','','concept',NULL,NULL,NULL,NULL)->>'status'='invalid','blank passage';
 ASSERT workspace.save_highlight(owner,v1,repeat('x',2001),'','','concept',NULL,NULL,NULL,NULL)->>'status'='invalid','passage too long';
 ASSERT workspace.save_highlight(owner,v1,'x',repeat('p',65),'','concept',NULL,NULL,NULL,NULL)->>'status'='invalid','context too long';
 ASSERT workspace.save_highlight(owner,current_setting('test.hl_draft')::uuid,'Draft','','','concept',NULL,NULL,NULL,NULL)->>'status'='not_found';
 ASSERT workspace.save_highlight('short',v1,'x','','','concept',NULL,NULL,NULL,NULL)->>'status'='unauthenticated';

 result:=workspace.lesson_highlights(owner,v1);
 ASSERT jsonb_array_length(result->'highlights')=2,'both revisions of the lesson share highlights';
 ASSERT result#>>'{highlights,0,quote}'='binds a name','the lesson lists highlights in reading order';
 ASSERT jsonb_array_length(workspace.lesson_highlights(owner,b)->'highlights')=1;
 ASSERT jsonb_array_length(workspace.lesson_highlights(other,v1)->'highlights')=0,'highlights are private';

 ASSERT workspace.change_highlight(other,first,'update','trap',NULL,'stolen')->>'status'='not_found';
 ASSERT workspace.change_highlight(other,first,'remove',NULL,NULL,NULL)->>'status'='not_found';
 result:=workspace.change_highlight(owner,first,'update','trap','underline','Subject and key');
 ASSERT result->>'status'='updated' AND result#>>'{highlight,category}'='trap'
    AND result#>>'{highlight,style}'='underline' AND result#>>'{highlight,note}'='Subject and key';
 result:=workspace.change_highlight(owner,first,'update',NULL,NULL,NULL);
 ASSERT result#>>'{highlight,category}'='trap' AND result#>>'{highlight,style}'='underline'
    AND result#>'{highlight,note}'='null'::jsonb,
    'NULL category and style keep them and an empty note clears it';
 ASSERT workspace.change_highlight(owner,first,'update','purple',NULL,NULL)->>'status'='invalid';
 ASSERT workspace.change_highlight(owner,first,'update',NULL,'bold',NULL)->>'status'='invalid';
 ASSERT workspace.change_highlight(owner,first,'archive',NULL,NULL,NULL)->>'status'='invalid';

 library:=workspace.highlight_library(owner,NULL,NULL,NULL,false,false,'recent',500);
 ASSERT (library->>'total')::int=3 AND (library->>'due')::int=3 AND (library->>'lessons')::int=2, library::text;
 ASSERT library#>>'{highlights,0,quote}'='Other lesson','recent order puts the newest first';
 ASSERT library->'categories'='{"concept":0,"command":1,"trap":1,"doubt":1}'::jsonb, library->>'categories';
 ASSERT jsonb_array_length(library->'programs')=1 AND (library#>>'{programs,0,count}')::int=3;
 library:=workspace.highlight_library(owner,ARRAY['trap','doubt'],NULL,NULL,false,false,'category',500);
 ASSERT jsonb_array_length(library->'highlights')=2 AND library#>>'{highlights,0,category}'='trap',
    'several categories filter together and sort by meaning';
 ASSERT (library#>>'{categories,command}')::int=1,'counts ignore the category filter';
 library:=workspace.highlight_library(owner,NULL,NULL,NULL,false,false,'lesson',500);
 ASSERT library#>>'{highlights,0,quote}'='binds a name' AND library#>>'{highlights,1,quote}'='public key',
    'lesson order follows the position in the lesson';
 ASSERT jsonb_array_length(workspace.highlight_library(owner,NULL,NULL,NULL,true,false,'recent',500)->'highlights')=1,
    'only highlights with a note';
 ASSERT jsonb_array_length(workspace.highlight_library(owner,NULL,
    current_setting('test.hl_program')::uuid,NULL,false,false,'recent',500)->'highlights')=3;
 ASSERT jsonb_array_length(workspace.highlight_library(owner,NULL,gen_random_uuid(),NULL,false,false,'recent',500)
    ->'highlights')=0,'a program filter narrows to that track';
 ASSERT jsonb_array_length(workspace.highlight_library(owner,NULL,NULL,'asymmetric',false,false,'recent',500)->'highlights')=1,
    'search covers notes, case-insensitively';
 ASSERT jsonb_array_length(workspace.highlight_library(owner,NULL,NULL,'%',false,false,'recent',500)->'highlights')=0,
    'search wildcards are literal';
 ASSERT workspace.highlight_library(owner,NULL,NULL,NULL,false,false,'sideways',500)->>'status'='invalid';
 ASSERT (workspace.highlight_library(other,NULL,NULL,NULL,false,false,'recent',500)->>'total')::int=0;

 result:=workspace.change_highlight(owner,second,'review',NULL,NULL,NULL);
 ASSERT result->>'status'='reviewed' AND (result#>>'{highlight,review_count}')::int=1;
 library:=workspace.highlight_library(owner,NULL,NULL,NULL,false,true,'recent',500);
 ASSERT (library->>'due')::int=2 AND jsonb_array_length(library->'highlights')=2,
    'a reviewed highlight leaves the due list';
 ASSERT workspace.read_highlight(owner,second)->>'quote'='public key';
 ASSERT workspace.read_highlight(other,second) IS NULL;

 ASSERT workspace.change_highlight(owner,second,'remove',NULL,NULL,NULL)->>'status'='removed';
 ASSERT workspace.change_highlight(owner,second,'remove',NULL,NULL,NULL)->>'status'='not_found';
END $test$;
RESET ROLE;

-- Review intervals grow 1, 2, 4 ... days.
DO $test$
DECLARE mark workspace.highlight;
BEGIN
 SELECT * INTO STRICT mark FROM workspace.highlight WHERE quote='binds a name';
 mark.review_count:=1; mark.last_reviewed_at:=clock_timestamp()-interval '23 hours';
 ASSERT NOT workspace.highlight_due(mark);
 mark.last_reviewed_at:=clock_timestamp()-interval '25 hours';
 ASSERT workspace.highlight_due(mark);
 mark.review_count:=3; mark.last_reviewed_at:=clock_timestamp()-interval '3 days';
 ASSERT NOT workspace.highlight_due(mark);
 mark.review_count:=30; mark.last_reviewed_at:=clock_timestamp()-interval '129 days';
 ASSERT workspace.highlight_due(mark),'the interval stops growing at 128 days';
END $test$;

-- A closed-book exam hides highlights and blocks changes.
DO $test$
DECLARE auth record;
BEGIN
 SELECT * INTO STRICT auth FROM identity.resolve_session(current_setting('test.hl_owner'));
 INSERT INTO examination.attempt(id,blueprint_id,tenant_id,learner_id,title,locale,duration_seconds,scoring_policy,
  started_at,deadline_at,access_profile)
 SELECT gen_random_uuid(),b.id,auth.tenant_id,auth.user_id,b.title,b.locale,b.duration_seconds,b.scoring_policy,
  clock_timestamp(),clock_timestamp()+interval '1 minute','strict-theory-closed-book/1'
 FROM examination.blueprint b WHERE b.id='90000000-0000-4000-8000-000000000029';
END $test$;
SET LOCAL ROLE web_test;
DO $test$
DECLARE owner text:=current_setting('test.hl_owner');
BEGIN
 ASSERT workspace.lesson_highlights(owner,current_setting('test.hl_v1')::uuid)->>'status'='restricted';
 ASSERT workspace.highlight_library(owner,NULL,NULL,NULL,false,false,'recent',10)->>'status'='restricted';
 ASSERT workspace.save_highlight(owner,current_setting('test.hl_v1')::uuid,'x','','','concept',NULL,NULL,NULL,NULL)->>'status'='restricted';
 ASSERT workspace.read_highlight(owner,(SELECT NULL::uuid)) IS NULL;
END $test$;
RESET ROLE;

ROLLBACK;
