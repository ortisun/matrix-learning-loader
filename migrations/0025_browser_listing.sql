BEGIN;

ALTER TABLE catalog.program
ADD COLUMN listing_version bigint NOT NULL DEFAULT 0 CHECK(listing_version>=0);

-- Every writer, including existing operator SQL, advances the same version.
-- An unrelated update cannot reset or forge the browser concurrency token.
CREATE FUNCTION catalog.advance_listing_version()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
    IF TG_OP='INSERT' THEN
        NEW.listing_version := 0;
    ELSIF NEW.listed IS DISTINCT FROM OLD.listed THEN
        NEW.listing_version := OLD.listing_version+1;
    ELSE
        NEW.listing_version := OLD.listing_version;
    END IF;
    RETURN NEW;
END
$function$;
CREATE TRIGGER advance_listing_version
BEFORE INSERT OR UPDATE ON catalog.program
FOR EACH ROW EXECUTE FUNCTION catalog.advance_listing_version();

CREATE TABLE catalog.listing_event (
    request_id uuid PRIMARY KEY,
    program_id text NOT NULL REFERENCES catalog.program(program_id),
    program_uuid uuid NOT NULL,
    expected_version bigint NOT NULL CHECK(expected_version>=0),
    previous_listed boolean NOT NULL,
    new_listed boolean NOT NULL CHECK(new_listed<>previous_listed),
    listing_version bigint NOT NULL CHECK(listing_version=expected_version+1),
    actor_tenant_id uuid NOT NULL,
    actor_user_id uuid NOT NULL,
    rationale text NOT NULL CHECK(
        length(rationale)<=2000 AND length(btrim(rationale,E' \t\n\r\v\f'))>0
    ),
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    UNIQUE(program_id,listing_version)
);

-- Actor UUIDs are an attribution snapshot: removing a membership must not erase
-- a publication decision. Session secrets and hashes are never stored here.
CREATE FUNCTION catalog.reject_listing_event_mutation()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
    RAISE EXCEPTION 'catalog listing events are immutable' USING ERRCODE='55000';
END
$function$;
CREATE TRIGGER immutable_listing_event
BEFORE UPDATE OR DELETE ON catalog.listing_event
FOR EACH ROW EXECUTE FUNCTION catalog.reject_listing_event_mutation();

CREATE FUNCTION catalog.browser_listing(session_token text,program_uuid uuid)
RETURNS TABLE(
    program_name text,listed boolean,listing_version bigint,approved_editions bigint
)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
    SELECT * INTO STRICT authority
    FROM identity.lock_platform_catalog_manager(session_token,false);
    IF authority.status<>'authorized' THEN
        RAISE EXCEPTION 'catalog listing is not authorized' USING ERRCODE='42501';
    END IF;
    RETURN QUERY
    SELECT program.name,program.listed,program.listing_version,
           (SELECT count(*)
            FROM content.lesson lesson JOIN content.approval approval
              USING(program_id,curriculum_version,lesson_id,locale,revision)
            WHERE lesson.program_id=program.program_id)
    FROM catalog.program program WHERE program.public_id=program_uuid;
    IF authority.expires_at<=clock_timestamp() THEN
        RAISE EXCEPTION 'catalog listing is not authorized' USING ERRCODE='42501';
    END IF;
END
$function$;

