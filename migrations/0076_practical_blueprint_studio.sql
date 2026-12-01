BEGIN;

ALTER TABLE examination.practical_blueprint
 ADD COLUMN visibility_version bigint NOT NULL DEFAULT 0 CHECK(visibility_version>=0),
 ADD COLUMN ever_released boolean NOT NULL DEFAULT false;

-- Existing availability is the best durable release evidence. An owned
-- attempt also proves that a now-withdrawn legacy blueprint was once exposed.
UPDATE examination.practical_blueprint AS blueprint
SET ever_released=true
WHERE blueprint.available OR EXISTS(
 SELECT FROM simulation.attempt AS attempt
 WHERE attempt.practical_blueprint_id=blueprint.id
);

CREATE FUNCTION examination.advance_practical_blueprint_visibility()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
 IF TG_OP='INSERT' THEN
  NEW.visibility_version:=0;
  NEW.ever_released:=NEW.available;
 ELSE
  NEW.visibility_version:=CASE WHEN NEW.available IS DISTINCT FROM OLD.available
   THEN OLD.visibility_version+1 ELSE OLD.visibility_version END;
  NEW.ever_released:=OLD.ever_released OR NEW.available;
 END IF;
 RETURN NEW;
END
$function$;

CREATE TRIGGER advance_practical_blueprint_visibility
BEFORE INSERT OR UPDATE ON examination.practical_blueprint
FOR EACH ROW EXECUTE FUNCTION examination.advance_practical_blueprint_visibility();

-- The browser request is recorded before its blueprint insert. The deferred
-- reference lets the established pin trigger distinguish this reviewed draft
-- path from trusted operator inserts without weakening the final relationship.
CREATE TABLE examination.browser_practical_blueprint_author_event (
 request_id uuid PRIMARY KEY,
 blueprint_id uuid NOT NULL UNIQUE,
 program_id text NOT NULL REFERENCES catalog.program(program_id),
 program_uuid uuid NOT NULL,
 curriculum_version text NOT NULL,
 locale text NOT NULL CHECK(locale IN ('en-US','pt-BR')),
 edition_id uuid NOT NULL REFERENCES content.lesson(edition_id),
 scenario_id uuid NOT NULL REFERENCES simulation.scenario(id),
 scenario_fingerprint text NOT NULL CHECK(scenario_fingerprint~'^[0-9a-f]{64}$'),
 title text NOT NULL CHECK(title=btrim(title) AND length(title) BETWEEN 1 AND 512),
 duration_seconds integer NOT NULL CHECK(duration_seconds BETWEEN 5 AND 7200),
 actor_tenant_id uuid NOT NULL,
 actor_user_id uuid NOT NULL,
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 CHECK(request_id=blueprint_id),
 FOREIGN KEY(blueprint_id) REFERENCES examination.practical_blueprint(id)
  DEFERRABLE INITIALLY DEFERRED
);

CREATE TABLE examination.practical_blueprint_visibility_event (
 request_id uuid PRIMARY KEY,
 blueprint_id uuid NOT NULL REFERENCES examination.practical_blueprint(id),
 program_id text NOT NULL REFERENCES catalog.program(program_id),
 program_uuid uuid NOT NULL,
 expected_version bigint NOT NULL CHECK(expected_version>=0),
 previous_available boolean NOT NULL,
 new_available boolean NOT NULL CHECK(new_available<>previous_available),
 visibility_version bigint NOT NULL CHECK(visibility_version=expected_version+1),
 actor_tenant_id uuid NOT NULL,
 actor_user_id uuid NOT NULL,
 rationale text NOT NULL CHECK(
  length(rationale)<=2000 AND length(btrim(rationale,E' \t\n\r\v\f'))>0
 ),
 recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 UNIQUE(blueprint_id,visibility_version)
);

CREATE TRIGGER immutable_browser_practical_blueprint_author_event
BEFORE UPDATE OR DELETE ON examination.browser_practical_blueprint_author_event
FOR EACH ROW EXECUTE FUNCTION examination.reject_blueprint_studio_event_mutation();

CREATE TRIGGER immutable_practical_blueprint_visibility_event
BEFORE UPDATE OR DELETE ON examination.practical_blueprint_visibility_event
FOR EACH ROW EXECUTE FUNCTION examination.reject_blueprint_studio_event_mutation();

