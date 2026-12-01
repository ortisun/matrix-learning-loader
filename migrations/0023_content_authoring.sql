BEGIN;

-- New inventory writes must be structurally safe for curriculum.objective.
-- This trigger intentionally does not scan or rewrite extant inventory rows;
-- richer package validation and provenance selection remain in Rust.
CREATE FUNCTION curriculum.check_inventory_document_shape()
RETURNS trigger
LANGUAGE plpgsql
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    domain jsonb;
    objective jsonb;
BEGIN
    IF jsonb_typeof(NEW.document) IS DISTINCT FROM 'object'
       OR jsonb_typeof(NEW.document->'program') IS DISTINCT FROM 'string'
       OR jsonb_typeof(NEW.document->'version') IS DISTINCT FROM 'string'
       OR NEW.document->>'program'<>NEW.program_id
       OR NEW.document->>'version'<>NEW.version
       OR jsonb_typeof(NEW.document->'domains') IS DISTINCT FROM 'array'
       OR jsonb_array_length(NEW.document->'domains')=0 THEN
        RAISE EXCEPTION 'invalid curriculum inventory document'
            USING ERRCODE='23514',CONSTRAINT='inventory_document_shape';
    END IF;
    FOR domain IN SELECT value FROM jsonb_array_elements(NEW.document->'domains') LOOP
        IF jsonb_typeof(domain) IS DISTINCT FROM 'object'
           OR jsonb_typeof(domain->'id') IS DISTINCT FROM 'string'
           OR btrim(domain->>'id')=''
           OR jsonb_typeof(domain->'objectives') IS DISTINCT FROM 'array'
           OR jsonb_array_length(domain->'objectives')=0 THEN
            RAISE EXCEPTION 'invalid curriculum domain document'
                USING ERRCODE='23514',CONSTRAINT='inventory_document_shape';
        END IF;
        FOR objective IN SELECT value FROM jsonb_array_elements(domain->'objectives') LOOP
            IF jsonb_typeof(objective) IS DISTINCT FROM 'object'
               OR jsonb_typeof(objective->'id') IS DISTINCT FROM 'string'
               OR btrim(objective->>'id')=''
               OR jsonb_typeof(objective->'competency') IS DISTINCT FROM 'string'
               OR btrim(objective->>'competency')='' THEN
                RAISE EXCEPTION 'invalid curriculum objective document'
                    USING ERRCODE='23514',CONSTRAINT='inventory_document_shape';
            END IF;
        END LOOP;
    END LOOP;
    RETURN NEW;
END
$function$;

CREATE TRIGGER inventory_document_shape
BEFORE INSERT OR UPDATE ON curriculum.inventory
FOR EACH ROW EXECUTE FUNCTION curriculum.check_inventory_document_shape();

CREATE FUNCTION curriculum.store_inventory(
    program text,version text,document jsonb
)
RETURNS text
LANGUAGE plpgsql SECURITY INVOKER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    inserted integer;
    existing_document jsonb;
BEGIN
    IF program IS NULL OR program=''
       OR version IS NULL OR version=''
       OR document IS NULL THEN
        RETURN 'invalid';
    END IF;
    BEGIN
        INSERT INTO curriculum.inventory(program_id,version,document)
        VALUES($1,$2,$3)
        ON CONFLICT ON CONSTRAINT inventory_pkey DO NOTHING;
        GET DIAGNOSTICS inserted=ROW_COUNT;
    EXCEPTION WHEN check_violation OR foreign_key_violation THEN
        RETURN 'invalid';
    END;
    IF inserted=1 THEN RETURN 'created'; END IF;
    SELECT inventory.document INTO existing_document
    FROM curriculum.inventory inventory
    WHERE inventory.program_id=$1 AND inventory.version=$2;
    IF NOT FOUND THEN RETURN 'invalid'; END IF;
    IF existing_document=$3 THEN RETURN 'replayed'; END IF;
    RETURN 'conflict';
END
$function$;

CREATE FUNCTION content.store_lesson_draft(
    program text,curriculum text,objective text,lesson text,revision integer,
    locale text,title text,body text,sources text[]
)
RETURNS TABLE(status text,edition_id uuid)
LANGUAGE plpgsql SECURITY INVOKER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    inserted_edition uuid;
    existing record;
