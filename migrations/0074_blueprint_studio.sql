BEGIN;

ALTER TABLE examination.blueprint
ADD COLUMN visibility_version bigint NOT NULL DEFAULT 0
CHECK(visibility_version>=0);

-- Availability is a manually controlled projection. Every writer participates
-- in the same optimistic-concurrency token, including existing operator SQL.
CREATE FUNCTION examination.advance_blueprint_visibility_version()
RETURNS trigger LANGUAGE plpgsql
SET search_path=pg_catalog,pg_temp AS $f$
BEGIN
 IF TG_OP='INSERT' THEN
  NEW.visibility_version:=0;
 ELSIF NEW.available IS DISTINCT FROM OLD.available THEN
  NEW.visibility_version:=OLD.visibility_version+1;
 ELSE
  NEW.visibility_version:=OLD.visibility_version;
 END IF;
 RETURN NEW;
END $f$;

CREATE TRIGGER advance_blueprint_visibility_version
BEFORE INSERT OR UPDATE ON examination.blueprint
FOR EACH ROW EXECUTE FUNCTION examination.advance_blueprint_visibility_version();

-- The request UUID is also the blueprint UUID. Keeping the exact public scope,
-- ordered item UUIDs and actor membership makes a replay distinguishable from
-- an unrelated CLI import that happened to use the same blueprint UUID.
CREATE TABLE examination.browser_blueprint_author_event (
 request_id uuid PRIMARY KEY,
 blueprint_id uuid NOT NULL UNIQUE
  REFERENCES examination.blueprint(id),
 program_id text NOT NULL REFERENCES catalog.program(program_id),
 program_uuid uuid NOT NULL,
 curriculum_version text NOT NULL,
 locale text NOT NULL CHECK(locale IN ('en-US','pt-BR')),
 title text NOT NULL,
 duration_seconds integer NOT NULL,
 access_profile text NOT NULL CHECK(
  access_profile IN ('timed-practice/1','strict-theory-closed-book/1')
 ),
 objective_minimum_bps smallint,
 item_uuids uuid[] NOT NULL,
 actor_tenant_id uuid NOT NULL,
 actor_user_id uuid NOT NULL,
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 CHECK(request_id=blueprint_id),
 CHECK(cardinality(item_uuids) BETWEEN 1 AND 50)
);

CREATE TABLE examination.blueprint_visibility_event (
 request_id uuid PRIMARY KEY,
 blueprint_id uuid NOT NULL REFERENCES examination.blueprint(id),
 program_id text NOT NULL REFERENCES catalog.program(program_id),
 program_uuid uuid NOT NULL,
 expected_version bigint NOT NULL CHECK(expected_version>=0),
 previous_available boolean NOT NULL,
 new_available boolean NOT NULL CHECK(new_available<>previous_available),
 visibility_version bigint NOT NULL CHECK(visibility_version=expected_version+1),
 actor_tenant_id uuid NOT NULL,
 actor_user_id uuid NOT NULL,
 rationale text NOT NULL CHECK(
  length(rationale)<=2000
  AND length(btrim(rationale,E' \t\n\r\v\f'))>0
 ),
 recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 UNIQUE(blueprint_id,visibility_version)
);

-- Audit attribution deliberately has no membership foreign key. Removing an
-- account must not erase who made a creation or visibility decision, and no
-- session token, token hash, answer key or private option material is stored.
CREATE FUNCTION examination.reject_blueprint_studio_event_mutation()
RETURNS trigger LANGUAGE plpgsql
SET search_path=pg_catalog,pg_temp AS $f$
BEGIN
 RAISE EXCEPTION 'blueprint studio events are immutable' USING ERRCODE='55000';
END $f$;

CREATE TRIGGER immutable_browser_blueprint_author_event
BEFORE UPDATE OR DELETE ON examination.browser_blueprint_author_event
FOR EACH ROW EXECUTE FUNCTION examination.reject_blueprint_studio_event_mutation();

