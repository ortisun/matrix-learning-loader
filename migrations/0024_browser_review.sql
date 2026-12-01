BEGIN;

-- Platform editorial review is independent of catalog management and is bound
-- to one exact tenant membership. Operators alone manage this private table.
CREATE TABLE identity.platform_content_reviewer (
    tenant_id uuid NOT NULL,
    user_id uuid NOT NULL,
    granted_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    granted_by text NOT NULL DEFAULT session_user
        CHECK(length(btrim(granted_by)) BETWEEN 1 AND 256),
    PRIMARY KEY(tenant_id,user_id),
    FOREIGN KEY(tenant_id,user_id) REFERENCES identity.membership(tenant_id,user_id)
        ON DELETE CASCADE
);

-- The canonical approval remains content.approval so legacy CLI readers and
-- writers retain their existing contract. This private event attributes only
-- approvals actually created through the browser review command.
CREATE TABLE content.browser_review_event (
    event_id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    edition_id uuid NOT NULL UNIQUE REFERENCES content.lesson(edition_id),
    actor_tenant_id uuid NOT NULL,
    actor_user_id uuid NOT NULL,
    material_digest text NOT NULL CHECK(material_digest ~ '^[0-9a-f]{64}$'),
    rationale text NOT NULL CHECK(btrim(rationale)<>''),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);

CREATE FUNCTION content.reject_browser_review_event_mutation()
RETURNS trigger
LANGUAGE plpgsql
SET search_path=pg_catalog
AS $function$
BEGIN
    RAISE EXCEPTION 'browser review events are immutable' USING ERRCODE='55000';
END
$function$;

CREATE TRIGGER immutable_browser_review_event
BEFORE UPDATE OR DELETE ON content.browser_review_event
FOR EACH ROW EXECUTE FUNCTION content.reject_browser_review_event_mutation();

-- Hash every field that identifies or renders an exact lesson edition. JSONB's
-- canonical textual representation makes the byte input deterministic.
CREATE FUNCTION content.lesson_material_digest(
    program text,curriculum text,objective text,lesson text,revision integer,
    locale text,title text,body text,sources text[]
)
RETURNS text
LANGUAGE sql IMMUTABLE STRICT SECURITY INVOKER
SET search_path=pg_catalog,pg_temp
AS $function$
    SELECT encode(
        public.digest(
            convert_to(jsonb_build_object(
                'program',$1,'curriculum',$2,'objective',$3,'lesson',$4,
                'revision',$5,'locale',$6,'title',$7,'body',$8,'sources',$9
            )::text,'UTF8'),
            'sha256'
        ),
        'hex'
    )
$function$;