BEGIN
    IF program IS NULL OR program=''
       OR curriculum IS NULL OR curriculum=''
       OR objective IS NULL OR objective=''
       OR lesson IS NULL OR lesson=''
       OR revision IS NULL OR revision<=0
       OR locale IS NULL OR locale NOT IN ('en-US','pt-BR')
       OR title IS NULL OR btrim(title)='' OR body IS NULL OR btrim(body)=''
       OR coalesce(cardinality(sources),0)=0
       OR EXISTS(SELECT FROM unnest(sources) source
                 WHERE source IS NULL OR btrim(source)='') THEN
        RETURN QUERY SELECT 'invalid'::text,NULL::uuid;
        RETURN;
    END IF;
    IF NOT EXISTS (
        SELECT FROM curriculum.objective known
        WHERE known.program_id=$1 AND known.version=$2
          AND known.objective_id=$3
    ) THEN
        RETURN QUERY SELECT 'invalid'::text,NULL::uuid;
        RETURN;
    END IF;
    BEGIN
        INSERT INTO content.lesson(
            program_id,curriculum_version,objective_id,lesson_id,revision,
            locale,title,body,source_urls
        ) VALUES (
            $1,$2,$3,$4,$5,$6,$7,$8,$9
        )
        ON CONFLICT ON CONSTRAINT lesson_pkey DO NOTHING
        RETURNING content.lesson.edition_id INTO inserted_edition;
    EXCEPTION WHEN check_violation OR foreign_key_violation THEN
        RETURN QUERY SELECT 'invalid'::text,NULL::uuid;
        RETURN;
    END;
    IF inserted_edition IS NOT NULL THEN
        RETURN QUERY SELECT 'created'::text,inserted_edition;
        RETURN;
    END IF;
    SELECT stored.objective_id,stored.title,stored.body,stored.source_urls,stored.edition_id
    INTO existing
    FROM content.lesson stored
    WHERE stored.program_id=$1 AND stored.curriculum_version=$2
      AND stored.lesson_id=$4 AND stored.locale=$6 AND stored.revision=$5;
    IF existing.objective_id=$3 AND existing.title=$7
       AND existing.body=$8 AND existing.source_urls=$9 THEN
        RETURN QUERY SELECT 'replayed'::text,existing.edition_id;
    ELSE
        RETURN QUERY SELECT 'conflict'::text,NULL::uuid;
    END IF;
END
$function$;

-- Minimal immutable browser-authoring evidence. Actor identifiers are snapshots,
-- not foreign keys, so later account deletion remains possible.
CREATE TABLE content.authoring_event (
    event_id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    resource_kind text NOT NULL CHECK(resource_kind IN ('curriculum','lesson')),
    program_id text NOT NULL,
    curriculum_version text NOT NULL,
    objective_id text,
    lesson_id text,
    revision integer,
    locale text,
    edition_id uuid,
    actor_tenant_id uuid NOT NULL,
    actor_user_id uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    CHECK (
        (resource_kind='curriculum' AND objective_id IS NULL AND lesson_id IS NULL
         AND revision IS NULL AND locale IS NULL AND edition_id IS NULL)
        OR
        (resource_kind='lesson' AND objective_id IS NOT NULL AND lesson_id IS NOT NULL
         AND revision IS NOT NULL AND locale IS NOT NULL AND edition_id IS NOT NULL)
    )
);
CREATE UNIQUE INDEX one_curriculum_authoring_event
ON content.authoring_event(program_id,curriculum_version)
WHERE resource_kind='curriculum';
CREATE UNIQUE INDEX one_lesson_authoring_event
ON content.authoring_event(edition_id)
WHERE resource_kind='lesson';

CREATE FUNCTION content.reject_authoring_event_mutation()
RETURNS trigger
LANGUAGE plpgsql
SET search_path=pg_catalog
AS $function$
BEGIN
    RAISE EXCEPTION 'content authoring events are immutable' USING ERRCODE='55000';
END
$function$;
CREATE TRIGGER immutable_authoring_event
BEFORE UPDATE OR DELETE ON content.authoring_event
FOR EACH ROW EXECUTE FUNCTION content.reject_authoring_event_mutation();