-- Private integrity primitive. Pinning and publication use one exact lock set;
-- only the author-facing projections below return summaries, never this JSON.
CREATE FUNCTION examination.lock_practical_blueprint_input(
 requested_edition uuid,requested_scenario uuid,require_listed boolean
)
RETURNS TABLE(
 program_id text,program_uuid uuid,curriculum_version text,language text,
 edition_title text,edition_revision integer,objective_id text,
 scenario_title text,scenario_fingerprint bytea,ttl_seconds integer,
 specification jsonb
)
LANGUAGE sql VOLATILE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
 SELECT lesson.program_id,program.public_id,lesson.curriculum_version,
  lesson.locale,lesson.title,lesson.revision,lesson.objective_id,
  CASE WHEN jsonb_typeof(scenario.specification->'title')='string'
    AND length(btrim(scenario.specification->>'title')) BETWEEN 1 AND 512
   THEN btrim(scenario.specification->>'title') ELSE 'Practical scenario'::text END,
  public.digest(scenario.specification::text,'sha256'),scenario.ttl_seconds,
  scenario.specification
 FROM content.lesson AS lesson
 JOIN content.approval AS approval
  USING(program_id,curriculum_version,lesson_id,locale,revision)
 JOIN catalog.program AS program ON program.program_id=lesson.program_id
 JOIN simulation.scenario AS scenario
  ON scenario.id=requested_scenario
 AND scenario.program_id=lesson.program_id
 AND scenario.curriculum_version=lesson.curriculum_version
 AND scenario.objective_id=lesson.objective_id
 JOIN simulation.terminal_profile AS terminal
  ON terminal.scenario_fingerprint=public.digest(scenario.specification::text,'sha256')
 WHERE lesson.edition_id=requested_edition AND scenario.approved
  AND (NOT require_listed OR program.listed)
 FOR SHARE OF lesson,approval,program,scenario,terminal
$function$;

-- Keep trusted direct INSERT behavior from 0075 (including its listing gate),
-- while allowing the attributed browser path to compose an unavailable draft
-- for an unlisted course.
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

-- Studio eligibility deliberately excludes catalog listing and current
-- availability. Those are separate author decisions; learner eligibility in
-- 0075 retains both gates.
CREATE FUNCTION examination.practical_blueprint_author_eligible(requested_blueprint uuid)
RETURNS boolean LANGUAGE sql STABLE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
 SELECT EXISTS(
  SELECT 1
  FROM examination.practical_blueprint AS blueprint
  JOIN content.lesson AS lesson ON lesson.edition_id=blueprint.edition_id
  JOIN content.approval AS approval
   USING(program_id,curriculum_version,lesson_id,locale,revision)
  JOIN simulation.scenario AS scenario
   ON scenario.id=blueprint.scenario_id
  AND scenario.program_id=lesson.program_id
  AND scenario.curriculum_version=lesson.curriculum_version
  AND scenario.objective_id=lesson.objective_id
  JOIN simulation.terminal_profile AS terminal
   ON terminal.scenario_fingerprint=blueprint.specification_hash
  WHERE blueprint.id=requested_blueprint AND scenario.approved
   AND blueprint.duration_seconds<=scenario.ttl_seconds
   AND blueprint.specification=scenario.specification
   AND blueprint.specification_hash=public.digest(scenario.specification::text,'sha256')
 )
$function$;

