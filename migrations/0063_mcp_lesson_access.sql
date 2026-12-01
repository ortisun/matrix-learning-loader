BEGIN;

-- A local stdio MCP process receives an independent, short-lived capability.
-- The browser session that recorded consent remains authoritative, but its raw
-- token is never copied into the MCP process or retained in this table.
CREATE TABLE agent_tools.mcp_lesson_grant (
    grant_id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    token_hash bytea NOT NULL UNIQUE CHECK(octet_length(token_hash)=32),
    tenant_id uuid NOT NULL,
    learner_id uuid NOT NULL,
    session_hash bytea NOT NULL,
    program_id text NOT NULL REFERENCES catalog.program(program_id),
    program_uuid uuid NOT NULL,
    locale text NOT NULL CHECK(locale IN ('en-US','pt-BR')),
    issued_at timestamptz NOT NULL,
    expires_at timestamptz NOT NULL,
    revoked_at timestamptz,
    FOREIGN KEY(tenant_id,learner_id)
        REFERENCES identity.membership(tenant_id,user_id) ON DELETE CASCADE,
    FOREIGN KEY(session_hash)
        REFERENCES identity.session(token_hash) ON DELETE CASCADE,
    CHECK(expires_at>issued_at AND expires_at<=issued_at+interval '15 minutes'),
    CHECK(revoked_at IS NULL OR revoked_at>=issued_at)
);

-- One projection owns the definition of material that both MCP discovery and
-- MCP read can actually deliver. It intentionally remains an internal view.
CREATE VIEW agent_tools.available_mcp_lesson
WITH (security_barrier=true)
AS
SELECT lesson.edition_id,lesson.program_id,program.public_id AS program_uuid,
       lesson.curriculum_version,lesson.locale,lesson.title,lesson.body,
       lesson.revision,lesson.source_urls
FROM content.published_lesson lesson
JOIN catalog.program program ON program.program_id=lesson.program_id
WHERE program.listed
  AND length(btrim(lesson.curriculum_version))>0
  AND length(lesson.title)<=256
  AND length(btrim(lesson.title))>0
  AND length(btrim(lesson.body))>0
  AND octet_length(lesson.body)<=61440
  AND cardinality(lesson.source_urls) BETWEEN 1 AND 20
  AND NOT EXISTS (
      SELECT FROM unnest(lesson.source_urls) source_url
      WHERE source_url IS NULL
         OR octet_length(source_url) NOT BETWEEN 9 AND 2048
         OR source_url !~ '^https://.+$'
         OR source_url<>btrim(source_url)
         OR source_url~'[[:cntrl:]]'
  );

-- Runtime lock order is policy advisory, originating browser session, grant,
-- then listed program. A peek is used only to discover the learner lock key;
-- every field is checked again under the row locks before any caller proceeds.
CREATE FUNCTION agent_tools.lock_mcp_lesson_grant(
    grant_token text,minimum_remaining interval
)
RETURNS TABLE(
    grant_id uuid,tenant_id uuid,learner_id uuid,session_hash bytea,
    program_id text,program_uuid uuid,locale text,
    session_expires_at timestamptz,grant_expires_at timestamptz
)
LANGUAGE plpgsql VOLATILE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    token_digest bytea;
    peek record;
    selected_grant agent_tools.mcp_lesson_grant%ROWTYPE;
    selected_session_expiry timestamptz;
    selected_program_uuid uuid;
    checked_at timestamptz;