CREATE FUNCTION catalog.set_browser_listing(
    session_token text,program_uuid uuid,expected_version bigint,
    request_uuid uuid,target_listed boolean,request_rationale text
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
    authority record;
    prior catalog.listing_event%ROWTYPE;
    selected_program catalog.program%ROWTYPE;
    approved_edition uuid;
    changed_version bigint;
    outcome text;
    authorization_failure text := 'unauthenticated';
BEGIN
    SELECT * INTO STRICT authority
    FROM identity.lock_platform_catalog_manager(session_token,true);
    IF authority.status<>'authorized' THEN RETURN authority.status; END IF;
    IF request_uuid IS NULL THEN RETURN 'invalid'; END IF;

    -- Keep all writes in one subtransaction so expiry after a row, index, or
    -- graph-lock wait rolls back the version, audit and graph invalidation.
    BEGIN
        PERFORM pg_advisory_xact_lock(hashtextextended(request_uuid::text,25));
        SELECT * INTO prior FROM catalog.listing_event event
        WHERE event.request_id=request_uuid;
        IF FOUND THEN
            IF prior.program_uuid=program_uuid
               AND prior.expected_version=expected_version
               AND prior.new_listed=target_listed
               AND prior.rationale=request_rationale
               AND prior.actor_tenant_id=authority.actor_tenant_id
               AND prior.actor_user_id=authority.actor_user_id THEN
                outcome := 'replayed';
            ELSE
                outcome := 'conflict';
            END IF;
        ELSIF program_uuid IS NULL OR expected_version IS NULL OR expected_version<0
           OR target_listed IS NULL OR request_rationale IS NULL
           OR length(request_rationale)>2000
           OR length(btrim(request_rationale,E' \t\n\r\v\f'))=0 THEN
            outcome := 'invalid';
        ELSE
            -- Legacy UPDATE takes the program row before its AFTER trigger
            -- acquires the graph advisory lock. Preserve that order here.
            -- Refresh itself reads programs through MVCC without row locks.
            SELECT * INTO selected_program FROM catalog.program program
            WHERE program.public_id=program_uuid FOR UPDATE;
            IF NOT FOUND THEN
                outcome := 'not_found';
            ELSIF selected_program.listing_version<>expected_version THEN
                outcome := 'stale';
            ELSIF selected_program.listed=target_listed THEN
                outcome := 'no_change';
            ELSE
                IF target_listed THEN
                    -- Published views exclude unlisted programs, so readiness
                    -- comes from one exact raw approved edition. Lock that
                    -- edition and approval against withdrawal through commit.
                    SELECT lesson.edition_id INTO approved_edition
                    FROM content.lesson lesson JOIN content.approval approval
                      USING(program_id,curriculum_version,lesson_id,locale,revision)
                    WHERE lesson.program_id=selected_program.program_id
                    ORDER BY lesson.edition_id LIMIT 1
                    FOR SHARE OF lesson,approval;
                    IF NOT FOUND THEN outcome := 'needs_approval'; END IF;
                END IF;
                IF outcome IS NULL THEN
                    UPDATE catalog.program program SET listed=target_listed
                    WHERE program.program_id=selected_program.program_id
                    RETURNING program.listing_version INTO changed_version;
                    INSERT INTO catalog.listing_event(
                        request_id,program_id,program_uuid,expected_version,
                        previous_listed,new_listed,listing_version,
                        actor_tenant_id,actor_user_id,rationale
                    ) VALUES (
                        request_uuid,selected_program.program_id,program_uuid,expected_version,
                        selected_program.listed,target_listed,changed_version,
                        authority.actor_tenant_id,authority.actor_user_id,request_rationale
                    );
                    outcome := 'changed';
                END IF;
            END IF;
        END IF;

        -- The primitive locks the exact session and manager membership. These
        -- checks also catch clock expiry after waits and trigger-side changes.
        IF authority.expires_at<=clock_timestamp() OR NOT EXISTS (
            SELECT FROM identity.session active_session
            WHERE active_session.token_hash=public.digest(session_token,'sha256')
              AND active_session.tenant_id=authority.actor_tenant_id
              AND active_session.user_id=authority.actor_user_id
              AND active_session.expires_at>clock_timestamp()
              AND active_session.revoked_at IS NULL
        ) THEN
            RAISE EXCEPTION 'listing session expired' USING ERRCODE='P0025';
        END IF;
        IF NOT EXISTS (
            SELECT FROM identity.platform_catalog_manager manager
            WHERE manager.tenant_id=authority.actor_tenant_id
              AND manager.user_id=authority.actor_user_id
        ) THEN
            authorization_failure := 'forbidden';
            RAISE EXCEPTION 'listing authority revoked' USING ERRCODE='P0025';
        END IF;
    EXCEPTION WHEN SQLSTATE 'P0025' THEN
        RETURN authorization_failure;
    END;
    RETURN outcome;
END
$function$;

REVOKE ALL ON catalog.listing_event FROM PUBLIC;
REVOKE ALL ON FUNCTION catalog.advance_listing_version(),
    catalog.reject_listing_event_mutation(),catalog.browser_listing(text,uuid),
    catalog.set_browser_listing(text,uuid,bigint,uuid,boolean,text)
FROM PUBLIC;

COMMIT;
