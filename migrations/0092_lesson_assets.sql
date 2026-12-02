BEGIN;

-- Lesson figures. Bytes are stored once per SHA-256 and attached to a lesson
-- edition by name. An approved edition's figures are part of its immutable
-- material, so attachment stops at approval.
CREATE TABLE content.asset (
    sha256 text PRIMARY KEY CHECK (sha256 ~ '^[0-9a-f]{64}$'),
    media_type text NOT NULL CHECK (media_type = 'image/svg+xml'),
    bytes bytea NOT NULL CHECK (octet_length(bytes) BETWEEN 1 AND 262144),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    CHECK (sha256 = encode(public.digest(bytes, 'sha256'), 'hex'))
);

CREATE TABLE content.lesson_asset (
    edition_id uuid NOT NULL REFERENCES content.lesson(edition_id) ON DELETE CASCADE,
    name text NOT NULL CHECK (name ~ '^[a-z0-9][a-z0-9_.-]{0,90}\.svg$'),
    sha256 text NOT NULL REFERENCES content.asset(sha256),
    PRIMARY KEY (edition_id, name)
);

CREATE FUNCTION content.protect_lesson_asset()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
    RAISE EXCEPTION 'lesson figures are immutable' USING ERRCODE='55000';
END
$function$;

CREATE TRIGGER lesson_asset_immutable BEFORE UPDATE ON content.lesson_asset
FOR EACH ROW EXECUTE FUNCTION content.protect_lesson_asset();
CREATE TRIGGER asset_immutable BEFORE UPDATE ON content.asset
FOR EACH ROW EXECUTE FUNCTION content.protect_lesson_asset();

-- Authoring import. Returns created, replayed, conflict, approved or invalid.
CREATE FUNCTION content.attach_lesson_asset(
    requested_edition uuid, asset_name text, media text, content bytea
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE digest_hex text; existing text;
BEGIN
    IF requested_edition IS NULL OR asset_name IS NULL OR content IS NULL
       OR media IS DISTINCT FROM 'image/svg+xml'
       OR asset_name !~ '^[a-z0-9][a-z0-9_.-]{0,90}\.svg$'
       OR octet_length(content) NOT BETWEEN 1 AND 262144 THEN
        RETURN 'invalid';
    END IF;
    PERFORM FROM content.lesson AS lesson WHERE lesson.edition_id=requested_edition FOR SHARE;
    IF NOT FOUND THEN RETURN 'invalid'; END IF;
    digest_hex:=encode(public.digest(content,'sha256'),'hex');
    SELECT attached.sha256 INTO existing FROM content.lesson_asset AS attached
    WHERE attached.edition_id=requested_edition AND attached.name=asset_name;
    IF FOUND THEN
        RETURN CASE WHEN existing=digest_hex THEN 'replayed' ELSE 'conflict' END;
    END IF;
    IF EXISTS(
        SELECT FROM content.lesson AS lesson
        JOIN content.approval AS approval USING(program_id,curriculum_version,lesson_id,locale,revision)
        WHERE lesson.edition_id=requested_edition
    ) THEN
        RETURN 'approved';
    END IF;
    INSERT INTO content.asset(sha256,media_type,bytes) VALUES(digest_hex,media,content)
    ON CONFLICT (sha256) DO NOTHING;
    INSERT INTO content.lesson_asset(edition_id,name,sha256) VALUES(requested_edition,asset_name,digest_hex);
    RETURN 'created';
END
$function$;

-- Delivery. Approved editions of listed programs are readable by any learner
-- session; drafts only by catalog managers and content reviewers.
CREATE FUNCTION content.read_lesson_asset(session_token text, requested_edition uuid, asset_name text)
RETURNS TABLE(media_type text, bytes bytea, sha256 text)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
    WITH principal AS (
        SELECT session.tenant_id, session.user_id FROM identity.session AS session
        WHERE session_token ~ '^[0-9a-f]{64}$'
          AND session.token_hash=public.digest(session_token,'sha256')
          AND session.revoked_at IS NULL AND session.expires_at>clock_timestamp()
    )
    SELECT asset.media_type, asset.bytes, asset.sha256
    FROM content.lesson_asset AS attached
    JOIN content.asset AS asset USING (sha256)
    CROSS JOIN principal
    WHERE attached.edition_id=requested_edition AND attached.name=asset_name
      AND (
        EXISTS(SELECT FROM content.approved_edition AS edition WHERE edition.edition_id=requested_edition)
        OR EXISTS(SELECT FROM identity.platform_catalog_manager AS manager
                  WHERE (manager.tenant_id, manager.user_id)=(principal.tenant_id, principal.user_id))
        OR EXISTS(SELECT FROM identity.platform_content_reviewer AS reviewer
                  WHERE (reviewer.tenant_id, reviewer.user_id)=(principal.tenant_id, principal.user_id))
      )
$function$;

REVOKE ALL ON content.asset, content.lesson_asset FROM PUBLIC;
REVOKE ALL ON FUNCTION content.protect_lesson_asset(),
    content.attach_lesson_asset(uuid,text,text,bytea),
    content.read_lesson_asset(text,uuid,text) FROM PUBLIC;

COMMIT;
