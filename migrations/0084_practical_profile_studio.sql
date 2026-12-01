BEGIN;

-- Catalog managers choose the practical access profile with the draft. The
-- author event records it, so the pin trigger and exact replay compare it like
-- the other identity fields.
ALTER TABLE examination.browser_practical_blueprint_author_event
 ADD COLUMN access_profile text NOT NULL DEFAULT 'timed-practice/1'
 CHECK(access_profile IN ('timed-practice/1','strict-practical-closed-book/1'));

CREATE OR REPLACE FUNCTION examination.pin_practical_blueprint()
RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
 pinned record;
 browser_event examination.browser_practical_blueprint_author_event%ROWTYPE;
 browser_authored boolean;
BEGIN
 SELECT * INTO browser_event
 FROM examination.browser_practical_blueprint_author_event AS event
 WHERE event.blueprint_id=NEW.id;
 browser_authored:=FOUND;

 SELECT * INTO pinned FROM examination.lock_practical_blueprint_input(
  NEW.edition_id,NEW.scenario_id,NOT browser_authored
 );
 IF NOT FOUND THEN
  RAISE EXCEPTION 'practical blueprint requires an approved terminal laboratory'
   USING ERRCODE='23514',CONSTRAINT='practical_blueprint_eligible';
 END IF;
 IF NEW.duration_seconds>pinned.ttl_seconds THEN
  RAISE EXCEPTION 'practical duration exceeds the approved scenario lifetime'
   USING ERRCODE='23514',CONSTRAINT='practical_blueprint_duration';
 END IF;
 IF browser_authored AND (
  NEW.available
  OR browser_event.edition_id IS DISTINCT FROM NEW.edition_id
  OR browser_event.scenario_id IS DISTINCT FROM NEW.scenario_id
  OR browser_event.title IS DISTINCT FROM NEW.title
  OR browser_event.duration_seconds IS DISTINCT FROM NEW.duration_seconds
  OR browser_event.access_profile IS DISTINCT FROM NEW.access_profile
  OR browser_event.scenario_fingerprint IS DISTINCT FROM
     encode(pinned.scenario_fingerprint,'hex')
 ) THEN
  RAISE EXCEPTION 'browser practical blueprint does not match its author event'
   USING ERRCODE='23514',CONSTRAINT='practical_blueprint_author_event';
 END IF;
 NEW.specification:=pinned.specification;
 NEW.specification_hash:=pinned.scenario_fingerprint;
 RETURN NEW;
END
$function$;