-- Internal locking primitive shared by the review read and write functions.
-- A write takes the session row strongly enough to linearize revocation; both
-- paths lock the exact grant before exposing editorial material.
CREATE FUNCTION identity.lock_platform_content_reviewer(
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
    PERFORM FROM identity.platform_content_reviewer reviewer
    WHERE reviewer.tenant_id=actor_tenant AND reviewer.user_id=actor_user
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

CREATE FUNCTION content.can_review(session_token text)
RETURNS boolean
LANGUAGE plpgsql STABLE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
BEGIN
    IF session_token IS NULL OR octet_length(session_token)<>64
       OR session_token !~ '^[0-9A-Fa-f]{64}$' THEN
        RETURN false;
    END IF;
    RETURN EXISTS (
        SELECT FROM identity.session active_session
        JOIN identity.platform_content_reviewer reviewer
          ON reviewer.tenant_id=active_session.tenant_id
         AND reviewer.user_id=active_session.user_id
        WHERE active_session.token_hash=public.digest(session_token,'sha256')
          AND active_session.expires_at>statement_timestamp()
          AND active_session.revoked_at IS NULL
    );
END
$function$;

CREATE FUNCTION content.reviewer_queue(session_token text)
RETURNS TABLE(
    program_public_id uuid,program_name text,edition_id uuid,
    curriculum_version text,lesson_id text,revision integer,locale text,title text
)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE authority record;
BEGIN
    SELECT * INTO STRICT authority
    FROM identity.lock_platform_content_reviewer(session_token,false);
    IF authority.status<>'authorized' THEN
        RAISE EXCEPTION 'content review is not authorized' USING ERRCODE='42501';
    END IF;
    RETURN QUERY
    SELECT program.public_id,program.name,lesson.edition_id,
           lesson.curriculum_version,lesson.lesson_id,lesson.revision,
           lesson.locale,lesson.title
    FROM content.lesson lesson
    JOIN catalog.program program ON program.program_id=lesson.program_id
    WHERE NOT EXISTS (
        SELECT FROM content.approval approval
        WHERE approval.program_id=lesson.program_id
          AND approval.curriculum_version=lesson.curriculum_version
          AND approval.lesson_id=lesson.lesson_id
          AND approval.locale=lesson.locale
          AND approval.revision=lesson.revision
    )
    ORDER BY lesson.program_id COLLATE "C",lesson.curriculum_version COLLATE "C",
             lesson.lesson_id COLLATE "C",lesson.locale,lesson.revision,
             lesson.edition_id
    LIMIT 50;
END
$function$;

CREATE FUNCTION content.reviewer_edition(
    session_token text,program_uuid uuid,requested_edition uuid
)
RETURNS TABLE(
    program_name text,edition_id uuid,curriculum_version text,objective_id text,
    lesson_id text,revision integer,locale text,title text,body text,
    source_urls text[],material_digest text,approval_rationale text,own_draft boolean
)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE authority record;
BEGIN
    SELECT * INTO STRICT authority
    FROM identity.lock_platform_content_reviewer(session_token,false);
    IF authority.status<>'authorized' THEN
        RAISE EXCEPTION 'content review is not authorized' USING ERRCODE='42501';
    END IF;
    RETURN QUERY
    SELECT program.name,lesson.edition_id,lesson.curriculum_version,
           lesson.objective_id,lesson.lesson_id,lesson.revision,lesson.locale,
           lesson.title,lesson.body,lesson.source_urls,
           content.lesson_material_digest(
               lesson.program_id,lesson.curriculum_version,lesson.objective_id,
               lesson.lesson_id,lesson.revision,lesson.locale,lesson.title,
               lesson.body,lesson.source_urls
           ),
           approval.rationale,
           EXISTS (
               SELECT FROM content.authoring_event authored
               WHERE authored.resource_kind='lesson'
                 AND authored.edition_id=lesson.edition_id
                 AND authored.actor_user_id=authority.actor_user_id
           )
    FROM catalog.program program
    JOIN content.lesson lesson ON lesson.program_id=program.program_id
    LEFT JOIN content.approval approval
      ON approval.program_id=lesson.program_id
     AND approval.curriculum_version=lesson.curriculum_version
     AND approval.lesson_id=lesson.lesson_id
     AND approval.locale=lesson.locale
     AND approval.revision=lesson.revision
    WHERE program.public_id=program_uuid AND lesson.edition_id=requested_edition;
END
$function$;

CREATE FUNCTION content.approve_browser_edition(
    session_token text,program_uuid uuid,requested_edition uuid,
    material_digest text,rationale text
)
RETURNS text
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    authority record;
    lesson_record record;
    actual_digest text;
    existing_approval record;
    existing_event record;
    approval_created boolean := false;
BEGIN
    SELECT * INTO STRICT authority
    FROM identity.lock_platform_content_reviewer(session_token,true);
    IF authority.status<>'authorized' THEN RETURN authority.status; END IF;
    IF material_digest IS NULL OR material_digest !~ '^[0-9a-f]{64}$'
       OR rationale IS NULL OR length(rationale) NOT BETWEEN 1 AND 2000
       OR btrim(rationale)=''
       OR translate(rationale,E'\n\r\t','') ~ '[[:cntrl:]]' THEN
        RETURN 'invalid';
    END IF;

    SELECT lesson.* INTO lesson_record
    FROM catalog.program program
    JOIN content.lesson lesson ON lesson.program_id=program.program_id
    WHERE program.public_id=program_uuid AND lesson.edition_id=requested_edition
    FOR NO KEY UPDATE OF lesson;
    IF NOT FOUND THEN RETURN 'not_found'; END IF;

    -- The lesson lock may have waited behind another trusted writer.
    IF authority.expires_at<=clock_timestamp() OR NOT EXISTS (
        SELECT FROM identity.session active_session
        WHERE active_session.token_hash=public.digest(session_token,'sha256')
          AND active_session.tenant_id=authority.actor_tenant_id
          AND active_session.user_id=authority.actor_user_id
          AND active_session.expires_at>clock_timestamp()
          AND active_session.revoked_at IS NULL
    ) THEN
        RETURN 'unauthenticated';
    END IF;
    IF NOT EXISTS (
        SELECT FROM identity.platform_content_reviewer reviewer
        WHERE reviewer.tenant_id=authority.actor_tenant_id
          AND reviewer.user_id=authority.actor_user_id
    ) THEN
        RETURN 'forbidden';
    END IF;

    actual_digest := content.lesson_material_digest(
        lesson_record.program_id,lesson_record.curriculum_version,
        lesson_record.objective_id,lesson_record.lesson_id,lesson_record.revision,
        lesson_record.locale,lesson_record.title,lesson_record.body,
        lesson_record.source_urls
    );
    IF actual_digest<>material_digest THEN RETURN 'stale'; END IF;

    -- Deliberately compare the stable user identifier without tenant scope: a
    -- second membership must not let an author review their own known draft.
    IF EXISTS (
        SELECT FROM content.authoring_event authored
        WHERE authored.resource_kind='lesson'
          AND authored.edition_id=lesson_record.edition_id
          AND authored.actor_user_id=authority.actor_user_id
    ) THEN
        RETURN 'self_review';
    END IF;

    SELECT approval.rationale INTO existing_approval
    FROM content.approval approval
    WHERE approval.program_id=lesson_record.program_id
      AND approval.curriculum_version=lesson_record.curriculum_version
      AND approval.lesson_id=lesson_record.lesson_id
      AND approval.locale=lesson_record.locale
      AND approval.revision=lesson_record.revision;
    IF FOUND THEN
        SELECT event.* INTO existing_event
        FROM content.browser_review_event event
        WHERE event.edition_id=lesson_record.edition_id;
        IF FOUND
           AND existing_approval.rationale=rationale
           AND existing_event.material_digest=material_digest
           AND existing_event.rationale=rationale
           AND existing_event.actor_tenant_id=authority.actor_tenant_id
           AND existing_event.actor_user_id=authority.actor_user_id THEN
            RETURN 'replayed';
        END IF;
        RETURN 'conflict';
    END IF;

    BEGIN
        INSERT INTO content.approval(
            program_id,curriculum_version,lesson_id,locale,revision,
            reviewer,rationale
        ) VALUES (
            lesson_record.program_id,lesson_record.curriculum_version,
            lesson_record.lesson_id,lesson_record.locale,lesson_record.revision,
            'browser-review',rationale
        );
        INSERT INTO content.browser_review_event(
            edition_id,actor_tenant_id,actor_user_id,material_digest,rationale
        ) VALUES (
            lesson_record.edition_id,authority.actor_tenant_id,
            authority.actor_user_id,material_digest,rationale
        );
        approval_created := true;

        IF authority.expires_at<=clock_timestamp() OR NOT EXISTS (
            SELECT FROM identity.session active_session
            WHERE active_session.token_hash=public.digest(session_token,'sha256')
              AND active_session.tenant_id=authority.actor_tenant_id
              AND active_session.user_id=authority.actor_user_id
              AND active_session.expires_at>clock_timestamp()
              AND active_session.revoked_at IS NULL
        ) THEN
            RAISE EXCEPTION 'reviewer session expired' USING ERRCODE='P0001';
        END IF;
        IF NOT EXISTS (
            SELECT FROM identity.platform_content_reviewer reviewer
            WHERE reviewer.tenant_id=authority.actor_tenant_id
              AND reviewer.user_id=authority.actor_user_id
        ) THEN
            RAISE EXCEPTION 'reviewer grant revoked' USING ERRCODE='P0002';
        END IF;
    EXCEPTION
        WHEN SQLSTATE 'P0001' THEN RETURN 'unauthenticated';
        WHEN SQLSTATE 'P0002' THEN RETURN 'forbidden';
        WHEN unique_violation THEN RETURN 'conflict';
    END;
    IF approval_created THEN RETURN 'created'; END IF;
    RETURN 'conflict';
END
$function$;

REVOKE ALL ON identity.platform_content_reviewer,
    content.browser_review_event FROM PUBLIC;
REVOKE ALL ON FUNCTION content.reject_browser_review_event_mutation(),
    content.lesson_material_digest(text,text,text,text,integer,text,text,text,text[]),
    identity.lock_platform_content_reviewer(text,boolean),
    content.can_review(text),
    content.reviewer_queue(text),
    content.reviewer_edition(text,uuid,uuid),
    content.approve_browser_edition(text,uuid,uuid,text,text)
FROM PUBLIC;

COMMIT;
