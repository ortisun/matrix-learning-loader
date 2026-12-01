BEGIN;

ALTER TABLE examination.blueprint
ADD COLUMN objective_minimum_bps smallint
CHECK(objective_minimum_bps BETWEEN 1 AND 10000);

-- Released blueprint configuration is trusted by the submitted-result view.
-- Replacing the trigger function preserves its OID and all prior rules while
-- making the optional objective threshold part of the immutable identity.
CREATE OR REPLACE FUNCTION examination.protect_released_blueprint()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $f$
BEGIN
 IF EXISTS(SELECT FROM examination.blueprint_release r WHERE r.blueprint_id=OLD.id) THEN
  IF TG_OP='DELETE' THEN RAISE EXCEPTION 'released examination blueprints cannot be deleted' USING ERRCODE='55000'; END IF;
  IF NEW.id IS DISTINCT FROM OLD.id OR NEW.program_id IS DISTINCT FROM OLD.program_id
   OR NEW.curriculum_version IS DISTINCT FROM OLD.curriculum_version OR NEW.locale IS DISTINCT FROM OLD.locale
   OR NEW.title IS DISTINCT FROM OLD.title OR NEW.duration_seconds IS DISTINCT FROM OLD.duration_seconds
   OR NEW.scoring_policy IS DISTINCT FROM OLD.scoring_policy OR NEW.access_profile IS DISTINCT FROM OLD.access_profile
   OR NEW.objective_minimum_bps IS DISTINCT FROM OLD.objective_minimum_bps
  THEN RAISE EXCEPTION 'released examination blueprint identity is immutable' USING ERRCODE='55000'; END IF;
 END IF;
 RETURN CASE WHEN TG_OP='DELETE' THEN OLD ELSE NEW END;
END $f$;

-- This is a deliberately restricted package-import operation. Deployment
-- grants EXECUTE only to its trusted importer; browser roles receive no raw
-- table authority and no access to this function.
CREATE FUNCTION examination.store_blueprint_draft(
 requested_id uuid,requested_program text,requested_curriculum text,
 requested_locale text,requested_title text,requested_duration integer,
 requested_minimum smallint,requested_items jsonb
)
RETURNS text LANGUAGE plpgsql VOLATILE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $f$
DECLARE
 item_count integer;
 matched_count integer;
 inserted_count integer;
 inserted_id uuid;
 stored examination.blueprint%ROWTYPE;
 stored_items jsonb;
