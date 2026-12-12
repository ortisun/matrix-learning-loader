BEGIN;

-- Question figures. Exam questions transcribed from public papers keep their
-- charts and diagrams as images: an SVG drawn for the question or a PNG cut
-- from the paper. Bytes live once per SHA-256 in content.asset, which now
-- accepts PNG as well as SVG. A figure name is unique across programs, so a
-- stem can reference `asset:<name>` without knowing where it is shown.
ALTER TABLE content.asset DROP CONSTRAINT asset_media_type_check;
ALTER TABLE content.asset ADD CONSTRAINT asset_media_type_check
    CHECK (media_type IN ('image/svg+xml', 'image/png'));
ALTER TABLE content.asset DROP CONSTRAINT asset_bytes_check;
ALTER TABLE content.asset ADD CONSTRAINT asset_bytes_check
    CHECK (octet_length(bytes) BETWEEN 1 AND 524288);

CREATE TABLE assessment.figure (
    name text PRIMARY KEY CHECK (name ~ '^[a-z0-9][a-z0-9_.-]{0,90}\.(svg|png)$'),
    sha256 text NOT NULL REFERENCES content.asset(sha256)
);

CREATE TABLE assessment.item_figure (
    program_id text NOT NULL,
    curriculum_version text NOT NULL,
    objective_id text NOT NULL,
    item_id text NOT NULL,
    revision integer NOT NULL,
    locale text NOT NULL,
    name text NOT NULL REFERENCES assessment.figure(name),
    PRIMARY KEY (program_id, curriculum_version, objective_id, item_id, revision, locale, name),
    FOREIGN KEY (program_id, curriculum_version, objective_id, item_id, revision, locale)
        REFERENCES assessment.item_version ON DELETE CASCADE
);
CREATE INDEX item_figure_name ON assessment.item_figure(name);

CREATE FUNCTION assessment.protect_figure()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
    RAISE EXCEPTION 'question figures are immutable' USING ERRCODE='55000';
END
$function$;
CREATE TRIGGER figure_immutable BEFORE UPDATE ON assessment.figure
FOR EACH ROW EXECUTE FUNCTION assessment.protect_figure();
CREATE TRIGGER item_figure_immutable BEFORE UPDATE ON assessment.item_figure
FOR EACH ROW EXECUTE FUNCTION assessment.protect_figure();

-- Authoring import, after the question draft is stored. Returns created,
-- replayed, conflict (the name already holds other bytes), approved (the
-- revision was approved without this figure) or invalid.
CREATE FUNCTION assessment.attach_item_figure(
    requested_program text, requested_version text, requested_objective text,
    requested_item text, requested_revision integer, requested_locale text,
    figure_name text, media text, content bytea
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE digest_hex text; existing text;
BEGIN
    IF figure_name IS NULL OR content IS NULL
       OR figure_name !~ '^[a-z0-9][a-z0-9_.-]{0,90}\.(svg|png)$'
       OR media IS DISTINCT FROM (CASE WHEN figure_name LIKE '%.svg' THEN 'image/svg+xml' ELSE 'image/png' END)
       OR octet_length(content) NOT BETWEEN 1 AND 524288 THEN
        RETURN 'invalid';
    END IF;
    PERFORM FROM assessment.item_version AS item
    WHERE (item.program_id, item.curriculum_version, item.objective_id, item.item_id, item.revision, item.locale)
        = (requested_program, requested_version, requested_objective, requested_item, requested_revision, requested_locale)
    FOR SHARE;
    IF NOT FOUND THEN RETURN 'invalid'; END IF;
    digest_hex:=encode(public.digest(content,'sha256'),'hex');
    SELECT figure.sha256 INTO existing FROM assessment.figure AS figure WHERE figure.name=figure_name;
    IF FOUND AND existing<>digest_hex THEN RETURN 'conflict'; END IF;
    IF EXISTS(
        SELECT FROM assessment.item_figure AS attached
        WHERE (attached.program_id, attached.curriculum_version, attached.objective_id, attached.item_id,
               attached.revision, attached.locale, attached.name)
            = (requested_program, requested_version, requested_objective, requested_item,
               requested_revision, requested_locale, figure_name)
    ) THEN
        RETURN 'replayed';
    END IF;
    IF EXISTS(
        SELECT FROM assessment.approval AS approval
        WHERE (approval.program_id, approval.curriculum_version, approval.objective_id, approval.item_id,
               approval.revision, approval.locale)
            = (requested_program, requested_version, requested_objective, requested_item,
               requested_revision, requested_locale)
    ) THEN
        RETURN 'approved';
    END IF;
    INSERT INTO content.asset(sha256,media_type,bytes) VALUES(digest_hex,media,content)
    ON CONFLICT (sha256) DO NOTHING;
    INSERT INTO assessment.figure(name,sha256) VALUES(figure_name,digest_hex)
    ON CONFLICT (name) DO NOTHING;
    INSERT INTO assessment.item_figure(program_id,curriculum_version,objective_id,item_id,revision,locale,name)
    VALUES(requested_program,requested_version,requested_objective,requested_item,requested_revision,requested_locale,figure_name);
    RETURN 'created';
END
$function$;

-- Delivery. A figure of an approved question in a listed program is readable
-- by any signed-in session; draft figures only by catalog managers and
-- content reviewers.
CREATE FUNCTION assessment.read_item_figure(session_token text, figure_name text)
RETURNS TABLE(media_type text, bytes bytea, sha256 text)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
    WITH principal AS (
        SELECT session.tenant_id, session.user_id FROM identity.session AS session
        WHERE session_token ~ '^[0-9a-f]{64}$'
          AND session.token_hash=public.digest(session_token,'sha256')
          AND session.revoked_at IS NULL AND session.expires_at>clock_timestamp()
    )
    SELECT asset.media_type, asset.bytes, asset.sha256
    FROM assessment.figure AS figure
    JOIN content.asset AS asset USING (sha256)
    CROSS JOIN principal
    WHERE figure.name=figure_name
      AND (
        EXISTS(
            SELECT FROM assessment.item_figure AS attached
            JOIN assessment.approval AS approval
              USING (program_id, curriculum_version, objective_id, item_id, revision, locale)
            JOIN catalog.program AS program USING (program_id)
            WHERE attached.name=figure.name AND program.listed
        )
        OR EXISTS(SELECT FROM identity.platform_catalog_manager AS manager
                  WHERE (manager.tenant_id, manager.user_id)=(principal.tenant_id, principal.user_id))
        OR EXISTS(SELECT FROM identity.platform_content_reviewer AS reviewer
                  WHERE (reviewer.tenant_id, reviewer.user_id)=(principal.tenant_id, principal.user_id))
      )
$function$;

REVOKE ALL ON assessment.figure, assessment.item_figure FROM PUBLIC;
REVOKE ALL ON FUNCTION assessment.protect_figure(),
    assessment.attach_item_figure(text,text,text,text,integer,text,text,text,bytea),
    assessment.read_item_figure(text,text) FROM PUBLIC;

COMMIT;
