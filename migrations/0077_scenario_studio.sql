BEGIN;

-- Browser scenarios use the existing passive container provider document. The
-- provider's Scenario::load remains the authoritative nested validator; this
-- boundary only rejects unsupported top-level artifacts and pins the fields
-- that identify a revision in the studio.
CREATE FUNCTION simulation.valid_browser_scenario_document(
 requested_document jsonb,requested_objective text
)
RETURNS boolean LANGUAGE plpgsql IMMUTABLE
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE canonical_bytes integer;
BEGIN
 IF requested_document IS NULL
  OR jsonb_typeof(requested_document) IS DISTINCT FROM 'object'
  OR requested_objective IS NULL OR requested_objective=''
 THEN RETURN false; END IF;

 canonical_bytes:=octet_length(convert_to(requested_document::text,'UTF8'));
 -- HTTP rejects source documents over 65536 UTF-8 bytes. JSONB's canonical
 -- text can add separator whitespace, so SQL admits at most the 2x envelope.
 IF canonical_bytes>131072
  OR NOT requested_document ?& ARRAY[
   'id','version','objective','title','instructions','source','files',
   'reference_from','reference_file','criteria'
  ]
  OR requested_document-ARRAY[
   'id','version','objective','title','instructions','source','files',
   'reference_from','reference_file','criteria','troubleshooting'
  ]<>'{}'::jsonb
  OR jsonb_typeof(requested_document->'id') IS DISTINCT FROM 'string'
  OR length(requested_document->>'id') NOT BETWEEN 1 AND 80
  OR requested_document->>'id' IN ('.','..')
  OR requested_document->>'id' !~ '^[A-Za-z0-9._-]+$'
  OR jsonb_typeof(requested_document->'version') IS DISTINCT FROM 'number'
  OR requested_document->>'version' !~ '^[0-9]+$'
  OR length(requested_document->>'version')>10
  OR (requested_document->>'version')::numeric NOT BETWEEN 1 AND 4294967295
  OR jsonb_typeof(requested_document->'objective') IS DISTINCT FROM 'string'
  OR requested_document->>'objective'<>requested_objective
  OR jsonb_typeof(requested_document->'title') IS DISTINCT FROM 'string'
  OR requested_document->>'title'<>btrim(requested_document->>'title')
  OR length(requested_document->>'title') NOT BETWEEN 1 AND 512
  OR requested_document->>'title' ~ '[[:cntrl:]]'
  OR jsonb_typeof(requested_document->'instructions') IS DISTINCT FROM 'string'
  OR length(btrim(requested_document->>'instructions'))=0
  OR jsonb_typeof(requested_document->'source') IS DISTINCT FROM 'string'
  OR requested_document->>'source' !~ '^https://[^[:space:]]+$'
  OR jsonb_typeof(requested_document->'files') IS DISTINCT FROM 'array'
  OR jsonb_typeof(requested_document->'reference_from') IS DISTINCT FROM 'string'
  OR jsonb_typeof(requested_document->'reference_file') IS DISTINCT FROM 'string'
  OR jsonb_typeof(requested_document->'criteria') IS DISTINCT FROM 'array'
  OR (requested_document ? 'troubleshooting' AND
      jsonb_typeof(requested_document->'troubleshooting') NOT IN ('object','null'))
 THEN RETURN false; END IF;
 RETURN true;
EXCEPTION WHEN numeric_value_out_of_range OR invalid_text_representation THEN
 RETURN false;
END
$function$;

-- Actor identifiers are immutable snapshots, deliberately without membership
-- foreign keys. The event also makes replay comparison independent of mutable
-- catalog display data.
CREATE TABLE simulation.browser_scenario_author_event (
 event_id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
 scenario_id uuid NOT NULL UNIQUE REFERENCES simulation.scenario(id),
 program_id text NOT NULL,
 program_uuid uuid NOT NULL,
 curriculum_version text NOT NULL,
 objective_id text NOT NULL,
 scenario_code text NOT NULL,
 revision bigint NOT NULL CHECK(revision BETWEEN 1 AND 4294967295),
 title text NOT NULL CHECK(length(title) BETWEEN 1 AND 512),
 ttl_seconds integer NOT NULL CHECK(ttl_seconds BETWEEN 5 AND 7200),
 document jsonb NOT NULL CHECK(
  jsonb_typeof(document)='object'
  AND octet_length(convert_to(document::text,'UTF8'))<=131072
 ),
 actor_tenant_id uuid NOT NULL,
 actor_user_id uuid NOT NULL,
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 UNIQUE(program_id,curriculum_version,objective_id,scenario_code,revision)
);