CREATE FUNCTION examination.author_practical_blueprints(session_token text,program_uuid uuid)
RETURNS TABLE(
 blueprint_id uuid,curriculum_version text,language text,title text,
 duration_seconds integer,edition_id uuid,edition_title text,
 edition_revision integer,objective_id text,scenario_id uuid,
 scenario_title text,scenario_fingerprint text,available boolean,
 ever_released boolean,visibility_version bigint,eligible boolean,
 last_rationale text
)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
 SELECT * INTO STRICT authority
 FROM identity.lock_platform_catalog_manager(session_token,false);
 IF authority.status<>'authorized' THEN
  RAISE EXCEPTION 'practical blueprint authoring is not authorized' USING ERRCODE='42501';
 END IF;
 RETURN QUERY
 SELECT blueprint.id,lesson.curriculum_version,lesson.locale,blueprint.title,
  blueprint.duration_seconds,lesson.edition_id,lesson.title,lesson.revision,
  lesson.objective_id,blueprint.scenario_id,
  CASE WHEN jsonb_typeof(blueprint.specification->'title')='string'
    AND length(btrim(blueprint.specification->>'title')) BETWEEN 1 AND 512
   THEN btrim(blueprint.specification->>'title') ELSE 'Practical scenario'::text END,
  encode(blueprint.specification_hash,'hex'),blueprint.available,
  blueprint.ever_released,blueprint.visibility_version,
  examination.practical_blueprint_author_eligible(blueprint.id),event.rationale
 FROM catalog.program AS program
 JOIN content.lesson AS lesson ON lesson.program_id=program.program_id
 JOIN examination.practical_blueprint AS blueprint ON blueprint.edition_id=lesson.edition_id
 LEFT JOIN examination.practical_blueprint_visibility_event AS event
  ON event.blueprint_id=blueprint.id
 AND event.visibility_version=blueprint.visibility_version
 WHERE program.public_id=author_practical_blueprints.program_uuid
 ORDER BY blueprint.created_at DESC,blueprint.id DESC LIMIT 200;
 IF authority.expires_at<=clock_timestamp() THEN
  RAISE EXCEPTION 'practical blueprint authoring is not authorized' USING ERRCODE='42501';
 END IF;
END
$function$;

CREATE FUNCTION examination.author_practical_blueprint(
 session_token text,program_uuid uuid,requested_blueprint uuid
)
RETURNS TABLE(
 blueprint_id uuid,curriculum_version text,language text,title text,
 duration_seconds integer,edition_id uuid,edition_title text,
 edition_revision integer,objective_id text,scenario_id uuid,
 scenario_title text,scenario_fingerprint text,available boolean,
 ever_released boolean,visibility_version bigint,eligible boolean,
 last_rationale text
)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
 SELECT * INTO STRICT authority
 FROM identity.lock_platform_catalog_manager(session_token,false);
 IF authority.status<>'authorized' THEN
  RAISE EXCEPTION 'practical blueprint authoring is not authorized' USING ERRCODE='42501';
 END IF;
 RETURN QUERY
 SELECT blueprint.id,lesson.curriculum_version,lesson.locale,blueprint.title,
  blueprint.duration_seconds,lesson.edition_id,lesson.title,lesson.revision,
  lesson.objective_id,blueprint.scenario_id,
  CASE WHEN jsonb_typeof(blueprint.specification->'title')='string'
    AND length(btrim(blueprint.specification->>'title')) BETWEEN 1 AND 512
   THEN btrim(blueprint.specification->>'title') ELSE 'Practical scenario'::text END,
  encode(blueprint.specification_hash,'hex'),blueprint.available,
  blueprint.ever_released,blueprint.visibility_version,
  examination.practical_blueprint_author_eligible(blueprint.id),event.rationale
 FROM catalog.program AS program
 JOIN content.lesson AS lesson ON lesson.program_id=program.program_id
 JOIN examination.practical_blueprint AS blueprint ON blueprint.edition_id=lesson.edition_id
 LEFT JOIN examination.practical_blueprint_visibility_event AS event
  ON event.blueprint_id=blueprint.id
 AND event.visibility_version=blueprint.visibility_version
 WHERE program.public_id=author_practical_blueprint.program_uuid
  AND blueprint.id=requested_blueprint;
 IF authority.expires_at<=clock_timestamp() THEN
  RAISE EXCEPTION 'practical blueprint authoring is not authorized' USING ERRCODE='42501';
 END IF;
END
$function$;