BEGIN
    IF grant_token IS NULL OR octet_length(grant_token)<>64
       OR grant_token!~'^[0-9a-f]{64}$'
       OR minimum_remaining IS NULL OR minimum_remaining<interval '0 seconds' THEN
        RETURN;
    END IF;
    token_digest:=public.digest(grant_token,'sha256');
    SELECT candidate.tenant_id,candidate.learner_id,candidate.session_hash,
           candidate.program_id,candidate.program_uuid
    INTO peek
    FROM agent_tools.mcp_lesson_grant candidate
    WHERE candidate.token_hash=token_digest;
    IF NOT FOUND THEN RETURN; END IF;

    PERFORM pg_advisory_xact_lock_shared(
        examination.learner_policy_key(peek.learner_id)
    );
    checked_at:=clock_timestamp();
    SELECT session.expires_at INTO selected_session_expiry
    FROM identity.session session
    JOIN identity.membership membership
      ON (membership.tenant_id,membership.user_id)=
         (session.tenant_id,session.user_id)
    WHERE session.token_hash=peek.session_hash
      AND (session.tenant_id,session.user_id)=
          (peek.tenant_id,peek.learner_id)
      AND session.revoked_at IS NULL
      AND session.expires_at>checked_at+minimum_remaining
    FOR SHARE OF session;
    IF NOT FOUND THEN RETURN; END IF;

    SELECT candidate.* INTO selected_grant
    FROM agent_tools.mcp_lesson_grant candidate
    WHERE candidate.token_hash=token_digest
      AND (candidate.tenant_id,candidate.learner_id,candidate.session_hash,
           candidate.program_id,candidate.program_uuid)=
          (peek.tenant_id,peek.learner_id,peek.session_hash,
           peek.program_id,peek.program_uuid)
      AND candidate.revoked_at IS NULL
      AND candidate.expires_at>checked_at+minimum_remaining
    FOR SHARE;
    IF NOT FOUND THEN RETURN; END IF;

    SELECT program.public_id INTO selected_program_uuid
    FROM catalog.program program
    WHERE program.program_id=selected_grant.program_id
      AND program.public_id=selected_grant.program_uuid
      AND program.listed
    FOR SHARE;
    IF NOT FOUND OR EXISTS(
        SELECT FROM examination.active_strict_attempt(selected_grant.learner_id)
    ) THEN RETURN; END IF;

    checked_at:=clock_timestamp();
    IF least(selected_session_expiry,selected_grant.expires_at)
       <=checked_at+minimum_remaining THEN RETURN; END IF;
    IF NOT EXISTS(
        SELECT FROM identity.session session
        JOIN identity.membership membership
          ON (membership.tenant_id,membership.user_id)=
             (session.tenant_id,session.user_id)
        WHERE session.token_hash=selected_grant.session_hash
          AND (session.tenant_id,session.user_id)=
              (selected_grant.tenant_id,selected_grant.learner_id)
          AND session.revoked_at IS NULL
          AND session.expires_at>checked_at+minimum_remaining
    ) OR NOT EXISTS(
        SELECT FROM agent_tools.mcp_lesson_grant candidate
        WHERE candidate.grant_id=selected_grant.grant_id
          AND candidate.token_hash=token_digest
          AND candidate.revoked_at IS NULL
          AND candidate.expires_at>checked_at+minimum_remaining
    ) OR NOT EXISTS(
        SELECT FROM catalog.program program
        WHERE program.program_id=selected_grant.program_id
          AND program.public_id=selected_grant.program_uuid
          AND program.listed
    ) OR EXISTS(
        SELECT FROM examination.active_strict_attempt(selected_grant.learner_id)
    ) THEN RETURN; END IF;

    RETURN QUERY SELECT selected_grant.grant_id,selected_grant.tenant_id,
        selected_grant.learner_id,selected_grant.session_hash,
        selected_grant.program_id,selected_grant.program_uuid,
        selected_grant.locale,selected_session_expiry,selected_grant.expires_at;
END
$function$;

CREATE FUNCTION agent_tools.consent_mcp_lessons(
    session_token text,program_uuid uuid,requested_locale text
)
RETURNS jsonb
LANGUAGE plpgsql VOLATILE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    authority record;
    internal_program text;
    raw_token text;
    raw_digest bytea;
    made_grant uuid;
    issued_clock timestamptz;
    grant_deadline timestamptz;
    collision_attempt smallint;