CREATE TABLE simulation.browser_scenario_review_event (
 event_id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
 scenario_id uuid NOT NULL UNIQUE
  REFERENCES simulation.browser_scenario_author_event(scenario_id),
 actor_tenant_id uuid NOT NULL,
 actor_user_id uuid NOT NULL,
 approval_xid xid8 NOT NULL DEFAULT pg_current_xact_id(),
 material_digest text NOT NULL CHECK(material_digest ~ '^[0-9a-f]{64}$'),
 rationale text NOT NULL CHECK(
  length(rationale) BETWEEN 1 AND 2000
  AND length(btrim(rationale,E' \t\n\r'))>0
  AND translate(rationale,E'\n\r\t','') !~ '[[:cntrl:]]'
 ),
 created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);

CREATE FUNCTION simulation.reject_browser_scenario_event_mutation()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
 RAISE EXCEPTION 'browser scenario events are immutable' USING ERRCODE='55000';
END
$function$;
CREATE TRIGGER immutable_browser_scenario_author_event
BEFORE UPDATE OR DELETE ON simulation.browser_scenario_author_event
FOR EACH ROW EXECUTE FUNCTION simulation.reject_browser_scenario_event_mutation();
CREATE TRIGGER immutable_browser_scenario_review_event
BEFORE UPDATE OR DELETE ON simulation.browser_scenario_review_event
FOR EACH ROW EXECUTE FUNCTION simulation.reject_browser_scenario_event_mutation();

CREATE FUNCTION simulation.scenario_material_digest(requested_scenario uuid)
RETURNS text LANGUAGE sql STABLE STRICT SECURITY INVOKER
SET search_path=pg_catalog,pg_temp AS $function$
 SELECT encode(public.digest(convert_to(jsonb_build_object(
  'scenario_id',scenario.id,'program',scenario.program_id,
  'curriculum',scenario.curriculum_version,'objective',scenario.objective_id,
  'scenario_code',authored.scenario_code,'revision',authored.revision,
  'ttl_seconds',scenario.ttl_seconds,'document',scenario.specification
 )::text,'UTF8'),'sha256'),'hex')
 FROM simulation.scenario AS scenario
 JOIN simulation.browser_scenario_author_event AS authored
  ON authored.scenario_id=scenario.id
 WHERE scenario.id=requested_scenario
$function$;

CREATE FUNCTION simulation.check_browser_scenario_author_event()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
DECLARE pinned simulation.scenario%ROWTYPE;
BEGIN
 SELECT scenario.* INTO pinned FROM simulation.scenario AS scenario
 WHERE scenario.id=NEW.scenario_id FOR NO KEY UPDATE;
 IF NOT FOUND OR pinned.approved
  OR pinned.program_id IS DISTINCT FROM NEW.program_id
  OR pinned.curriculum_version IS DISTINCT FROM NEW.curriculum_version
  OR pinned.objective_id IS DISTINCT FROM NEW.objective_id
  OR pinned.ttl_seconds IS DISTINCT FROM NEW.ttl_seconds
  OR pinned.specification IS DISTINCT FROM NEW.document
  OR NOT simulation.valid_browser_scenario_document(NEW.document,NEW.objective_id)
  OR NEW.scenario_code IS DISTINCT FROM NEW.document->>'id'
  OR NEW.revision IS DISTINCT FROM (NEW.document->>'version')::bigint
  OR NEW.title IS DISTINCT FROM NEW.document->>'title'
  OR NOT EXISTS(
   SELECT FROM catalog.program AS program
   WHERE program.program_id=NEW.program_id AND program.public_id=NEW.program_uuid
  )
  OR NOT EXISTS(
   SELECT FROM curriculum.objective AS objective
   WHERE objective.program_id=NEW.program_id
    AND objective.version=NEW.curriculum_version
    AND objective.objective_id=NEW.objective_id
  )
 THEN
  RAISE EXCEPTION 'browser scenario does not match its author event'
   USING ERRCODE='23514',CONSTRAINT='browser_scenario_author_event';
 END IF;
 RETURN NEW;
