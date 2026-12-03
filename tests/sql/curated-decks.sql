\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.dk_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.dk_other', :'other_token', true) AS other_token \gset
-- Uses the approved "qa-rbac-basics" deck and the approved qa-reader lesson
-- (cluster-hardening-1, en-US) created by the harness.
DO $test$ BEGIN
 PERFORM set_config('test.dk_edition',(SELECT edition_id::text FROM content.published_lesson
   WHERE lesson_id='qa-reader' AND locale='en-US'),true);
 PERFORM set_config('test.dk_pt',(SELECT edition_id::text FROM content.published_lesson
   WHERE lesson_id='qa-reader' AND locale='pt-BR'),true);
END $test$;

SET LOCAL ROLE web_test;
DO $test$
DECLARE owner text:=current_setting('test.dk_owner'); edition uuid:=current_setting('test.dk_edition')::uuid;
 listed jsonb; adopted jsonb;
BEGIN
 listed:=memory.lesson_decks(owner,edition);
 ASSERT listed#>>'{decks,0,deck}'='qa-rbac-basics' AND (listed#>>'{decks,0,cards}')::int=2;
 ASSERT jsonb_array_length(memory.lesson_decks(owner,current_setting('test.dk_pt')::uuid)->'decks')=0,
  'decks follow the lesson language';
 adopted:=memory.adopt_deck(owner,edition,'qa-rbac-basics');
 ASSERT (adopted->>'added')::int=2,'the first adoption copies every card';
 ASSERT (memory.adopt_deck(owner,edition,'qa-rbac-basics')->>'added')::int=0,'adopting again adds nothing';
 ASSERT (memory.lesson_decks(owner,edition)#>>'{decks,0,added}')::int=2;
 ASSERT (memory.lesson_decks(current_setting('test.dk_other'),edition)#>>'{decks,0,added}')::int=0,
  'another learner has not added it';
 ASSERT memory.adopt_deck(owner,edition,'unknown')->>'status'='not_found';
 ASSERT memory.adopt_deck('short',edition,'qa-rbac-basics')->>'status'='unauthenticated';
END $test$;
RESET ROLE;
ROLLBACK;