BEGIN
 IF requested_id IS NULL OR requested_id='00000000-0000-0000-0000-000000000000'
  OR requested_program IS NULL OR requested_program=''
  OR requested_curriculum IS NULL OR requested_curriculum=''
  OR requested_locale IS NULL OR requested_title IS NULL
  OR requested_duration IS NULL
  OR (requested_minimum IS NOT NULL AND requested_minimum NOT BETWEEN 1 AND 10000)
  OR jsonb_typeof(requested_items) IS DISTINCT FROM 'array'
 THEN RETURN 'invalid'; END IF;

 item_count:=jsonb_array_length(requested_items);
 IF item_count NOT BETWEEN 1 AND 50 THEN RETURN 'invalid'; END IF;

 IF EXISTS(
  SELECT FROM jsonb_array_elements(requested_items) entry(item)
  WHERE jsonb_typeof(item) IS DISTINCT FROM 'object'
 ) THEN RETURN 'invalid'; END IF;

 IF EXISTS(
  SELECT FROM jsonb_array_elements(requested_items) entry(item)
  WHERE (SELECT count(*) FROM jsonb_object_keys(item))<>3
   OR jsonb_typeof(item->'objective_id') IS DISTINCT FROM 'string'
   OR jsonb_typeof(item->'item_id') IS DISTINCT FROM 'string'
   OR jsonb_typeof(item->'revision') IS DISTINCT FROM 'number'
   OR item->>'objective_id'=''
   OR item->>'item_id'=''
   OR item->>'revision' !~ '^[1-9][0-9]{0,9}$'
 ) THEN RETURN 'invalid'; END IF;

 IF EXISTS(
  SELECT FROM jsonb_array_elements(requested_items) entry(item)
  WHERE (item->>'revision')::numeric>2147483647
 ) THEN RETURN 'invalid'; END IF;

 IF (
  SELECT count(DISTINCT (item->>'objective_id',item->>'item_id',item->>'revision'))
  FROM jsonb_array_elements(requested_items) entry(item)
 )<>item_count THEN RETURN 'invalid'; END IF;

 SELECT count(*) INTO matched_count
 FROM jsonb_array_elements(requested_items) entry(item)
 JOIN assessment.item_version version
   ON version.program_id=requested_program
  AND version.curriculum_version=requested_curriculum
  AND version.locale=requested_locale
  AND version.objective_id=item->>'objective_id'
  AND version.item_id=item->>'item_id'
  AND version.revision=(item->>'revision')::integer;
 IF matched_count<>item_count THEN RETURN 'invalid'; END IF;

 BEGIN
  INSERT INTO examination.blueprint(
   id,program_id,curriculum_version,locale,title,duration_seconds,
   objective_minimum_bps
  ) VALUES (
   requested_id,requested_program,requested_curriculum,requested_locale,
   requested_title,requested_duration,requested_minimum
  )
  ON CONFLICT(id) DO NOTHING
  RETURNING id INTO inserted_id;

  IF inserted_id IS NOT NULL THEN
   INSERT INTO examination.blueprint_item(blueprint_id,ordinal,item_uuid)
   SELECT requested_id,entry.ordinal::integer,version.item_uuid
   FROM jsonb_array_elements(requested_items) WITH ORDINALITY entry(item,ordinal)
   JOIN assessment.item_version version
     ON version.program_id=requested_program
    AND version.curriculum_version=requested_curriculum
    AND version.locale=requested_locale
    AND version.objective_id=entry.item->>'objective_id'
    AND version.item_id=entry.item->>'item_id'
    AND version.revision=(entry.item->>'revision')::integer
   ORDER BY entry.ordinal;
   GET DIAGNOSTICS inserted_count=ROW_COUNT;
   IF inserted_count<>item_count THEN
    RAISE EXCEPTION 'blueprint recipe changed during import' USING ERRCODE='P0065';
   END IF;
   RETURN 'created';
  END IF;

  -- The conflicting insert serializes creators of the same UUID. Lock the
  -- authoritative parent before comparing its immutable recipe.
  SELECT blueprint.* INTO stored
  FROM examination.blueprint blueprint
  WHERE blueprint.id=requested_id
  FOR UPDATE;
  IF NOT FOUND THEN RETURN 'conflict'; END IF;

  SELECT jsonb_agg(jsonb_build_object(
   'objective_id',version.objective_id,
   'item_id',version.item_id,
   'revision',version.revision
  ) ORDER BY recipe.ordinal)
  INTO stored_items
  FROM examination.blueprint_item recipe
  JOIN assessment.item_version version ON version.item_uuid=recipe.item_uuid
  WHERE recipe.blueprint_id=requested_id;

  IF stored.program_id=requested_program
   AND stored.curriculum_version=requested_curriculum
   AND stored.locale=requested_locale
   AND stored.title=requested_title
   AND stored.duration_seconds=requested_duration
   AND stored.objective_minimum_bps IS NOT DISTINCT FROM requested_minimum
   AND stored.scoring_policy='fixed-single-choice-sum/1'
   AND stored.access_profile='timed-practice/1'
   AND stored_items=requested_items
  THEN RETURN 'replayed'; END IF;
  RETURN 'conflict';
 EXCEPTION
  WHEN check_violation OR foreign_key_violation OR not_null_violation THEN
   RETURN 'invalid';
  WHEN SQLSTATE 'P0065' THEN RETURN 'invalid';
 END;
END $f$;

-- Preserve the existing signature, return type, ACL and authorization path.
-- Only a submitted result that survived that scoped read is decorated; the
-- grader-owned result stored on examination.attempt is never changed.
CREATE OR REPLACE FUNCTION examination.read_attempt_with_completion(
 session_token text,requested_attempt uuid
)
RETURNS TABLE(title text,locale text,remaining_seconds integer,state text,items jsonb,result jsonb,
 access_profile text,completion_source text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE viewed record; source text; minimum_bps smallint; visible_result jsonb;
BEGIN
 SELECT * INTO viewed FROM examination.read_attempt_with_profile(session_token,requested_attempt);
 IF NOT FOUND THEN RETURN; END IF;
 visible_result:=viewed.result;
 IF viewed.state='submitted' THEN
  SELECT attempt.completion_source,blueprint.objective_minimum_bps
  INTO source,minimum_bps
  FROM examination.attempt attempt
  JOIN examination.blueprint blueprint ON blueprint.id=attempt.blueprint_id
  WHERE attempt.id=requested_attempt;
  IF minimum_bps IS NOT NULL THEN
   visible_result:=visible_result||jsonb_build_object('objective_minimum_bps',minimum_bps);
  END IF;
 END IF;
 RETURN QUERY SELECT viewed.title,viewed.locale,viewed.remaining_seconds,viewed.state,
  viewed.items,visible_result,viewed.access_profile,source;
END $f$;

REVOKE ALL ON FUNCTION examination.store_blueprint_draft(
 uuid,text,text,text,text,integer,smallint,jsonb
) FROM PUBLIC;
REVOKE ALL ON FUNCTION examination.read_attempt_with_completion(text,uuid) FROM PUBLIC;

COMMIT;