END
$function$;
CREATE TRIGGER check_browser_scenario_author_event
BEFORE INSERT ON simulation.browser_scenario_author_event
FOR EACH ROW EXECUTE FUNCTION simulation.check_browser_scenario_author_event();

CREATE FUNCTION simulation.check_browser_scenario_review_event()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authored simulation.browser_scenario_author_event%ROWTYPE;
BEGIN
 SELECT event.* INTO authored
 FROM simulation.browser_scenario_author_event AS event
 JOIN simulation.scenario AS scenario ON scenario.id=event.scenario_id
 WHERE event.scenario_id=NEW.scenario_id AND NOT scenario.approved
 FOR NO KEY UPDATE OF scenario;
 IF NOT FOUND OR authored.actor_user_id=NEW.actor_user_id
  OR NEW.material_digest IS DISTINCT FROM
     simulation.scenario_material_digest(NEW.scenario_id)
 THEN
  RAISE EXCEPTION 'invalid browser scenario review event'
   USING ERRCODE='23514',CONSTRAINT='browser_scenario_review_event';
 END IF;
 RETURN NEW;
END
$function$;
CREATE TRIGGER check_browser_scenario_review_event
BEFORE INSERT ON simulation.browser_scenario_review_event
FOR EACH ROW EXECUTE FUNCTION simulation.check_browser_scenario_review_event();

-- Browser-authored material is immutable. For those rows approved is a
-- projection of the immutable review event, which blocks a direct unaudited
-- toggle while leaving every legacy/operator scenario unchanged.
CREATE FUNCTION simulation.guard_browser_scenario_mutation()
RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authored simulation.browser_scenario_author_event%ROWTYPE;
BEGIN
 SELECT event.* INTO authored FROM simulation.browser_scenario_author_event AS event
 WHERE event.scenario_id=OLD.id;
 IF NOT FOUND THEN RETURN CASE WHEN TG_OP='DELETE' THEN OLD ELSE NEW END; END IF;
 IF TG_OP='DELETE' THEN
  RAISE EXCEPTION 'browser scenarios are immutable' USING ERRCODE='55000';
 END IF;
 IF NEW.id IS DISTINCT FROM authored.scenario_id
  OR NEW.program_id IS DISTINCT FROM authored.program_id
  OR NEW.curriculum_version IS DISTINCT FROM authored.curriculum_version
  OR NEW.objective_id IS DISTINCT FROM authored.objective_id
  OR NEW.specification IS DISTINCT FROM authored.document
  OR NEW.ttl_seconds IS DISTINCT FROM authored.ttl_seconds
 THEN
  RAISE EXCEPTION 'browser scenario revisions are immutable' USING ERRCODE='55000';
 END IF;
 -- Retirement is an operator safety action and keeps the immutable approval
 -- history. Re-enabling requires an exact review event inserted by this same
 -- transaction; an old event can never act as a standing allowlist.
 IF NEW.approved AND NOT OLD.approved AND NOT EXISTS(
  SELECT FROM simulation.browser_scenario_review_event AS review
  WHERE review.scenario_id=OLD.id
   AND review.material_digest=simulation.scenario_material_digest(OLD.id)
   AND review.approval_xid=pg_current_xact_id_if_assigned()
 ) THEN
  RAISE EXCEPTION 'browser scenario approval requires its review event'
   USING ERRCODE='55000';
 END IF;
 RETURN NEW;
END
$function$;
CREATE TRIGGER guard_browser_scenario_mutation
BEFORE UPDATE OR DELETE ON simulation.scenario
FOR EACH ROW EXECUTE FUNCTION simulation.guard_browser_scenario_mutation();

-- This deferred check makes the review audit and canonical approval one atomic
-- invariant while permitting the approval function to insert audit first.
-- It also runs when the restricted caller commits, after the approving definer
-- function has returned and its privileges are no longer in effect.
CREATE FUNCTION simulation.enforce_browser_scenario_review_commit()
RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
 IF NOT EXISTS(
  SELECT FROM simulation.scenario AS scenario
  WHERE scenario.id=NEW.scenario_id AND scenario.approved
   AND simulation.scenario_material_digest(scenario.id)=NEW.material_digest
 ) THEN
  RAISE EXCEPTION 'browser scenario review was not applied atomically'
   USING ERRCODE='23514',CONSTRAINT='browser_scenario_review_applied';
 END IF;
 RETURN NULL;