CREATE FUNCTION examination.author_practical_blueprint_candidates(
 session_token text,program_uuid uuid,requested_curriculum text,requested_language text
)
RETURNS TABLE(
 edition_id uuid,edition_title text,edition_revision integer,
 objective_id text,scenario_id uuid,scenario_title text,
 scenario_fingerprint text,ttl_seconds integer
)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
 SELECT * INTO STRICT authority
 FROM identity.lock_platform_catalog_manager(session_token,false);
 IF authority.status<>'authorized' THEN
  RAISE EXCEPTION 'practical blueprint authoring is not authorized' USING ERRCODE='42501';
 END IF;
 RETURN QUERY
 SELECT lesson.edition_id,lesson.title,lesson.revision,lesson.objective_id,
  scenario.id,CASE WHEN jsonb_typeof(scenario.specification->'title')='string'
    AND length(btrim(scenario.specification->>'title')) BETWEEN 1 AND 512
   THEN btrim(scenario.specification->>'title') ELSE 'Practical scenario'::text END,
  encode(public.digest(scenario.specification::text,'sha256'),'hex'),scenario.ttl_seconds
 FROM catalog.program AS program
 JOIN content.lesson AS lesson ON lesson.program_id=program.program_id
 JOIN content.approval AS approval
  ON approval.program_id=lesson.program_id
 AND approval.curriculum_version=lesson.curriculum_version
 AND approval.lesson_id=lesson.lesson_id
 AND approval.locale=lesson.locale
 AND approval.revision=lesson.revision
 JOIN simulation.scenario AS scenario
  ON scenario.program_id=lesson.program_id
 AND scenario.curriculum_version=lesson.curriculum_version
 AND scenario.objective_id=lesson.objective_id
 JOIN simulation.terminal_profile AS terminal
  ON terminal.scenario_fingerprint=public.digest(scenario.specification::text,'sha256')
 WHERE program.public_id=author_practical_blueprint_candidates.program_uuid
  AND lesson.curriculum_version=requested_curriculum
  AND lesson.locale=requested_language AND scenario.approved
 ORDER BY lesson.title COLLATE "C",lesson.revision DESC,lesson.edition_id,
  scenario.id LIMIT 200;
 IF authority.expires_at<=clock_timestamp() THEN
  RAISE EXCEPTION 'practical blueprint authoring is not authorized' USING ERRCODE='42501';
 END IF;
END
$function$;