CREATE TRIGGER immutable_blueprint_visibility_event
BEFORE UPDATE OR DELETE ON examination.blueprint_visibility_event
FOR EACH ROW EXECUTE FUNCTION examination.reject_blueprint_studio_event_mutation();

-- A browser-created recipe is an exact request artifact. CLI-created drafts
-- retain their existing lifecycle; released material remains protected by the
-- earlier release triggers independently of these browser-specific guards.
CREATE FUNCTION examination.protect_browser_authored_blueprint()
RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $f$
BEGIN
 IF EXISTS(
  SELECT FROM examination.browser_blueprint_author_event event
  WHERE event.blueprint_id=OLD.id
 ) THEN
  IF TG_OP='DELETE' THEN
   RAISE EXCEPTION 'browser-authored examination blueprints cannot be deleted'
    USING ERRCODE='55000';
  END IF;
  IF NEW.id IS DISTINCT FROM OLD.id
   OR NEW.program_id IS DISTINCT FROM OLD.program_id
   OR NEW.curriculum_version IS DISTINCT FROM OLD.curriculum_version
   OR NEW.locale IS DISTINCT FROM OLD.locale
   OR NEW.title IS DISTINCT FROM OLD.title
   OR NEW.duration_seconds IS DISTINCT FROM OLD.duration_seconds
   OR NEW.scoring_policy IS DISTINCT FROM OLD.scoring_policy
   OR NEW.access_profile IS DISTINCT FROM OLD.access_profile
   OR NEW.objective_minimum_bps IS DISTINCT FROM OLD.objective_minimum_bps
  THEN
   RAISE EXCEPTION 'browser-authored examination blueprint identity is immutable'
    USING ERRCODE='55000';
  END IF;
 END IF;
 RETURN CASE WHEN TG_OP='DELETE' THEN OLD ELSE NEW END;
END $f$;

CREATE TRIGGER protect_browser_authored_blueprint
BEFORE UPDATE OR DELETE ON examination.blueprint
FOR EACH ROW EXECUTE FUNCTION examination.protect_browser_authored_blueprint();

CREATE FUNCTION examination.protect_browser_authored_blueprint_item()
RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $f$
DECLARE selected_blueprint uuid;
BEGIN
 selected_blueprint:=CASE WHEN TG_OP='DELETE' THEN OLD.blueprint_id ELSE NEW.blueprint_id END;
 IF EXISTS(
  SELECT FROM examination.browser_blueprint_author_event event
  WHERE event.blueprint_id=selected_blueprint
 ) THEN
  RAISE EXCEPTION 'browser-authored examination blueprint recipe is immutable'
   USING ERRCODE='55000';
 END IF;
 RETURN CASE WHEN TG_OP='DELETE' THEN OLD ELSE NEW END;
END $f$;

-- Run after the established recipe-freeze trigger, which owns the parent row
-- lock and its released-material race checks.
CREATE TRIGGER zz_protect_browser_authored_blueprint_item
BEFORE INSERT OR UPDATE OR DELETE ON examination.blueprint_item
FOR EACH ROW EXECUTE FUNCTION examination.protect_browser_authored_blueprint_item();