END
$function$;
CREATE CONSTRAINT TRIGGER browser_scenario_review_applied
AFTER INSERT ON simulation.browser_scenario_review_event
DEFERRABLE INITIALLY DEFERRED FOR EACH ROW
EXECUTE FUNCTION simulation.enforce_browser_scenario_review_commit();

CREATE FUNCTION simulation.author_scenarios(session_token text,requested_program uuid)
RETURNS TABLE(
 scenario_id uuid,program_uuid uuid,program_name text,curriculum_version text,
 objective_id text,scenario_code text,revision bigint,title text,
 ttl_seconds integer,approved boolean,terminal_enabled boolean
)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
 SELECT * INTO STRICT authority
 FROM identity.lock_platform_catalog_manager(session_token,false);
 IF authority.status<>'authorized' THEN
  RAISE EXCEPTION 'scenario authoring is not authorized' USING ERRCODE='42501';
 END IF;
 RETURN QUERY
 SELECT scenario.id,program.public_id,program.name,scenario.curriculum_version,
  scenario.objective_id,authored.scenario_code,authored.revision,authored.title,
  scenario.ttl_seconds,scenario.approved,EXISTS(
   SELECT FROM simulation.terminal_profile AS terminal
   WHERE terminal.scenario_fingerprint=public.digest(scenario.specification::text,'sha256')
  )
 FROM simulation.browser_scenario_author_event AS authored
 JOIN simulation.scenario AS scenario ON scenario.id=authored.scenario_id
 JOIN catalog.program AS program ON program.program_id=scenario.program_id
 WHERE program.public_id=requested_program
 ORDER BY authored.created_at DESC,scenario.id DESC LIMIT 200;
 IF authority.expires_at<=clock_timestamp() THEN
  RAISE EXCEPTION 'scenario authoring is not authorized' USING ERRCODE='42501';
 END IF;
END
$function$;

CREATE FUNCTION simulation.reviewer_scenarios(session_token text)
RETURNS TABLE(
 scenario_id uuid,program_uuid uuid,program_name text,curriculum_version text,
 objective_id text,scenario_code text,revision bigint,title text,
 ttl_seconds integer,approved boolean,terminal_enabled boolean
)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
 SELECT * INTO STRICT authority
 FROM identity.lock_platform_content_reviewer(session_token,false);
 IF authority.status<>'authorized' THEN
  RAISE EXCEPTION 'scenario review is not authorized' USING ERRCODE='42501';
 END IF;
 RETURN QUERY
 SELECT scenario.id,program.public_id,program.name,scenario.curriculum_version,
  scenario.objective_id,authored.scenario_code,authored.revision,authored.title,
  scenario.ttl_seconds,scenario.approved,EXISTS(
   SELECT FROM simulation.terminal_profile AS terminal
   WHERE terminal.scenario_fingerprint=public.digest(scenario.specification::text,'sha256')
  )
 FROM simulation.browser_scenario_author_event AS authored
 JOIN simulation.scenario AS scenario ON scenario.id=authored.scenario_id
 JOIN catalog.program AS program ON program.program_id=scenario.program_id
 WHERE NOT EXISTS(
  SELECT FROM simulation.browser_scenario_review_event AS reviewed
  WHERE reviewed.scenario_id=scenario.id
 )
 ORDER BY scenario.approved,authored.created_at,scenario.id LIMIT 200;
 IF authority.expires_at<=clock_timestamp() THEN
  RAISE EXCEPTION 'scenario review is not authorized' USING ERRCODE='42501';
 END IF;
END
$function$;