-- Internal authorization primitive. It returns statuses for mutation wrappers;
-- read wrappers translate every non-authorized status to SQLSTATE 42501.
CREATE FUNCTION identity.lock_platform_catalog_manager(
    session_token text,write_access boolean
)
RETURNS TABLE(status text,actor_tenant_id uuid,actor_user_id uuid,expires_at timestamptz)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    actor_tenant uuid;
    actor_user uuid;
    actor_expiry timestamptz;
BEGIN
    IF session_token IS NULL OR octet_length(session_token)<>64
       OR session_token !~ '^[0-9A-Fa-f]{64}$' THEN
        RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid,NULL::uuid,NULL::timestamptz;
        RETURN;
    END IF;
    IF write_access THEN
        SELECT active_session.tenant_id,active_session.user_id,active_session.expires_at
        INTO actor_tenant,actor_user,actor_expiry
        FROM identity.session active_session
        WHERE active_session.token_hash=public.digest(session_token,'sha256')
          AND active_session.expires_at>clock_timestamp()
          AND active_session.revoked_at IS NULL
        FOR UPDATE;
    ELSE
        SELECT active_session.tenant_id,active_session.user_id,active_session.expires_at
        INTO actor_tenant,actor_user,actor_expiry
        FROM identity.session active_session
        WHERE active_session.token_hash=public.digest(session_token,'sha256')
          AND active_session.expires_at>clock_timestamp()
          AND active_session.revoked_at IS NULL
        FOR SHARE;
    END IF;
    IF NOT FOUND THEN
        RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid,NULL::uuid,NULL::timestamptz;
        RETURN;
    END IF;
    PERFORM FROM identity.platform_catalog_manager manager
    WHERE manager.tenant_id=actor_tenant AND manager.user_id=actor_user
    FOR SHARE;
    IF NOT FOUND THEN
        RETURN QUERY SELECT 'forbidden'::text,actor_tenant,actor_user,actor_expiry;
        RETURN;
    END IF;
    IF actor_expiry<=clock_timestamp() THEN
        RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid,NULL::uuid,NULL::timestamptz;
        RETURN;
    END IF;
    RETURN QUERY SELECT 'authorized'::text,actor_tenant,actor_user,actor_expiry;
END
$function$;

CREATE FUNCTION catalog.author_program(session_token text,program_uuid uuid)
RETURNS TABLE(program_id text,name text,listed boolean)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE authority record;
BEGIN
    SELECT * INTO STRICT authority
    FROM identity.lock_platform_catalog_manager(session_token,false);
    IF authority.status<>'authorized' THEN
        RAISE EXCEPTION 'content authoring is not authorized' USING ERRCODE='42501';
    END IF;
    RETURN QUERY
    SELECT program.program_id,program.name,program.listed
    FROM catalog.program program WHERE program.public_id=program_uuid;
END
$function$;

CREATE FUNCTION curriculum.author_curricula(session_token text,program_uuid uuid)
RETURNS TABLE(version text,objective_count bigint)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE authority record;
BEGIN
    SELECT * INTO STRICT authority
    FROM identity.lock_platform_catalog_manager(session_token,false);
    IF authority.status<>'authorized' THEN
        RAISE EXCEPTION 'content authoring is not authorized' USING ERRCODE='42501';
    END IF;
    RETURN QUERY
    SELECT inventory.version,count(objective.objective_id)::bigint
    FROM catalog.program program
    JOIN curriculum.inventory inventory ON inventory.program_id=program.program_id
    LEFT JOIN curriculum.objective objective
      ON objective.program_id=inventory.program_id AND objective.version=inventory.version
    WHERE program.public_id=program_uuid
    GROUP BY inventory.version
    ORDER BY inventory.version COLLATE "C"
    LIMIT 100;
END
$function$;

CREATE FUNCTION curriculum.author_objectives(
    session_token text,program_uuid uuid,curriculum_version text
)
RETURNS TABLE(domain_id text,objective_id text,competency text)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE authority record;
BEGIN
    SELECT * INTO STRICT authority
    FROM identity.lock_platform_catalog_manager(session_token,false);
    IF authority.status<>'authorized' THEN
        RAISE EXCEPTION 'content authoring is not authorized' USING ERRCODE='42501';
    END IF;
    RETURN QUERY
    SELECT objective.domain_id,objective.objective_id,objective.competency
    FROM catalog.program program
    JOIN curriculum.objective objective ON objective.program_id=program.program_id
    WHERE program.public_id=program_uuid AND objective.version=curriculum_version
    ORDER BY objective.domain_id COLLATE "C",objective.objective_id COLLATE "C"
    LIMIT 1000;
