\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.visual_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.visual_other', :'other_token', true) AS other_token \gset
SELECT set_config('test.visual_other_tenant', :'other_tenant_token', true) AS other_tenant_token \gset

CREATE FUNCTION pg_temp.pause_visual_card_fixture()
RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
 IF NEW.card_id='75000000-0000-4000-8000-000000000005' THEN PERFORM pg_sleep(0.65);END IF;
 RETURN NEW;
END $$;
CREATE TRIGGER pause_visual_card_fixture BEFORE INSERT ON memory.visual_card
FOR EACH ROW EXECUTE FUNCTION pg_temp.pause_visual_card_fixture();

DO $test$
DECLARE
 owner_token text:=current_setting('test.visual_owner');
 other_token text:=current_setting('test.visual_other');
 other_tenant_token text:=current_setting('test.visual_other_tenant');
 edition uuid;text_card uuid:='75000000-0000-4000-8000-000000000001';
 visual_card_id uuid:='75000000-0000-4000-8000-000000000002';
 strict_card uuid:='75000000-0000-4000-8000-000000000003';
 invalid_card uuid:='75000000-0000-4000-8000-000000000004';
 expiring_card uuid:='75000000-0000-4000-8000-000000000005';
 quota_card uuid:='75000000-0000-4000-8000-000000000007';
 expiring_token text:=repeat('75',32);strict_attempt uuid;
 quota_index integer;quota_stored uuid;quota_cards uuid[]:=ARRAY[]::uuid[];quota_png bytea;
 original bytea:=decode('89504e470d0a1a0a01020304','hex');
 masked bytea:=decode('89504e470d0a1a0a05060708','hex');
 changed bytea:=decode('89504e470d0a1a0a090a0b0c','hex');
 oversized bytea:=decode('89504e470d0a1a0a'||repeat('00',2097145),'hex');