CREATE FUNCTION simulation.author_scenario(
 session_token text,requested_program uuid,requested_scenario uuid
)
RETURNS TABLE(
 scenario_id uuid,program_uuid uuid,program_name text,curriculum_version text,
 objective_id text,scenario_code text,revision bigint,title text,
 ttl_seconds integer,approved boolean,terminal_enabled boolean,
 document text,digest text,rationale text
)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
 SELECT * INTO STRICT authority
 FROM identity.lock_platform_catalog_manager(session_token,false);
 IF authority.status<>'authorized' THEN
  RAISE EXCEPTION 'scenario authoring is not authorized' USING ERRCODE='42501';
 END IF;
 RETURN QUERY
 SELECT scenario.id,program.public_id,program.name,scenario.curriculum_version,
  scenario.objective_id,authored.scenario_code,authored.revision,authored.title,
  scenario.ttl_seconds,scenario.approved,EXISTS(
   SELECT FROM simulation.terminal_profile AS terminal
   WHERE terminal.scenario_fingerprint=public.digest(scenario.specification::text,'sha256')
  ),scenario.specification::text,simulation.scenario_material_digest(scenario.id),
  reviewed.rationale
 FROM simulation.browser_scenario_author_event AS authored
 JOIN simulation.scenario AS scenario ON scenario.id=authored.scenario_id
 JOIN catalog.program AS program ON program.program_id=scenario.program_id
 LEFT JOIN simulation.browser_scenario_review_event AS reviewed
  ON reviewed.scenario_id=scenario.id
 WHERE program.public_id=requested_program
  AND scenario.id=requested_scenario;
 IF authority.expires_at<=clock_timestamp() THEN
  RAISE EXCEPTION 'scenario authoring is not authorized' USING ERRCODE='42501';
 END IF;
END
$function$;

CREATE FUNCTION simulation.reviewer_scenario(
 session_token text,requested_scenario uuid
)
RETURNS TABLE(
 scenario_id uuid,program_uuid uuid,program_name text,curriculum_version text,
 objective_id text,scenario_code text,revision bigint,title text,
 ttl_seconds integer,approved boolean,terminal_enabled boolean,
 document text,digest text,rationale text
)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
 SELECT * INTO STRICT authority
 FROM identity.lock_platform_content_reviewer(session_token,false);
 IF authority.status<>'authorized' THEN
  RAISE EXCEPTION 'scenario review is not authorized' USING ERRCODE='42501';
 END IF;
 RETURN QUERY
 SELECT scenario.id,program.public_id,program.name,scenario.curriculum_version,
  scenario.objective_id,authored.scenario_code,authored.revision,authored.title,
  scenario.ttl_seconds,scenario.approved,EXISTS(
   SELECT FROM simulation.terminal_profile AS terminal
   WHERE terminal.scenario_fingerprint=public.digest(scenario.specification::text,'sha256')
  ),scenario.specification::text,simulation.scenario_material_digest(scenario.id),
  reviewed.rationale
 FROM simulation.browser_scenario_author_event AS authored
 JOIN simulation.scenario AS scenario ON scenario.id=authored.scenario_id
 JOIN catalog.program AS program ON program.program_id=scenario.program_id
 LEFT JOIN simulation.browser_scenario_review_event AS reviewed
  ON reviewed.scenario_id=scenario.id
 WHERE scenario.id=requested_scenario;
 IF authority.expires_at<=clock_timestamp() THEN
  RAISE EXCEPTION 'scenario review is not authorized' USING ERRCODE='42501';
 END IF;
END
$function$;

CREATE FUNCTION simulation.author_store_scenario(
 session_token text,program_uuid uuid,request_uuid uuid,
 requested_curriculum text,requested_objective text,requested_ttl integer,
 requested_document jsonb
)
RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
 authority record;
 prior simulation.browser_scenario_author_event%ROWTYPE;
 program_code text;
 outcome text;
 authorization_failure text:='unauthenticated';