CREATE FUNCTION examination.author_blueprints(
 session_token text,program_uuid uuid
)
RETURNS TABLE(
 blueprint_id uuid,curriculum_version text,language text,title text,
 duration_seconds integer,access_profile text,objective_minimum_bps smallint,
 available boolean,ever_released boolean,visibility_version bigint,item_count bigint
)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $f$
DECLARE authority record;
BEGIN
 SELECT * INTO STRICT authority
 FROM identity.lock_platform_catalog_manager(session_token,false);
 IF authority.status<>'authorized' THEN
  RAISE EXCEPTION 'blueprint authoring is not authorized' USING ERRCODE='42501';
 END IF;

 RETURN QUERY
 SELECT blueprint.id,blueprint.curriculum_version,blueprint.locale,blueprint.title,
  blueprint.duration_seconds,blueprint.access_profile,blueprint.objective_minimum_bps,
  blueprint.available,(release.blueprint_id IS NOT NULL),blueprint.visibility_version,
  (SELECT count(*) FROM examination.blueprint_item recipe
   WHERE recipe.blueprint_id=blueprint.id)
 FROM catalog.program program
 JOIN examination.blueprint blueprint ON blueprint.program_id=program.program_id
 LEFT JOIN examination.blueprint_release release ON release.blueprint_id=blueprint.id
 LEFT JOIN examination.browser_blueprint_author_event authored
  ON authored.blueprint_id=blueprint.id
 WHERE program.public_id=author_blueprints.program_uuid
 ORDER BY greatest(
   coalesce(authored.created_at,'-infinity'::timestamptz),
   coalesce(release.released_at,'-infinity'::timestamptz)
  ) DESC,
  blueprint.id DESC
 LIMIT 200;

 IF authority.expires_at<=clock_timestamp() THEN
  RAISE EXCEPTION 'blueprint authoring is not authorized' USING ERRCODE='42501';
 END IF;
END $f$;

CREATE FUNCTION examination.author_blueprint(
 session_token text,program_uuid uuid,requested_blueprint uuid
)
RETURNS TABLE(
 blueprint_id uuid,curriculum_version text,language text,title text,
 duration_seconds integer,access_profile text,objective_minimum_bps smallint,
 available boolean,ever_released boolean,visibility_version bigint,item_count bigint
)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $f$
DECLARE authority record;
BEGIN
 SELECT * INTO STRICT authority
 FROM identity.lock_platform_catalog_manager(session_token,false);
 IF authority.status<>'authorized' THEN
  RAISE EXCEPTION 'blueprint authoring is not authorized' USING ERRCODE='42501';
 END IF;

 RETURN QUERY
 SELECT blueprint.id,blueprint.curriculum_version,blueprint.locale,blueprint.title,
  blueprint.duration_seconds,blueprint.access_profile,blueprint.objective_minimum_bps,
  blueprint.available,EXISTS(
   SELECT FROM examination.blueprint_release release
   WHERE release.blueprint_id=blueprint.id
  ),blueprint.visibility_version,
  (SELECT count(*) FROM examination.blueprint_item recipe
   WHERE recipe.blueprint_id=blueprint.id)
 FROM catalog.program program
 JOIN examination.blueprint blueprint ON blueprint.program_id=program.program_id
 WHERE program.public_id=program_uuid AND blueprint.id=requested_blueprint;

 IF authority.expires_at<=clock_timestamp() THEN
  RAISE EXCEPTION 'blueprint authoring is not authorized' USING ERRCODE='42501';
 END IF;
END $f$;

CREATE FUNCTION examination.author_blueprint_items(
 session_token text,program_uuid uuid,requested_blueprint uuid
)
RETURNS TABLE(
 ordinal integer,item_uuid uuid,objective_id text,item_id text,revision integer,stem text
)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $f$
DECLARE authority record;
BEGIN
 SELECT * INTO STRICT authority
 FROM identity.lock_platform_catalog_manager(session_token,false);
 IF authority.status<>'authorized' THEN
  RAISE EXCEPTION 'blueprint authoring is not authorized' USING ERRCODE='42501';
 END IF;

 RETURN QUERY
 SELECT recipe.ordinal,item.item_uuid,item.objective_id,item.item_id,item.revision,item.stem
 FROM catalog.program program
 JOIN examination.blueprint blueprint ON blueprint.program_id=program.program_id
 JOIN examination.blueprint_item recipe ON recipe.blueprint_id=blueprint.id
 JOIN assessment.item_version item ON item.item_uuid=recipe.item_uuid
 WHERE program.public_id=program_uuid AND blueprint.id=requested_blueprint
 ORDER BY recipe.ordinal;

 IF authority.expires_at<=clock_timestamp() THEN
  RAISE EXCEPTION 'blueprint authoring is not authorized' USING ERRCODE='42501';
 END IF;