BEGIN
 SELECT edition_id INTO STRICT edition FROM content.approved_edition
 WHERE lesson_id='qa-reader' AND locale='pt-BR';

 ASSERT has_function_privilege('web_test',
  'memory.create_visual_card(text,uuid,uuid,text,text,text,smallint,text,integer,integer,integer,integer,integer,integer,bytea,bytea)',
  'EXECUTE');
 ASSERT has_function_privilege('web_test','memory.read_visual_face(text,uuid,boolean)','EXECUTE');
 ASSERT NOT has_function_privilege('public',
  'memory.create_visual_card(text,uuid,uuid,text,text,text,smallint,text,integer,integer,integer,integer,integer,integer,bytea,bytea)',
  'EXECUTE');
 ASSERT NOT has_function_privilege('public','memory.read_visual_face(text,uuid,boolean)','EXECUTE');
 ASSERT has_column_privilege('web_test','memory.visual_card','card_id','SELECT');
 ASSERT has_column_privilege('web_test','memory.visual_card','width','SELECT');
 ASSERT has_column_privilege('web_test','memory.visual_card','height','SELECT');
 ASSERT has_column_privilege('web_test','memory.visual_card','description','SELECT');
 ASSERT NOT has_column_privilege('web_test','memory.visual_card','original_png','SELECT');
 ASSERT NOT has_column_privilege('web_test','memory.visual_card','masked_png','SELECT');
 ASSERT NOT has_table_privilege('web_test','memory.visual_card','INSERT,UPDATE,DELETE');

 SET LOCAL ROLE web_test;
 PERFORM set_config('learning.tenant',tenant_id::text,true),set_config('learning.user',user_id::text,true)
 FROM identity.resolve_session(owner_token);
 INSERT INTO memory.card(id,edition_id,question,answer,target)
 VALUES(text_card,edition,'Ordinary question','Ordinary answer',0.90);

 ASSERT memory.create_visual_card(owner_token,edition,visual_card_id,'pt-BR','Which area is hidden?',
  'The lower-right area',90::smallint,'  Network diagram  ',100,80,60,40,20,20,original,masked)='invalid';
 ASSERT memory.create_visual_card(owner_token,edition,invalid_card,'pt-BR','Which area is hidden?',
  'The lower-right area',90::smallint,'Network diagram',100,80,0,0,100,80,original,masked)='invalid';
 ASSERT memory.create_visual_card(owner_token,edition,invalid_card,'pt-BR','Which area is hidden?',
  'The lower-right area',90::smallint,'Network diagram',100,80,90,70,20,20,original,masked)='invalid';
 ASSERT memory.create_visual_card(owner_token,edition,invalid_card,'pt-BR','Which area is hidden?',
  'The lower-right area',90::smallint,'Network diagram',100,80,60,40,20,20,oversized,masked)='invalid';
 ASSERT memory.create_visual_card(owner_token,edition,invalid_card,'pt-BR','Which area is hidden?',
  'The lower-right area',90::smallint,'Network diagram',100,80,60,40,20,20,original,oversized)='invalid';
 ASSERT memory.create_visual_card(owner_token,edition,visual_card_id,'en-US','Which area is hidden?',
  'The lower-right area',90::smallint,'Network diagram',100,80,60,40,20,20,original,masked)='not_found';
 ASSERT memory.create_visual_card('short',edition,visual_card_id,'pt-BR','Which area is hidden?',
  'The lower-right area',90::smallint,'Network diagram',100,80,60,40,20,20,original,masked)='unauthenticated';

 ASSERT memory.create_visual_card(owner_token,edition,visual_card_id,'pt-BR','Which area is hidden?',
  'The lower-right area',90::smallint,'Network diagram',100,80,60,40,20,20,original,masked)='created';
 ASSERT memory.create_visual_card(owner_token,edition,visual_card_id,'pt-BR','Which area is hidden?',
  'The lower-right area',90::smallint,'Network diagram',100,80,60,40,20,20,original,masked)='replayed';
 ASSERT memory.create_visual_card(owner_token,edition,visual_card_id,'en-US','Which area is hidden?',
  'The lower-right area',90::smallint,'Network diagram',100,80,60,40,20,20,original,masked)='conflict';
 ASSERT memory.create_visual_card(owner_token,edition,visual_card_id,'pt-BR','Which area is hidden?',
  'The lower-right area',90::smallint,'Network diagram',100,80,60,40,20,20,original,changed)='conflict';
 ASSERT memory.create_visual_card(owner_token,edition,text_card,'pt-BR','Ordinary question',
  'Ordinary answer',90::smallint,'Network diagram',100,80,60,40,20,20,original,masked)='conflict';
 ASSERT (SELECT count(*) FROM memory.card WHERE id IN(text_card,visual_card_id))=2;
 ASSERT (SELECT count(*) FROM memory.schedule WHERE id IN(text_card,visual_card_id))=2;
 ASSERT (SELECT description FROM memory.visual_card WHERE card_id=visual_card_id)='Network diagram';
 ASSERT memory.read_visual_face(owner_token,visual_card_id,false)=masked;
 ASSERT memory.read_visual_face(owner_token,visual_card_id,true)=original;

 ASSERT memory.create_visual_card(other_token,edition,visual_card_id,'pt-BR','Which area is hidden?',
  'The lower-right area',90::smallint,'Network diagram',100,80,60,40,20,20,original,masked)='conflict';
 ASSERT memory.create_visual_card(other_tenant_token,edition,visual_card_id,'pt-BR','Which area is hidden?',
  'The lower-right area',90::smallint,'Network diagram',100,80,60,40,20,20,original,masked)='conflict';
 ASSERT memory.read_visual_face(other_token,visual_card_id,false) IS NULL;
 ASSERT memory.read_visual_face(other_tenant_token,visual_card_id,true) IS NULL;
 ASSERT NOT EXISTS(SELECT FROM memory.visual_card WHERE card_id=visual_card_id);

 RESET ROLE;
 FOR quota_index IN 1..8 LOOP
  quota_stored:=gen_random_uuid();
  quota_cards:=array_append(quota_cards,quota_stored);
  quota_png:=decode('89504e470d0a1a0a'||repeat('00',
   CASE WHEN quota_index<8 THEN 2097144 ELSE 2097132 END),'hex');
  INSERT INTO memory.card(id,tenant_id,learner_id,edition_id,question,answer,target)
  SELECT quota_stored,tenant_id,user_id,edition,'Quota fixture','Quota fixture',0.90
  FROM identity.resolve_session(owner_token);
  INSERT INTO memory.visual_card(card_id,width,height,description,x,y,mask_width,mask_height,
                                 original_png,masked_png)
  VALUES(quota_stored,100,80,'Quota fixture',60,40,20,20,quota_png,quota_png);
 END LOOP;
 SET LOCAL ROLE web_test;
 ASSERT memory.create_visual_card(owner_token,edition,quota_card,'pt-BR','Quota question',
  'Quota answer',90::smallint,'Quota visual',100,80,60,40,20,20,original,masked)='quota';
 ASSERT NOT EXISTS(SELECT FROM memory.card WHERE id=quota_card);
 ASSERT NOT EXISTS(SELECT FROM memory.visual_card WHERE card_id=quota_card);
 RESET ROLE;
 ASSERT NOT EXISTS(SELECT FROM memory.card WHERE id=quota_card);
 DELETE FROM memory.card WHERE id=ANY(quota_cards);

 INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at)
 SELECT digest(expiring_token,'sha256'),tenant_id,user_id,clock_timestamp()+interval '0.4 seconds'
 FROM identity.resolve_session(owner_token);
 SET LOCAL ROLE web_test;
 ASSERT memory.create_visual_card(expiring_token,edition,expiring_card,'pt-BR','Expiring question',
  'Expiring answer',90::smallint,'Expiring visual',100,80,60,40,20,20,original,masked)='unauthenticated';
 ASSERT NOT EXISTS(SELECT FROM memory.card WHERE id=expiring_card);

 SELECT attempt_id INTO STRICT strict_attempt FROM examination.start_attempt(
  owner_token,'90000000-0000-4000-8000-000000000029') WHERE status='created';
 ASSERT memory.create_visual_card(owner_token,edition,strict_card,'pt-BR','Blocked question',
  'Blocked answer',90::smallint,'Blocked visual',100,80,60,40,20,20,original,masked)='restricted';
 ASSERT memory.read_visual_face(owner_token,visual_card_id,false) IS NULL;
 ASSERT memory.create_visual_card(other_tenant_token,edition,strict_card,'pt-BR','Blocked question',
  'Blocked answer',90::smallint,'Blocked visual',100,80,60,40,20,20,original,masked)='restricted';
 ASSERT memory.read_visual_face(other_tenant_token,visual_card_id,true) IS NULL;
 RESET ROLE;
 DELETE FROM examination.attempt WHERE id=strict_attempt;

 DELETE FROM memory.card WHERE id=visual_card_id;
 ASSERT NOT EXISTS(SELECT FROM memory.visual_card WHERE card_id=visual_card_id);
 ASSERT EXISTS(SELECT FROM memory.card WHERE id=text_card);
END
$test$;
ROLLBACK;