CREATE FUNCTION examination.author_create_practical_blueprint(
 session_token text,program_uuid uuid,request_uuid uuid,
 requested_curriculum text,requested_language text,requested_edition uuid,
 requested_scenario uuid,expected_fingerprint text,requested_title text,
 requested_duration integer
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
      duration_seconds,actor_tenant_id,actor_user_id
     ) VALUES (
      request_uuid,request_uuid,program_code,program_uuid,requested_curriculum,
      requested_language,requested_edition,requested_scenario,
      expected_fingerprint,requested_title,requested_duration,
      authority.actor_tenant_id,authority.actor_user_id
     );
     INSERT INTO examination.practical_blueprint(
      id,edition_id,scenario_id,title,duration_seconds,available,
      specification,specification_hash
     ) VALUES (
      request_uuid,requested_edition,requested_scenario,requested_title,
      requested_duration,false,'{}'::jsonb,decode(repeat('00',32),'hex')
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

CREATE FUNCTION examination.author_set_practical_blueprint_availability(
 session_token text,program_uuid uuid,requested_blueprint uuid,
 expected_version bigint,request_uuid uuid,target_available boolean,
 request_rationale text
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
 authority record;
 prior examination.practical_blueprint_visibility_event%ROWTYPE;
 selected_blueprint examination.practical_blueprint%ROWTYPE;
 selected_program catalog.program%ROWTYPE;
 blueprint_program_id text;
 pinned record;
 changed_version bigint;
 outcome text;
 authorization_failure text:='unauthenticated';
BEGIN
 SELECT * INTO STRICT authority
 FROM identity.lock_platform_catalog_manager(session_token,true);
 IF authority.status<>'authorized' THEN RETURN authority.status; END IF;
 IF request_uuid IS NULL THEN RETURN 'invalid'; END IF;
 BEGIN
  PERFORM pg_advisory_xact_lock(hashtextextended(request_uuid::text,77));
  SELECT * INTO prior
  FROM examination.practical_blueprint_visibility_event AS event
  WHERE event.request_id=request_uuid;
  IF FOUND THEN
   IF prior.program_uuid=program_uuid AND prior.blueprint_id=requested_blueprint
    AND prior.expected_version=expected_version AND prior.new_available=target_available
    AND prior.rationale=request_rationale
    AND prior.actor_tenant_id=authority.actor_tenant_id
    AND prior.actor_user_id=authority.actor_user_id
   THEN outcome:='replayed'; ELSE outcome:='conflict'; END IF;
  ELSIF program_uuid IS NULL OR requested_blueprint IS NULL
   OR expected_version IS NULL OR expected_version<0
   OR target_available IS NULL OR request_rationale IS NULL
   OR length(request_rationale)>2000
   OR length(btrim(request_rationale,E' \t\n\r\v\f'))=0
  THEN outcome:='invalid';
  ELSE
   -- Learner admission takes the blueprint before its exact inputs. Publication
   -- follows that order; catalog listing itself locks only the program.
   SELECT blueprint.*
   INTO selected_blueprint
   FROM examination.practical_blueprint AS blueprint
   JOIN content.lesson AS lesson ON lesson.edition_id=blueprint.edition_id
   JOIN catalog.program AS program ON program.program_id=lesson.program_id
   WHERE blueprint.id=requested_blueprint AND program.public_id=program_uuid
   FOR UPDATE OF blueprint;
   IF NOT FOUND THEN outcome:='not_found';
   ELSE
    SELECT lesson.program_id INTO STRICT blueprint_program_id
    FROM content.lesson AS lesson
    WHERE lesson.edition_id=selected_blueprint.edition_id;
    SELECT * INTO selected_program FROM catalog.program AS program
    WHERE program.program_id=blueprint_program_id AND program.public_id=program_uuid
    FOR SHARE;
    IF NOT FOUND THEN outcome:='not_found';
    ELSIF selected_blueprint.visibility_version<>expected_version THEN outcome:='stale';
    ELSIF selected_blueprint.available=target_available THEN outcome:='no_change';
    ELSIF target_available AND NOT selected_program.listed THEN outcome:='program_unlisted';
    ELSIF target_available THEN
     SELECT * INTO pinned FROM examination.lock_practical_blueprint_input(
      selected_blueprint.edition_id,selected_blueprint.scenario_id,true
     );
     IF NOT FOUND OR pinned.program_id<>blueprint_program_id
      OR selected_blueprint.duration_seconds>pinned.ttl_seconds
      OR selected_blueprint.specification<>pinned.specification
      OR selected_blueprint.specification_hash<>pinned.scenario_fingerprint
     THEN outcome:='needs_approval'; END IF;
    END IF;
    IF outcome IS NULL THEN
     UPDATE examination.practical_blueprint AS blueprint
     SET available=target_available WHERE blueprint.id=requested_blueprint
     RETURNING blueprint.visibility_version INTO changed_version;
     INSERT INTO examination.practical_blueprint_visibility_event(
      request_id,blueprint_id,program_id,program_uuid,expected_version,
      previous_available,new_available,visibility_version,
      actor_tenant_id,actor_user_id,rationale
     ) VALUES (
      request_uuid,requested_blueprint,blueprint_program_id,program_uuid,
      expected_version,selected_blueprint.available,target_available,
      changed_version,authority.actor_tenant_id,authority.actor_user_id,
      request_rationale
     );
     outcome:='changed';
    END IF;
   END IF;
  END IF;
  IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
   SELECT FROM identity.session AS active_session
   WHERE active_session.token_hash=public.digest(session_token,'sha256')
    AND active_session.tenant_id=authority.actor_tenant_id
    AND active_session.user_id=authority.actor_user_id
    AND active_session.expires_at>clock_timestamp() AND active_session.revoked_at IS NULL
  ) THEN
   RAISE EXCEPTION 'practical blueprint visibility session expired' USING ERRCODE='P0076';
  END IF;
  IF NOT EXISTS(
   SELECT FROM identity.platform_catalog_manager AS manager
   WHERE manager.tenant_id=authority.actor_tenant_id
    AND manager.user_id=authority.actor_user_id
  ) THEN
   authorization_failure:='forbidden';
   RAISE EXCEPTION 'practical blueprint visibility authority revoked' USING ERRCODE='P0076';
  END IF;
 EXCEPTION WHEN SQLSTATE 'P0076' THEN RETURN authorization_failure;
 END;
 RETURN outcome;
END
$function$;

REVOKE ALL ON examination.browser_practical_blueprint_author_event,
 examination.practical_blueprint_visibility_event FROM PUBLIC;

REVOKE ALL ON FUNCTION
 examination.advance_practical_blueprint_visibility(),
 examination.lock_practical_blueprint_input(uuid,uuid,boolean),
 examination.practical_blueprint_author_eligible(uuid),
 examination.author_practical_blueprints(text,uuid),
 examination.author_practical_blueprint(text,uuid,uuid),
 examination.author_practical_blueprint_candidates(text,uuid,text,text),
 examination.author_create_practical_blueprint(
  text,uuid,uuid,text,text,uuid,uuid,text,text,integer
 ),
 examination.author_set_practical_blueprint_availability(
  text,uuid,uuid,bigint,uuid,boolean,text
 )
FROM PUBLIC;

COMMIT;