BEGIN
    -- This is the explicit-consent boundary. The workspace authority takes the
    -- shared learner-policy lock, rejects strict exams and write-locks session.
    SELECT * INTO STRICT authority
    FROM workspace.mistake_authority(session_token,true);
    IF authority.status<>'authorized' THEN
        RETURN jsonb_build_object('status',authority.status);
    END IF;
    IF program_uuid IS NULL OR requested_locale IS NULL
       OR requested_locale NOT IN ('en-US','pt-BR') THEN
        RETURN jsonb_build_object('status','invalid');
    END IF;
    SELECT program.program_id INTO internal_program
    FROM catalog.program program
    WHERE program.public_id=program_uuid AND program.listed
    FOR SHARE;
    IF NOT FOUND THEN RETURN jsonb_build_object('status','not_found'); END IF;

    issued_clock:=clock_timestamp();
    grant_deadline:=least(
        authority.expires_at,issued_clock+interval '15 minutes'
    );
    IF grant_deadline<=issued_clock THEN
        RETURN jsonb_build_object('status','unauthenticated');
    END IF;
    BEGIN
        made_grant:=NULL;
        FOR collision_attempt IN 1..4 LOOP
            raw_token:=encode(public.gen_random_bytes(32),'hex');
            raw_digest:=public.digest(raw_token,'sha256');
            BEGIN
                INSERT INTO agent_tools.mcp_lesson_grant(
                    token_hash,tenant_id,learner_id,session_hash,
                    program_id,program_uuid,locale,issued_at,expires_at
                ) VALUES (
                    raw_digest,authority.tenant_id,authority.learner_id,
                    public.digest(session_token,'sha256'),internal_program,
                    program_uuid,requested_locale,issued_clock,grant_deadline
                ) RETURNING mcp_lesson_grant.grant_id INTO made_grant;
                EXIT;
            EXCEPTION WHEN unique_violation THEN
                made_grant:=NULL;
            END;
        END LOOP;
        IF made_grant IS NULL THEN
            RAISE EXCEPTION 'could not allocate MCP grant token'
                USING ERRCODE='P0063';
        END IF;
        IF authority.expires_at<=clock_timestamp()
           OR EXISTS(
               SELECT FROM examination.active_strict_attempt(authority.learner_id)
           ) OR NOT EXISTS(
               SELECT FROM identity.session session
               JOIN identity.membership membership
                 ON (membership.tenant_id,membership.user_id)=
                    (session.tenant_id,session.user_id)
               WHERE session.token_hash=public.digest(session_token,'sha256')
                 AND (session.tenant_id,session.user_id)=
                     (authority.tenant_id,authority.learner_id)
                 AND session.revoked_at IS NULL
                 AND session.expires_at>clock_timestamp()
           ) THEN
            RAISE EXCEPTION 'MCP consent authority expired'
                USING ERRCODE='P0063';
        END IF;
    EXCEPTION WHEN SQLSTATE 'P0063' THEN
        RETURN jsonb_build_object('status','unauthenticated');
    END;
    RETURN jsonb_build_object(
        'status','created','grant_id',made_grant,'token',raw_token,
        'expires_at',grant_deadline,'program_id',program_uuid,
        'locale',requested_locale
    );
END
$function$;

CREATE FUNCTION agent_tools.revoke_mcp_lessons(
    session_token text,grant_uuid uuid
)
RETURNS text
LANGUAGE plpgsql VOLATILE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    peek_tenant uuid;
    peek_learner uuid;
    authority record;
    selected_grant agent_tools.mcp_lesson_grant%ROWTYPE;