CREATE FUNCTION examination.author_create_practical_blueprint_with_profile(
 session_token text,program_uuid uuid,request_uuid uuid,
 requested_curriculum text,requested_language text,requested_edition uuid,
 requested_scenario uuid,expected_fingerprint text,requested_title text,
 requested_duration integer,requested_profile text
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
 authority record;
 prior examination.browser_practical_blueprint_author_event%ROWTYPE;
 program_code text;
 pinned record;
 outcome text;
 authorization_failure text:='unauthenticated';
BEGIN
 SELECT * INTO STRICT authority
 FROM identity.lock_platform_catalog_manager(session_token,true);
 IF authority.status<>'authorized' THEN RETURN authority.status; END IF;
 IF request_uuid IS NULL THEN RETURN 'invalid'; END IF;
 BEGIN
  PERFORM pg_advisory_xact_lock(hashtextextended(request_uuid::text,76));
  SELECT * INTO prior
  FROM examination.browser_practical_blueprint_author_event AS event
  WHERE event.request_id=request_uuid;
  IF FOUND THEN
   IF prior.blueprint_id=request_uuid AND prior.program_uuid=program_uuid
    AND prior.curriculum_version=requested_curriculum
    AND prior.locale=requested_language AND prior.edition_id=requested_edition
    AND prior.scenario_id=requested_scenario
    AND prior.scenario_fingerprint=expected_fingerprint
    AND prior.title=requested_title AND prior.duration_seconds=requested_duration
    AND prior.access_profile=requested_profile
    AND prior.actor_tenant_id=authority.actor_tenant_id
    AND prior.actor_user_id=authority.actor_user_id
   THEN outcome:='replayed'; ELSE outcome:='conflict'; END IF;
  ELSIF EXISTS(
   SELECT FROM examination.practical_blueprint AS blueprint WHERE blueprint.id=request_uuid
  ) THEN outcome:='conflict';
  ELSIF request_uuid='00000000-0000-0000-0000-000000000000'
   OR program_uuid IS NULL OR requested_edition IS NULL OR requested_scenario IS NULL
   OR requested_curriculum IS NULL OR requested_curriculum=''
   OR requested_language IS NULL OR requested_language NOT IN ('en-US','pt-BR')
   OR expected_fingerprint IS NULL OR expected_fingerprint!~'^[0-9a-f]{64}$'
   OR requested_title IS NULL OR requested_title<>btrim(requested_title)
   OR length(requested_title) NOT BETWEEN 1 AND 512
   OR requested_duration IS NULL OR requested_duration NOT BETWEEN 5 AND 7200
   OR requested_profile IS NULL
   OR requested_profile NOT IN ('timed-practice/1','strict-practical-closed-book/1')
  THEN outcome:='invalid';
  ELSE
   SELECT program.program_id INTO program_code
   FROM catalog.program AS program WHERE program.public_id=program_uuid FOR SHARE;
   IF NOT FOUND THEN outcome:='not_found';
   ELSIF NOT EXISTS(
    SELECT 1 FROM content.lesson AS lesson
    JOIN simulation.scenario AS scenario ON scenario.id=requested_scenario
     AND scenario.program_id=lesson.program_id
     AND scenario.curriculum_version=lesson.curriculum_version
     AND scenario.objective_id=lesson.objective_id
    WHERE lesson.edition_id=requested_edition AND lesson.program_id=program_code
     AND lesson.curriculum_version=requested_curriculum
     AND lesson.locale=requested_language
   ) THEN outcome:='not_found';
   ELSE
    SELECT * INTO pinned FROM examination.lock_practical_blueprint_input(
     requested_edition,requested_scenario,false
    );
    IF NOT FOUND OR pinned.program_id<>program_code
     OR pinned.curriculum_version<>requested_curriculum
     OR pinned.language<>requested_language
     OR encode(pinned.scenario_fingerprint,'hex')<>expected_fingerprint
     OR requested_duration>pinned.ttl_seconds
    THEN outcome:='needs_approval';
    ELSE
     INSERT INTO examination.browser_practical_blueprint_author_event(
      request_id,blueprint_id,program_id,program_uuid,curriculum_version,
      locale,edition_id,scenario_id,scenario_fingerprint,title,
      duration_seconds,actor_tenant_id,actor_user_id,access_profile
     ) VALUES (
      request_uuid,request_uuid,program_code,program_uuid,requested_curriculum,
      requested_language,requested_edition,requested_scenario,
      expected_fingerprint,requested_title,requested_duration,
      authority.actor_tenant_id,authority.actor_user_id,requested_profile
     );
     INSERT INTO examination.practical_blueprint(
      id,edition_id,scenario_id,title,duration_seconds,available,
      specification,specification_hash,access_profile
     ) VALUES (
      request_uuid,requested_edition,requested_scenario,requested_title,
      requested_duration,false,'{}'::jsonb,decode(repeat('00',32),'hex'),
      requested_profile
     );
     outcome:='created';
    END IF;
   END IF;
  END IF;
  IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
   SELECT FROM identity.session AS active_session
   WHERE active_session.token_hash=public.digest(session_token,'sha256')
    AND active_session.tenant_id=authority.actor_tenant_id
    AND active_session.user_id=authority.actor_user_id
    AND active_session.expires_at>clock_timestamp() AND active_session.revoked_at IS NULL
  ) THEN RAISE EXCEPTION 'practical blueprint author session expired' USING ERRCODE='P0076';
  END IF;
  IF NOT EXISTS(
   SELECT FROM identity.platform_catalog_manager AS manager
   WHERE manager.tenant_id=authority.actor_tenant_id
    AND manager.user_id=authority.actor_user_id
  ) THEN
   authorization_failure:='forbidden';
   RAISE EXCEPTION 'practical blueprint author authority revoked' USING ERRCODE='P0076';
  END IF;
 EXCEPTION WHEN SQLSTATE 'P0076' THEN RETURN authorization_failure;
 END;
 RETURN outcome;