END
$function$;

CREATE FUNCTION content.author_lessons(session_token text,program_uuid uuid)
RETURNS TABLE(
    edition_id uuid,curriculum_version text,objective_id text,lesson_id text,
    revision integer,locale text,title text,approved boolean
)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE authority record;
BEGIN
    SELECT * INTO STRICT authority
    FROM identity.lock_platform_catalog_manager(session_token,false);
    IF authority.status<>'authorized' THEN
        RAISE EXCEPTION 'content authoring is not authorized' USING ERRCODE='42501';
    END IF;
    RETURN QUERY
    SELECT lesson.edition_id,lesson.curriculum_version,lesson.objective_id,
           lesson.lesson_id,lesson.revision,lesson.locale,lesson.title,
           EXISTS(
               SELECT FROM content.approval approval
               WHERE approval.program_id=lesson.program_id
                 AND approval.curriculum_version=lesson.curriculum_version
                 AND approval.lesson_id=lesson.lesson_id
                 AND approval.locale=lesson.locale AND approval.revision=lesson.revision
           ) AS approved
    FROM catalog.program program
    JOIN content.lesson lesson ON lesson.program_id=program.program_id
    WHERE program.public_id=program_uuid
    ORDER BY lesson.curriculum_version COLLATE "C",lesson.lesson_id COLLATE "C",
             lesson.locale,lesson.revision DESC
    LIMIT 100;
END
$function$;

CREATE FUNCTION content.author_lesson(
    session_token text,program_uuid uuid,requested_edition uuid
)
RETURNS TABLE(
    edition_id uuid,curriculum_version text,objective_id text,lesson_id text,
    revision integer,locale text,title text,approved boolean,body text,source_urls text[]
)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE authority record;
BEGIN
    SELECT * INTO STRICT authority
    FROM identity.lock_platform_catalog_manager(session_token,false);
    IF authority.status<>'authorized' THEN
        RAISE EXCEPTION 'content authoring is not authorized' USING ERRCODE='42501';
    END IF;
    RETURN QUERY
    SELECT lesson.edition_id,lesson.curriculum_version,lesson.objective_id,
           lesson.lesson_id,lesson.revision,lesson.locale,lesson.title,
           EXISTS(
               SELECT FROM content.approval approval
               WHERE approval.program_id=lesson.program_id
                 AND approval.curriculum_version=lesson.curriculum_version
                 AND approval.lesson_id=lesson.lesson_id
                 AND approval.locale=lesson.locale AND approval.revision=lesson.revision
           ) AS approved,
           lesson.body,lesson.source_urls
    FROM catalog.program program
    JOIN content.lesson lesson ON lesson.program_id=program.program_id
    WHERE program.public_id=program_uuid AND lesson.edition_id=requested_edition;
END
$function$;

CREATE FUNCTION curriculum.author_store_inventory(
    session_token text,program_uuid uuid,version text,document jsonb
)
RETURNS text
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    authority record;
    program_code text;
    stored_status text;