END $f$;

CREATE FUNCTION examination.author_blueprint_candidates(
 session_token text,program_uuid uuid,requested_curriculum text,requested_language text
)
RETURNS TABLE(
 item_uuid uuid,objective_id text,item_id text,revision integer,stem text
)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $f$
DECLARE authority record;
BEGIN
 SELECT * INTO STRICT authority
 FROM identity.lock_platform_catalog_manager(session_token,false);
 IF authority.status<>'authorized' THEN
  RAISE EXCEPTION 'blueprint authoring is not authorized' USING ERRCODE='42501';
 END IF;

 RETURN QUERY
 SELECT item.item_uuid,item.objective_id,item.item_id,item.revision,item.stem
 FROM catalog.program program
 JOIN assessment.item_version item ON item.program_id=program.program_id
 JOIN assessment.approval approval
  ON approval.program_id=item.program_id
 AND approval.curriculum_version=item.curriculum_version
 AND approval.objective_id=item.objective_id
 AND approval.item_id=item.item_id
 AND approval.revision=item.revision
 AND approval.locale=item.locale
 WHERE program.public_id=program_uuid
  AND item.curriculum_version=requested_curriculum
  AND item.locale=requested_language
 ORDER BY item.objective_id COLLATE "C",item.item_id COLLATE "C",
  item.revision DESC,item.item_uuid
 LIMIT 200;

 IF authority.expires_at<=clock_timestamp() THEN
  RAISE EXCEPTION 'blueprint authoring is not authorized' USING ERRCODE='42501';
 END IF;
END $f$;