END
$function$;

-- The original entry point keeps its grants and creates timed-practice drafts.
CREATE OR REPLACE FUNCTION examination.author_create_practical_blueprint(
 session_token text,program_uuid uuid,request_uuid uuid,
 requested_curriculum text,requested_language text,requested_edition uuid,
 requested_scenario uuid,expected_fingerprint text,requested_title text,
 requested_duration integer
)
RETURNS text LANGUAGE sql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
 SELECT examination.author_create_practical_blueprint_with_profile(
  session_token,program_uuid,request_uuid,requested_curriculum,requested_language,
  requested_edition,requested_scenario,expected_fingerprint,requested_title,
  requested_duration,'timed-practice/1')
$function$;

CREATE FUNCTION examination.author_practical_blueprints_with_profile(session_token text,program_uuid uuid)
RETURNS TABLE(
 blueprint_id uuid,curriculum_version text,language text,title text,
 duration_seconds integer,edition_id uuid,edition_title text,
 edition_revision integer,objective_id text,scenario_id uuid,
 scenario_title text,scenario_fingerprint text,available boolean,
 ever_released boolean,visibility_version bigint,eligible boolean,
 last_rationale text,access_profile text
)
LANGUAGE sql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
 SELECT listed.blueprint_id,listed.curriculum_version,listed.language,listed.title,
  listed.duration_seconds,listed.edition_id,listed.edition_title,listed.edition_revision,
  listed.objective_id,listed.scenario_id,listed.scenario_title,listed.scenario_fingerprint,
  listed.available,listed.ever_released,listed.visibility_version,listed.eligible,
  listed.last_rationale,blueprint.access_profile
 FROM examination.author_practical_blueprints(session_token,program_uuid) AS listed
 JOIN examination.practical_blueprint AS blueprint ON blueprint.id=listed.blueprint_id
 ORDER BY blueprint.created_at DESC,blueprint.id DESC
$function$;

CREATE FUNCTION examination.author_practical_blueprint_with_profile(
 session_token text,program_uuid uuid,requested_blueprint uuid
)
RETURNS TABLE(
 blueprint_id uuid,curriculum_version text,language text,title text,
 duration_seconds integer,edition_id uuid,edition_title text,
 edition_revision integer,objective_id text,scenario_id uuid,
 scenario_title text,scenario_fingerprint text,available boolean,
 ever_released boolean,visibility_version bigint,eligible boolean,
 last_rationale text,access_profile text
)
LANGUAGE sql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
 SELECT selected.blueprint_id,selected.curriculum_version,selected.language,selected.title,
  selected.duration_seconds,selected.edition_id,selected.edition_title,selected.edition_revision,
  selected.objective_id,selected.scenario_id,selected.scenario_title,selected.scenario_fingerprint,
  selected.available,selected.ever_released,selected.visibility_version,selected.eligible,
  selected.last_rationale,blueprint.access_profile
 FROM examination.author_practical_blueprint(session_token,program_uuid,requested_blueprint) AS selected
 JOIN examination.practical_blueprint AS blueprint ON blueprint.id=selected.blueprint_id
$function$;

REVOKE ALL ON FUNCTION examination.author_create_practical_blueprint_with_profile(
  text,uuid,uuid,text,text,uuid,uuid,text,text,integer,text),
 examination.author_practical_blueprints_with_profile(text,uuid),
 examination.author_practical_blueprint_with_profile(text,uuid,uuid)
FROM PUBLIC;

COMMIT;