BEGIN
 SELECT * INTO STRICT authority
 FROM identity.lock_platform_catalog_manager(session_token,true);
 IF authority.status<>'authorized' THEN RETURN authority.status; END IF;
 IF request_uuid IS NULL THEN RETURN 'invalid'; END IF;
 BEGIN
  PERFORM pg_advisory_xact_lock(hashtextextended(request_uuid::text,77));
  SELECT event.* INTO prior
  FROM simulation.browser_scenario_author_event AS event
  WHERE event.scenario_id=request_uuid;
  IF FOUND THEN
   IF prior.program_uuid=program_uuid
    AND prior.curriculum_version=requested_curriculum
    AND prior.objective_id=requested_objective
    AND prior.ttl_seconds=requested_ttl AND prior.document=requested_document
    AND prior.actor_tenant_id=authority.actor_tenant_id
    AND prior.actor_user_id=authority.actor_user_id
   THEN outcome:='replayed'; ELSE outcome:='conflict'; END IF;
  ELSIF EXISTS(SELECT FROM simulation.scenario AS scenario WHERE scenario.id=request_uuid) THEN
   outcome:='conflict';
  ELSIF request_uuid='00000000-0000-0000-0000-000000000000'
   OR program_uuid IS NULL OR requested_curriculum IS NULL OR requested_curriculum=''
   OR requested_objective IS NULL OR requested_objective=''
   OR requested_ttl IS NULL OR requested_ttl NOT BETWEEN 5 AND 7200
   OR NOT simulation.valid_browser_scenario_document(
    requested_document,requested_objective
   )
  THEN outcome:='invalid';
  ELSE
   SELECT program.program_id INTO program_code
   FROM catalog.program AS program WHERE program.public_id=program_uuid FOR SHARE;
   IF NOT FOUND OR NOT EXISTS(
    SELECT FROM curriculum.objective AS objective
    WHERE objective.program_id=program_code
     AND objective.version=requested_curriculum
     AND objective.objective_id=requested_objective
   ) THEN outcome:='not_found';
   ELSIF EXISTS(
    SELECT FROM simulation.browser_scenario_author_event AS event
    WHERE event.program_id=program_code
     AND event.curriculum_version=requested_curriculum
     AND event.objective_id=requested_objective
     AND event.scenario_code=requested_document->>'id'
     AND event.revision=(requested_document->>'version')::bigint
   ) THEN outcome:='conflict';
   ELSE
    BEGIN
     INSERT INTO simulation.scenario(
      id,program_id,curriculum_version,objective_id,specification,
      ttl_seconds,approved
     ) VALUES (
      request_uuid,program_code,requested_curriculum,requested_objective,
      requested_document,requested_ttl,false
     );
     INSERT INTO simulation.browser_scenario_author_event(
      scenario_id,program_id,program_uuid,curriculum_version,objective_id,
      scenario_code,revision,title,ttl_seconds,document,
      actor_tenant_id,actor_user_id
     ) VALUES (
      request_uuid,program_code,program_uuid,requested_curriculum,
      requested_objective,requested_document->>'id',
      (requested_document->>'version')::bigint,requested_document->>'title',
      requested_ttl,requested_document,
      authority.actor_tenant_id,authority.actor_user_id
     );
     outcome:='created';
    EXCEPTION WHEN unique_violation THEN outcome:='conflict';
    END;
   END IF;
  END IF;
  IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
   SELECT FROM identity.session AS active_session
   WHERE active_session.token_hash=public.digest(session_token,'sha256')
    AND active_session.tenant_id=authority.actor_tenant_id
    AND active_session.user_id=authority.actor_user_id
    AND active_session.expires_at>clock_timestamp()
    AND active_session.revoked_at IS NULL
  ) THEN
   RAISE EXCEPTION 'scenario author session expired' USING ERRCODE='P0077';
  END IF;
  IF NOT EXISTS(
   SELECT FROM identity.platform_catalog_manager AS manager
   WHERE manager.tenant_id=authority.actor_tenant_id
    AND manager.user_id=authority.actor_user_id
  ) THEN
   authorization_failure:='forbidden';
   RAISE EXCEPTION 'scenario author authority revoked' USING ERRCODE='P0077';
  END IF;
 EXCEPTION WHEN SQLSTATE 'P0077' THEN
  RETURN authorization_failure;
 END;
 RETURN outcome;
END
$function$;