BEGIN
    IF grant_uuid IS NULL THEN RETURN 'invalid'; END IF;
    IF session_token IS NULL OR octet_length(session_token)<>64
       OR session_token!~'^[0-9A-Fa-f]{64}$' THEN
        RETURN 'unauthenticated';
    END IF;
    SELECT session.tenant_id,session.user_id
    INTO peek_tenant,peek_learner
    FROM identity.session session
    WHERE session.token_hash=public.digest(session_token,'sha256')
      AND session.revoked_at IS NULL
      AND session.expires_at>clock_timestamp();
    IF NOT FOUND THEN RETURN 'unauthenticated'; END IF;

    -- Revocation uses the same shared policy serialization but deliberately
    -- does not reject an active strict exam.
    PERFORM pg_advisory_xact_lock_shared(
        examination.learner_policy_key(peek_learner)
    );
    SELECT * INTO STRICT authority
    FROM examination.lock_learner_session(session_token,true);
    IF authority.status<>'authenticated'
       OR (authority.tenant_id,authority.learner_id)
          IS DISTINCT FROM (peek_tenant,peek_learner) THEN
        RETURN 'unauthenticated';
    END IF;
    BEGIN
        SELECT candidate.* INTO selected_grant
        FROM agent_tools.mcp_lesson_grant candidate
        WHERE candidate.grant_id=grant_uuid
          AND (candidate.tenant_id,candidate.learner_id)=
              (authority.tenant_id,authority.learner_id)
        FOR UPDATE;
        IF NOT FOUND THEN RETURN 'not_found'; END IF;
        IF selected_grant.revoked_at IS NULL THEN
            UPDATE agent_tools.mcp_lesson_grant candidate
            SET revoked_at=clock_timestamp()
            WHERE candidate.grant_id=selected_grant.grant_id;
        END IF;
        IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
            SELECT FROM identity.session session
            JOIN identity.membership membership
              ON (membership.tenant_id,membership.user_id)=
                 (session.tenant_id,session.user_id)
            WHERE session.token_hash=public.digest(session_token,'sha256')
              AND (session.tenant_id,session.user_id)=
                  (authority.tenant_id,authority.learner_id)
              AND session.revoked_at IS NULL
              AND session.expires_at>clock_timestamp()
        ) THEN
            RAISE EXCEPTION 'MCP revoke authority expired'
                USING ERRCODE='P0063';
        END IF;
    EXCEPTION WHEN SQLSTATE 'P0063' THEN
        RETURN 'unauthenticated';
    END;
    RETURN 'revoked';
END
$function$;

CREATE FUNCTION agent_tools.authorize_mcp_lesson_delivery(
    grant_token text,edition_ids uuid[] DEFAULT '{}'::uuid[]
)
RETURNS boolean
LANGUAGE plpgsql VOLATILE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    authority record;
    locked_count integer;
    available_count integer;
BEGIN
    IF edition_ids IS NULL OR cardinality(edition_ids)>20
       OR EXISTS(
           SELECT FROM unnest(edition_ids) AS requested(edition_id)
           WHERE requested.edition_id IS NULL
       )
       OR cardinality(edition_ids)<>(
           SELECT count(DISTINCT requested.edition_id)
           FROM unnest(edition_ids) AS requested(edition_id)
       ) THEN RETURN false; END IF;
    SELECT * INTO authority
    FROM agent_tools.lock_mcp_lesson_grant(
        grant_token,interval '2 seconds'
    );
    IF NOT FOUND THEN RETURN false; END IF;

    -- Freeze the exact current publication records in edition order. Approval
    -- withdrawal or material mutation must wait until the caller commits after
    -- its bounded stdout flush; an already-waiting withdrawal is re-evaluated.
    PERFORM material.edition_id
    FROM agent_tools.available_mcp_lesson available
    JOIN content.lesson material ON material.edition_id=available.edition_id
    JOIN content.approval approval
      ON (approval.program_id,approval.curriculum_version,
          approval.lesson_id,approval.locale,approval.revision)=
         (material.program_id,material.curriculum_version,
          material.lesson_id,material.locale,material.revision)
    WHERE available.program_id=authority.program_id
      AND available.program_uuid=authority.program_uuid
      AND available.locale=authority.locale
      AND available.edition_id=ANY(edition_ids)
    ORDER BY material.edition_id
    FOR SHARE OF material,approval;
    GET DIAGNOSTICS locked_count=ROW_COUNT;
    IF locked_count<>cardinality(edition_ids) THEN RETURN false; END IF;

    SELECT count(*) INTO available_count
    FROM agent_tools.available_mcp_lesson available
    WHERE available.program_id=authority.program_id
      AND available.program_uuid=authority.program_uuid
      AND available.locale=authority.locale
      AND available.edition_id=ANY(edition_ids);
    IF available_count<>cardinality(edition_ids) THEN RETURN false; END IF;

    -- Publication lock waits consume capability lifetime. Re-enter the same
    -- lock path so both the browser session and grant still have the full
    -- two-second release floor after those waits.
    SELECT * INTO authority
    FROM agent_tools.lock_mcp_lesson_grant(
        grant_token,interval '2 seconds'
    );
    RETURN FOUND;