BEGIN
    SELECT * INTO STRICT authority
    FROM identity.lock_platform_catalog_manager(session_token,true);
    IF authority.status<>'authorized' THEN RETURN authority.status; END IF;
    SELECT program.program_id INTO program_code
    FROM catalog.program program WHERE program.public_id=program_uuid;
    IF NOT FOUND THEN RETURN 'not_found'; END IF;
    IF authority.expires_at<=clock_timestamp() THEN RETURN 'unauthenticated'; END IF;
    BEGIN
        stored_status := curriculum.store_inventory(program_code,version,document);
        IF stored_status='created' THEN
            INSERT INTO content.authoring_event(
                resource_kind,program_id,curriculum_version,
                actor_tenant_id,actor_user_id
            ) VALUES (
                'curriculum',program_code,version,
                authority.actor_tenant_id,authority.actor_user_id
            );
        END IF;
        IF authority.expires_at<=clock_timestamp() OR NOT EXISTS (
            SELECT FROM identity.session active_session
            JOIN identity.platform_catalog_manager manager
              ON manager.tenant_id=active_session.tenant_id
             AND manager.user_id=active_session.user_id
            WHERE active_session.token_hash=public.digest(session_token,'sha256')
              AND active_session.tenant_id=authority.actor_tenant_id
              AND active_session.user_id=authority.actor_user_id
              AND active_session.expires_at>clock_timestamp()
              AND active_session.revoked_at IS NULL
        ) THEN
            RAISE EXCEPTION 'author session expired' USING ERRCODE='P0001';
        END IF;
    EXCEPTION WHEN SQLSTATE 'P0001' THEN
        RETURN 'unauthenticated';
    END;
    RETURN stored_status;
END
$function$;

CREATE FUNCTION content.author_store_lesson(
    session_token text,program_uuid uuid,curriculum text,objective text,lesson text,
    revision integer,locale text,title text,body text,sources text[]
)
RETURNS TABLE(status text,edition_id uuid)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    authority record;
    program_code text;
    stored_status text;
    stored_edition uuid;
BEGIN
    SELECT * INTO STRICT authority
    FROM identity.lock_platform_catalog_manager(session_token,true);
    IF authority.status<>'authorized' THEN
        RETURN QUERY SELECT authority.status,NULL::uuid;
        RETURN;
    END IF;
    SELECT program.program_id INTO program_code
    FROM catalog.program program WHERE program.public_id=program_uuid;
    IF NOT FOUND THEN
        RETURN QUERY SELECT 'not_found'::text,NULL::uuid;
        RETURN;
    END IF;
    IF authority.expires_at<=clock_timestamp() THEN
        RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid;
        RETURN;
    END IF;
    BEGIN
        SELECT draft.status,draft.edition_id INTO STRICT stored_status,stored_edition
        FROM content.store_lesson_draft(
            program_code,curriculum,objective,lesson,revision,locale,title,body,sources
        ) draft;
        IF stored_status='created' THEN
            INSERT INTO content.authoring_event(
                resource_kind,program_id,curriculum_version,objective_id,
                lesson_id,revision,locale,edition_id,actor_tenant_id,actor_user_id
            ) VALUES (
                'lesson',program_code,curriculum,objective,
                lesson,revision,locale,stored_edition,
                authority.actor_tenant_id,authority.actor_user_id
            );
        END IF;
        IF authority.expires_at<=clock_timestamp() OR NOT EXISTS (
            SELECT FROM identity.session active_session
            JOIN identity.platform_catalog_manager manager
              ON manager.tenant_id=active_session.tenant_id
             AND manager.user_id=active_session.user_id
            WHERE active_session.token_hash=public.digest(session_token,'sha256')
              AND active_session.tenant_id=authority.actor_tenant_id
              AND active_session.user_id=authority.actor_user_id
              AND active_session.expires_at>clock_timestamp()
              AND active_session.revoked_at IS NULL
        ) THEN
            RAISE EXCEPTION 'author session expired' USING ERRCODE='P0001';
        END IF;
    EXCEPTION WHEN SQLSTATE 'P0001' THEN
        RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid;
        RETURN;
    END;
    RETURN QUERY SELECT stored_status,stored_edition;
END
$function$;

REVOKE ALL ON content.authoring_event FROM PUBLIC;
REVOKE ALL ON FUNCTION curriculum.check_inventory_document_shape(),
    curriculum.store_inventory(text,text,jsonb),
    content.store_lesson_draft(text,text,text,text,integer,text,text,text,text[]),
    content.reject_authoring_event_mutation(),
    identity.lock_platform_catalog_manager(text,boolean),
    catalog.author_program(text,uuid),
    curriculum.author_curricula(text,uuid),
    curriculum.author_objectives(text,uuid,text),
    content.author_lessons(text,uuid),
    content.author_lesson(text,uuid,uuid),
    curriculum.author_store_inventory(text,uuid,text,jsonb),
    content.author_store_lesson(text,uuid,text,text,text,integer,text,text,text,text[])
FROM PUBLIC;

COMMIT;