CREATE FUNCTION simulation.approve_browser_scenario(
 session_token text,requested_scenario uuid,requested_digest text,
 requested_rationale text
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
 authority record;
 selected simulation.scenario%ROWTYPE;
 authored simulation.browser_scenario_author_event%ROWTYPE;
 reviewed simulation.browser_scenario_review_event%ROWTYPE;
 actual_digest text;
 outcome text;
 authorization_failure text:='unauthenticated';
BEGIN
 SELECT * INTO STRICT authority
 FROM identity.lock_platform_content_reviewer(session_token,true);
 IF authority.status<>'authorized' THEN RETURN authority.status; END IF;
 IF requested_scenario IS NULL OR requested_digest IS NULL
  OR requested_digest!~'^[0-9a-f]{64}$'
  OR requested_rationale IS NULL
  OR length(requested_rationale) NOT BETWEEN 1 AND 2000
  OR length(btrim(requested_rationale,E' \t\n\r'))=0
  OR translate(requested_rationale,E'\n\r\t','') ~ '[[:cntrl:]]'
 THEN RETURN 'invalid'; END IF;
 BEGIN
  SELECT scenario.* INTO selected FROM simulation.scenario AS scenario
  JOIN simulation.browser_scenario_author_event AS event
   ON event.scenario_id=scenario.id
  WHERE scenario.id=requested_scenario FOR UPDATE OF scenario;
  IF NOT FOUND THEN outcome:='not_found';
  ELSE
   SELECT event.* INTO STRICT authored
   FROM simulation.browser_scenario_author_event AS event
   WHERE event.scenario_id=selected.id;
   actual_digest:=simulation.scenario_material_digest(selected.id);
   SELECT event.* INTO reviewed
   FROM simulation.browser_scenario_review_event AS event
   WHERE event.scenario_id=selected.id;
   IF reviewed.scenario_id IS NOT NULL THEN
    IF reviewed.material_digest=requested_digest
     AND reviewed.rationale=requested_rationale
     AND reviewed.actor_tenant_id=authority.actor_tenant_id
     AND reviewed.actor_user_id=authority.actor_user_id
    THEN outcome:='replayed'; ELSE outcome:='conflict'; END IF;
   ELSIF selected.approved THEN outcome:='conflict';
   ELSIF actual_digest IS DISTINCT FROM requested_digest THEN outcome:='conflict';
   ELSIF authored.actor_user_id=authority.actor_user_id THEN outcome:='self_review';
   ELSE
    INSERT INTO simulation.browser_scenario_review_event(
     scenario_id,actor_tenant_id,actor_user_id,material_digest,rationale
    ) VALUES (
     selected.id,authority.actor_tenant_id,authority.actor_user_id,
     requested_digest,requested_rationale
    );
    UPDATE simulation.scenario AS scenario SET approved=true
    WHERE scenario.id=selected.id;
    outcome:='created';
   END IF;
  END IF;
  IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
   SELECT FROM identity.session AS active_session
   WHERE active_session.token_hash=public.digest(session_token,'sha256')
    AND active_session.tenant_id=authority.actor_tenant_id
    AND active_session.user_id=authority.actor_user_id
    AND active_session.expires_at>clock_timestamp()
    AND active_session.revoked_at IS NULL
  ) THEN
   RAISE EXCEPTION 'scenario reviewer session expired' USING ERRCODE='P0077';
  END IF;
  IF NOT EXISTS(
   SELECT FROM identity.platform_content_reviewer AS reviewer
   WHERE reviewer.tenant_id=authority.actor_tenant_id
    AND reviewer.user_id=authority.actor_user_id
  ) THEN
   authorization_failure:='forbidden';
   RAISE EXCEPTION 'scenario reviewer authority revoked' USING ERRCODE='P0077';
  END IF;
 EXCEPTION WHEN SQLSTATE 'P0077' THEN RETURN authorization_failure;
 END;
 RETURN outcome;
END
$function$;

REVOKE ALL ON simulation.browser_scenario_author_event,
 simulation.browser_scenario_review_event FROM PUBLIC;
REVOKE ALL ON FUNCTION
 simulation.valid_browser_scenario_document(jsonb,text),
 simulation.reject_browser_scenario_event_mutation(),
 simulation.scenario_material_digest(uuid),
 simulation.check_browser_scenario_author_event(),
 simulation.check_browser_scenario_review_event(),
 simulation.guard_browser_scenario_mutation(),
 simulation.enforce_browser_scenario_review_commit(),
 simulation.author_scenarios(text,uuid),
 simulation.reviewer_scenarios(text),
 simulation.author_scenario(text,uuid,uuid),
 simulation.reviewer_scenario(text,uuid),
 simulation.author_store_scenario(text,uuid,uuid,text,text,integer,jsonb),
 simulation.approve_browser_scenario(text,uuid,text,text)
FROM PUBLIC;

COMMIT;