END
$function$;

CREATE FUNCTION agent_tools.list_mcp_lessons(
    grant_token text,after_edition uuid
)
RETURNS jsonb
LANGUAGE plpgsql VOLATILE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    authority record;
    result jsonb;
    checked_at timestamptz;
BEGIN
    SELECT * INTO authority
    FROM agent_tools.lock_mcp_lesson_grant(
        grant_token,interval '0 seconds'
    );
    IF NOT FOUND THEN RETURN NULL; END IF;

    WITH candidates AS MATERIALIZED (
        SELECT lesson.edition_id,lesson.title,lesson.revision
        FROM agent_tools.available_mcp_lesson lesson
        WHERE lesson.program_id=authority.program_id
          AND lesson.program_uuid=authority.program_uuid
          AND lesson.locale=authority.locale
          AND (after_edition IS NULL OR lesson.edition_id>after_edition)
        ORDER BY lesson.edition_id
        LIMIT 21
    ), numbered AS (
        SELECT candidate.*,row_number() OVER(ORDER BY candidate.edition_id) AS ordinal
        FROM candidates candidate
    )
    SELECT jsonb_build_object(
        'resources',coalesce(
            jsonb_agg(jsonb_build_object(
                'edition_id',numbered.edition_id,
                'title',numbered.title,
                'revision',numbered.revision
            ) ORDER BY numbered.edition_id) FILTER(WHERE numbered.ordinal<=20),
            '[]'::jsonb
        ),
        'next_cursor',CASE WHEN count(*)>20 THEN
            (max(numbered.edition_id::text)
                FILTER(WHERE numbered.ordinal=20))::uuid
        ELSE NULL::uuid END
    ) INTO result
    FROM numbered;

    checked_at:=clock_timestamp();
    IF least(authority.session_expires_at,authority.grant_expires_at)<=checked_at
       OR NOT EXISTS(
           SELECT FROM identity.session session
           JOIN identity.membership membership
             ON (membership.tenant_id,membership.user_id)=
                (session.tenant_id,session.user_id)
           WHERE session.token_hash=authority.session_hash
             AND (session.tenant_id,session.user_id)=
                 (authority.tenant_id,authority.learner_id)
             AND session.revoked_at IS NULL AND session.expires_at>checked_at
       ) OR NOT EXISTS(
           SELECT FROM agent_tools.mcp_lesson_grant candidate
           WHERE candidate.grant_id=authority.grant_id
             AND candidate.revoked_at IS NULL
             AND candidate.expires_at>checked_at
       ) OR NOT EXISTS(
           SELECT FROM catalog.program program
           WHERE program.program_id=authority.program_id
             AND program.public_id=authority.program_uuid AND program.listed
       ) OR EXISTS(
           SELECT FROM examination.active_strict_attempt(authority.learner_id)
       ) THEN RETURN NULL; END IF;
    RETURN result;
END
$function$;

CREATE FUNCTION agent_tools.read_mcp_lesson(
    grant_token text,edition_uuid uuid
)
RETURNS jsonb
LANGUAGE plpgsql VOLATILE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    authority record;
    result jsonb;
    checked_at timestamptz;