CREATE FUNCTION examination.author_create_blueprint(
 session_token text,program_uuid uuid,request_uuid uuid,
 requested_curriculum text,requested_language text,requested_title text,
 requested_duration integer,requested_profile text,requested_minimum smallint,
 requested_items uuid[]
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $f$
DECLARE
 authority record;
 prior examination.browser_blueprint_author_event%ROWTYPE;
 program_code text;
 item_count integer;
 matched_count integer;
 logical_recipe jsonb;
 stored_status text;
 outcome text;
 authorization_failure text:='unauthenticated';
BEGIN
 SELECT * INTO STRICT authority
 FROM identity.lock_platform_catalog_manager(session_token,true);
 IF authority.status<>'authorized' THEN RETURN authority.status; END IF;
 IF request_uuid IS NULL THEN RETURN 'invalid'; END IF;

 -- Every possible write, including the helper's parent and recipe inserts, is
 -- inside this subtransaction so late session expiry revokes the entire draft.
 BEGIN
  PERFORM pg_advisory_xact_lock(hashtextextended(request_uuid::text,74));

  SELECT * INTO prior
  FROM examination.browser_blueprint_author_event event
  WHERE event.request_id=request_uuid;
  IF FOUND THEN
   IF prior.blueprint_id=request_uuid
    AND prior.program_uuid=program_uuid
    AND prior.curriculum_version=requested_curriculum
    AND prior.locale=requested_language
    AND prior.title=requested_title
    AND prior.duration_seconds=requested_duration
    AND prior.access_profile=requested_profile
    AND prior.objective_minimum_bps IS NOT DISTINCT FROM requested_minimum
    AND prior.item_uuids=requested_items
    AND prior.actor_tenant_id=authority.actor_tenant_id
    AND prior.actor_user_id=authority.actor_user_id
   THEN outcome:='replayed';
   ELSE outcome:='conflict';
   END IF;
  ELSIF EXISTS(
   SELECT FROM examination.blueprint blueprint WHERE blueprint.id=request_uuid
  ) THEN
   -- Never adopt or mutate a CLI/foreign blueprint, even if its public fields
   -- happen to equal this browser request.
   outcome:='conflict';
  ELSIF request_uuid='00000000-0000-0000-0000-000000000000'
   OR program_uuid IS NULL
   OR requested_curriculum IS NULL OR requested_curriculum=''
   OR requested_language IS NULL OR requested_language NOT IN ('en-US','pt-BR')
   OR requested_title IS NULL
   OR length(btrim(requested_title)) NOT BETWEEN 1 AND 512
   OR requested_duration IS NULL OR requested_duration NOT BETWEEN 1 AND 14400
   OR requested_profile IS NULL OR requested_profile NOT IN (
    'timed-practice/1','strict-theory-closed-book/1'
   )
   OR (requested_minimum IS NOT NULL AND requested_minimum NOT BETWEEN 1 AND 10000)
   OR coalesce(cardinality(requested_items),0) NOT BETWEEN 1 AND 50
   OR EXISTS(SELECT FROM unnest(requested_items) item(value) WHERE value IS NULL)
   OR (SELECT count(DISTINCT value) FROM unnest(requested_items) item(value))
      <>cardinality(requested_items)
  THEN outcome:='invalid';
  ELSE
   SELECT program.program_id INTO program_code
   FROM catalog.program program
   WHERE program.public_id=program_uuid
   FOR SHARE;
   IF NOT FOUND THEN
    outcome:='not_found';
   ELSE
    item_count:=cardinality(requested_items);
    -- Pin every exact approved UUID before invoking the legacy helper. This
    -- prevents approval withdrawal or item mutation while the helper waits on
    -- a conflicting blueprint UUID.
    PERFORM requested.ordinal
    FROM unnest(requested_items) WITH ORDINALITY requested(item_uuid,ordinal)
    JOIN assessment.item_version item ON item.item_uuid=requested.item_uuid
    JOIN assessment.approval approval
     ON approval.program_id=item.program_id
    AND approval.curriculum_version=item.curriculum_version
    AND approval.objective_id=item.objective_id
    AND approval.item_id=item.item_id
    AND approval.revision=item.revision
    AND approval.locale=item.locale
    WHERE item.program_id=program_code
     AND item.curriculum_version=requested_curriculum
     AND item.locale=requested_language
    ORDER BY requested.ordinal
    FOR SHARE OF item,approval;
    GET DIAGNOSTICS matched_count=ROW_COUNT;

    SELECT jsonb_agg(jsonb_build_object(
      'objective_id',item.objective_id,
      'item_id',item.item_id,
      'revision',item.revision
     ) ORDER BY requested.ordinal)
    INTO logical_recipe
    FROM unnest(requested_items) WITH ORDINALITY requested(item_uuid,ordinal)
    JOIN assessment.item_version item ON item.item_uuid=requested.item_uuid;

    IF matched_count<>item_count THEN
     outcome:='invalid';
    ELSE
     stored_status:=examination.store_blueprint_draft(
      request_uuid,program_code,requested_curriculum,requested_language,
      requested_title,requested_duration,requested_minimum,logical_recipe
     );
     IF stored_status='created' THEN
      IF requested_profile='strict-theory-closed-book/1' THEN
       UPDATE examination.blueprint blueprint
       SET access_profile=requested_profile
       WHERE blueprint.id=request_uuid;
      END IF;
      INSERT INTO examination.browser_blueprint_author_event(
       request_id,blueprint_id,program_id,program_uuid,curriculum_version,
       locale,title,duration_seconds,access_profile,objective_minimum_bps,
       item_uuids,actor_tenant_id,actor_user_id
      ) VALUES (
       request_uuid,request_uuid,program_code,program_uuid,requested_curriculum,
       requested_language,requested_title,requested_duration,requested_profile,
       requested_minimum,requested_items,authority.actor_tenant_id,
       authority.actor_user_id
      );
      outcome:='created';
     ELSIF stored_status='invalid' THEN
      outcome:='invalid';
     ELSE
      -- A creator outside this browser request won the race. Do not attach an
      -- event to it and do not report it as this caller's replay.
      outcome:='conflict';
     END IF;
    END IF;
   END IF;
  END IF;

  IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
   SELECT FROM identity.session active_session
   WHERE active_session.token_hash=public.digest(session_token,'sha256')
    AND active_session.tenant_id=authority.actor_tenant_id
    AND active_session.user_id=authority.actor_user_id
    AND active_session.expires_at>clock_timestamp()
    AND active_session.revoked_at IS NULL
  ) THEN
   RAISE EXCEPTION 'blueprint author session expired' USING ERRCODE='P0074';
  END IF;
  IF NOT EXISTS(
   SELECT FROM identity.platform_catalog_manager manager
   WHERE manager.tenant_id=authority.actor_tenant_id
    AND manager.user_id=authority.actor_user_id
  ) THEN
   authorization_failure:='forbidden';
   RAISE EXCEPTION 'blueprint author authority revoked' USING ERRCODE='P0074';
  END IF;
 EXCEPTION WHEN SQLSTATE 'P0074' THEN
  RETURN authorization_failure;
 END;
 RETURN outcome;
