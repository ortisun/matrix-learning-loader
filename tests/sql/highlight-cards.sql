\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.hc_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.hc_other', :'other_token', true) AS other_token \gset

-- An approved lesson, a highlight by the owner, and a card for each learner.
DO $test$
DECLARE owner record; other record;
BEGIN
 ASSERT has_function_privilege('web_test','workspace.link_highlight_card(text,uuid,uuid)','EXECUTE');
 INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls)
 VALUES('cks','1.37','setup-1','qa-hc',1,'en-US','Cards','Body',ARRAY['https://kubernetes.io/docs/']);
 INSERT INTO content.approval(program_id,curriculum_version,lesson_id,locale,revision,rationale)
 VALUES('cks','1.37','qa-hc','en-US',1,'Highlight card fixture');
 SELECT tenant_id,user_id INTO owner FROM identity.session WHERE token_hash=public.digest(current_setting('test.hc_owner'),'sha256');
 SELECT tenant_id,user_id INTO other FROM identity.session WHERE token_hash=public.digest(current_setting('test.hc_other'),'sha256');
 PERFORM set_config('test.hc_edition',(SELECT edition_id::text FROM content.lesson WHERE lesson_id='qa-hc'),true);
 INSERT INTO memory.card(id,tenant_id,learner_id,edition_id,question,answer,target)
 VALUES ('a0000000-0000-4000-8000-0000000000c1',owner.tenant_id,owner.user_id,current_setting('test.hc_edition')::uuid,'Q','A',0.9),
        ('a0000000-0000-4000-8000-0000000000c2',other.tenant_id,other.user_id,current_setting('test.hc_edition')::uuid,'Q','A',0.9);
END $test$;

SET LOCAL ROLE web_test;
DO $test$
DECLARE owner text:=current_setting('test.hc_owner'); other text:=current_setting('test.hc_other');
 saved jsonb; mark uuid; listed jsonb;
BEGIN
 saved:=workspace.save_highlight(owner,current_setting('test.hc_edition')::uuid,'podSelector','the ',' field','command',NULL,NULL,NULL,5::smallint);
 mark:=(saved#>>'{highlight,id}')::uuid;
 ASSERT saved#>'{highlight,card}'='null'::jsonb OR saved#>'{highlight,card}' IS NULL,'a new highlight has no card';
 ASSERT workspace.link_highlight_card(owner,mark,'a0000000-0000-4000-8000-0000000000c2')='not_found',
  'another learner''s card cannot be linked';
 ASSERT workspace.link_highlight_card(other,mark,'a0000000-0000-4000-8000-0000000000c2')='not_found',
  'another learner''s highlight cannot be linked';
 ASSERT workspace.link_highlight_card(owner,mark,'a0000000-0000-4000-8000-0000000000c1')='ok';
 listed:=workspace.lesson_highlights(owner,current_setting('test.hc_edition')::uuid);
 ASSERT listed#>>'{highlights,0,card,id}'='a0000000-0000-4000-8000-0000000000c1';
 ASSERT (listed#>>'{highlights,0,card,due}')::boolean,'a card never reviewed is due';
 ASSERT workspace.link_highlight_card('short',mark,'a0000000-0000-4000-8000-0000000000c1')='unauthenticated';
END $test$;
RESET ROLE;

-- Deleting the card clears the link.
DELETE FROM memory.card WHERE id='a0000000-0000-4000-8000-0000000000c1';
SET LOCAL ROLE web_test;
DO $test$ BEGIN
 ASSERT workspace.lesson_highlights(current_setting('test.hc_owner'),current_setting('test.hc_edition')::uuid)
   #>'{highlights,0,card}'='null'::jsonb;
END $test$;
RESET ROLE;
ROLLBACK;