BEGIN
    IF edition_uuid IS NULL THEN RETURN NULL; END IF;
    SELECT * INTO authority
    FROM agent_tools.lock_mcp_lesson_grant(
        grant_token,interval '0 seconds'
    );
    IF NOT FOUND THEN RETURN NULL; END IF;

    SELECT jsonb_build_object(
        'edition_id',lesson.edition_id,
        'program_id',lesson.program_uuid,
        'curriculum',lesson.curriculum_version,
        'locale',lesson.locale,
        'title',lesson.title,
        'body',lesson.body,
        'revision',lesson.revision,
        'sources',to_jsonb(lesson.source_urls)
    ) INTO result
    FROM agent_tools.available_mcp_lesson lesson
    WHERE lesson.edition_id=edition_uuid
      AND lesson.program_id=authority.program_id
      AND lesson.program_uuid=authority.program_uuid
      AND lesson.locale=authority.locale;
    IF NOT FOUND THEN RETURN NULL; END IF;

    checked_at:=clock_timestamp();
    IF least(authority.session_expires_at,authority.grant_expires_at)<=checked_at
       OR NOT EXISTS(
           SELECT FROM identity.session session
           JOIN identity.membership membership
             ON (membership.tenant_id,membership.user_id)=
                (session.tenant_id,session.user_id)
           WHERE session.token_hash=authority.session_hash
             AND (session.tenant_id,session.user_id)=
                 (authority.tenant_id,authority.learner_id)
             AND session.revoked_at IS NULL AND session.expires_at>checked_at
       ) OR NOT EXISTS(
           SELECT FROM agent_tools.mcp_lesson_grant candidate
           WHERE candidate.grant_id=authority.grant_id
             AND candidate.revoked_at IS NULL
             AND candidate.expires_at>checked_at
       ) OR NOT EXISTS(
           SELECT FROM catalog.program program
           WHERE program.program_id=authority.program_id
             AND program.public_id=authority.program_uuid AND program.listed
       ) OR EXISTS(
           SELECT FROM examination.active_strict_attempt(authority.learner_id)
       ) THEN RETURN NULL; END IF;
    RETURN result;
END
$function$;

-- Composition roots deliberately split privileges:
--   browser consent role: consent_mcp_lessons, revoke_mcp_lessons
--   local stdio runtime role: authorize_mcp_lesson_delivery,
--                             list_mcp_lessons, read_mcp_lesson
-- Neither root receives any table, availability-view or internal-lock access.
COMMENT ON FUNCTION agent_tools.consent_mcp_lessons(text,uuid,text) IS
    'Browser-only explicit consent boundary for a local MCP lesson capability.';
COMMENT ON FUNCTION agent_tools.revoke_mcp_lessons(text,uuid) IS
    'Browser-only owner revocation; permitted while a strict exam is active.';
COMMENT ON FUNCTION agent_tools.authorize_mcp_lesson_delivery(text,uuid[]) IS
    'Runtime release guard; hold its transaction through the bounded stdout flush.';
COMMENT ON FUNCTION agent_tools.list_mcp_lessons(text,uuid) IS
    'Runtime-only bounded MCP resource discovery for an exact consent scope.';
COMMENT ON FUNCTION agent_tools.read_mcp_lesson(text,uuid) IS
    'Runtime-only private projection of one deliverable published lesson.';

REVOKE ALL ON TABLE agent_tools.mcp_lesson_grant FROM PUBLIC;
REVOKE ALL ON TABLE agent_tools.available_mcp_lesson FROM PUBLIC;
REVOKE ALL ON FUNCTION
    agent_tools.lock_mcp_lesson_grant(text,interval),
    agent_tools.consent_mcp_lessons(text,uuid,text),
    agent_tools.revoke_mcp_lessons(text,uuid),
    agent_tools.authorize_mcp_lesson_delivery(text,uuid[]),
    agent_tools.list_mcp_lessons(text,uuid),
    agent_tools.read_mcp_lesson(text,uuid)
FROM PUBLIC;

COMMIT;