END $f$;

CREATE FUNCTION examination.author_set_blueprint_availability(
 session_token text,program_uuid uuid,requested_blueprint uuid,
 expected_version bigint,request_uuid uuid,target_available boolean,
 request_rationale text
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $f$
DECLARE
 authority record;
 prior examination.blueprint_visibility_event%ROWTYPE;
 selected_program catalog.program%ROWTYPE;
 selected_blueprint examination.blueprint%ROWTYPE;
 recipe_count integer;
 first_ordinal integer;
 last_ordinal integer;
 approved_count integer;
 changed_version bigint;
 outcome text;
 authorization_failure text:='unauthenticated';
BEGIN
 SELECT * INTO STRICT authority
 FROM identity.lock_platform_catalog_manager(session_token,true);
 IF authority.status<>'authorized' THEN RETURN authority.status; END IF;
 IF request_uuid IS NULL THEN RETURN 'invalid'; END IF;

 BEGIN
  PERFORM pg_advisory_xact_lock(hashtextextended(request_uuid::text,75));

  SELECT * INTO prior
  FROM examination.blueprint_visibility_event event
  WHERE event.request_id=request_uuid;
  IF FOUND THEN
   IF prior.program_uuid=program_uuid
    AND prior.blueprint_id=requested_blueprint
    AND prior.expected_version=expected_version
    AND prior.new_available=target_available
    AND prior.rationale=request_rationale
    AND prior.actor_tenant_id=authority.actor_tenant_id
    AND prior.actor_user_id=authority.actor_user_id
   THEN outcome:='replayed';
   ELSE outcome:='conflict';
   END IF;
  ELSIF program_uuid IS NULL OR requested_blueprint IS NULL
   OR expected_version IS NULL OR expected_version<0
   OR target_available IS NULL OR request_rationale IS NULL
   OR length(request_rationale)>2000
   OR length(btrim(request_rationale,E' \t\n\r\v\f'))=0
  THEN outcome:='invalid';
  ELSE
   -- Program first matches catalog listing's authoritative lock order. Holding
   -- it through publication prevents a concurrent unlist from racing the gate.
   SELECT * INTO selected_program
   FROM catalog.program program
   WHERE program.public_id=program_uuid
   FOR SHARE;
   IF NOT FOUND THEN
    outcome:='not_found';
   ELSE
    SELECT * INTO selected_blueprint
    FROM examination.blueprint blueprint
    WHERE blueprint.id=requested_blueprint
     AND blueprint.program_id=selected_program.program_id
    FOR UPDATE;
    IF NOT FOUND THEN
     outcome:='not_found';
    ELSIF selected_blueprint.visibility_version<>expected_version THEN
     outcome:='stale';
    ELSIF selected_blueprint.available=target_available THEN
     outcome:='no_change';
    ELSIF target_available AND NOT selected_program.listed THEN
     outcome:='program_unlisted';
    ELSE
     IF target_available THEN
      SELECT count(*),min(recipe.ordinal),max(recipe.ordinal)
      INTO recipe_count,first_ordinal,last_ordinal
      FROM examination.blueprint_item recipe
      WHERE recipe.blueprint_id=requested_blueprint;

      IF recipe_count NOT BETWEEN 1 AND 50
       OR first_ordinal<>1 OR last_ordinal<>recipe_count
      THEN
       outcome:='needs_approval';
      ELSE
       PERFORM recipe.ordinal
       FROM examination.blueprint_item recipe
       JOIN assessment.item_version item ON item.item_uuid=recipe.item_uuid
       JOIN assessment.item_key answer_key
        USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
       JOIN assessment.approval approval
        USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
       WHERE recipe.blueprint_id=requested_blueprint
        AND item.program_id=selected_blueprint.program_id
        AND item.curriculum_version=selected_blueprint.curriculum_version
        AND item.locale=selected_blueprint.locale
       ORDER BY recipe.ordinal
       -- The parent blueprint lock already freezes recipe writers: the
       -- established recipe trigger must acquire that parent before commit.
       -- Do not wait on child tuples here, or a legacy child-first UPDATE or
       -- DELETE could wait on our parent while we wait on its recipe tuple.
       FOR SHARE OF item,answer_key,approval;
       GET DIAGNOSTICS approved_count=ROW_COUNT;
       IF approved_count<>recipe_count THEN outcome:='needs_approval'; END IF;
      END IF;
     END IF;

     IF outcome IS NULL THEN
      UPDATE examination.blueprint blueprint
      SET available=target_available
      WHERE blueprint.id=requested_blueprint
      RETURNING blueprint.visibility_version INTO changed_version;

      INSERT INTO examination.blueprint_visibility_event(
       request_id,blueprint_id,program_id,program_uuid,expected_version,
       previous_available,new_available,visibility_version,
       actor_tenant_id,actor_user_id,rationale
      ) VALUES (
       request_uuid,requested_blueprint,selected_program.program_id,program_uuid,
       expected_version,selected_blueprint.available,target_available,changed_version,
       authority.actor_tenant_id,authority.actor_user_id,request_rationale
      );
      outcome:='changed';
     END IF;
    END IF;
   END IF;
  END IF;

  IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
   SELECT FROM identity.session active_session
   WHERE active_session.token_hash=public.digest(session_token,'sha256')
    AND active_session.tenant_id=authority.actor_tenant_id
    AND active_session.user_id=authority.actor_user_id
    AND active_session.expires_at>clock_timestamp()
    AND active_session.revoked_at IS NULL
  ) THEN
   RAISE EXCEPTION 'blueprint visibility session expired' USING ERRCODE='P0074';
  END IF;
  IF NOT EXISTS(
   SELECT FROM identity.platform_catalog_manager manager
   WHERE manager.tenant_id=authority.actor_tenant_id
    AND manager.user_id=authority.actor_user_id
  ) THEN
   authorization_failure:='forbidden';
   RAISE EXCEPTION 'blueprint visibility authority revoked' USING ERRCODE='P0074';
  END IF;
 EXCEPTION WHEN SQLSTATE 'P0074' THEN
  RETURN authorization_failure;
 END;
 RETURN outcome;
END $f$;

REVOKE ALL ON examination.browser_blueprint_author_event,
 examination.blueprint_visibility_event FROM PUBLIC;

REVOKE ALL ON FUNCTION
 examination.advance_blueprint_visibility_version(),
 examination.reject_blueprint_studio_event_mutation(),
 examination.protect_browser_authored_blueprint(),
 examination.protect_browser_authored_blueprint_item(),
 examination.author_blueprints(text,uuid),
 examination.author_blueprint(text,uuid,uuid),
 examination.author_blueprint_items(text,uuid,uuid),
 examination.author_blueprint_candidates(text,uuid,text,text),
 examination.author_create_blueprint(
  text,uuid,uuid,text,text,text,integer,text,smallint,uuid[]
 ),
 examination.author_set_blueprint_availability(
  text,uuid,uuid,bigint,uuid,boolean,text
 )
FROM PUBLIC;

COMMIT;
