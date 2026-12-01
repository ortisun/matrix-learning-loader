BEGIN;

-- Build a bounded ranked context from one stable statement snapshot. Calling
-- current_evidence_set first makes stale publication, ownership, hash and graph
-- evidence fail closed before any source text is returned.
CREATE FUNCTION retrieval.current_evidence_context(
    owner_tenant uuid,owner_learner uuid,requested_id uuid
)
RETURNS jsonb
LANGUAGE plpgsql STABLE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    manifest jsonb;
    sources jsonb;
    captured integer;
BEGIN
    manifest := retrieval.current_evidence_set(
        owner_tenant,owner_learner,requested_id
    );
    IF manifest IS NULL THEN RETURN NULL; END IF;
    captured := pg_catalog.jsonb_array_length(manifest->'items');

    SELECT COALESCE(pg_catalog.jsonb_agg(
        pg_catalog.jsonb_build_object(
            'rank',source.final_rank,
            'kind',source.kind,
            'source_id',source.source_id,
            'revision',source.source_revision,
            'content_hash',source.content_hash,
            'graph_path',source.graph_path,
            'title',source.title,
            'excerpt',source.excerpt,
            'truncated',source.truncated
        ) ORDER BY source.final_rank
    ),'[]'::jsonb)
    INTO sources
    FROM (
        SELECT item.final_rank,item.kind,item.source_id,item.source_revision,
               item.content_hash,item.graph_path,
               pg_catalog.left(material.title,256) AS title,
               pg_catalog.left(material.body,4096) AS excerpt,
               pg_catalog.char_length(material.title)>256
               OR pg_catalog.char_length(material.body)>4096 AS truncated
        FROM retrieval.evidence_set evidence
        JOIN retrieval.evidence_item item
          ON (item.tenant_id,item.learner_id,item.evidence_id)=
             (evidence.tenant_id,evidence.learner_id,evidence.evidence_id)
        JOIN retrieval.authorized_source material
          ON material.kind=item.kind
         AND material.source_id=item.source_id
         AND material.revision=item.source_revision
         AND material.locale=evidence.locale
         AND (evidence.program_id IS NULL
              OR material.program_id=evidence.program_id)
         AND (evidence.curriculum_version IS NULL
              OR material.curriculum_version=evidence.curriculum_version)
        WHERE (evidence.tenant_id,evidence.learner_id,evidence.evidence_id)=
              (owner_tenant,owner_learner,requested_id)
          AND (
              item.kind<>'note'
              OR EXISTS (
                  SELECT FROM workspace.note note
                  WHERE note.note_id=item.note_id
                    AND note.note_id=item.source_id
                    AND note.tenant_id=owner_tenant
                    AND note.author_id=owner_learner
                    AND note.revision=item.source_revision
              )
          )
        ORDER BY item.final_rank
        LIMIT 8
    ) source;

    RETURN pg_catalog.jsonb_build_object(
        'evidence_id',requested_id,
        'locale',manifest->>'locale',
        'captured_count',captured,
        'sources',sources
    );
END
$function$;

-- Authentication, strict-mode policy and locking are intentionally common to
-- manifest and context reads so both representations have identical statuses.
CREATE FUNCTION retrieval.resolve_evidence_read(
    session_token text,requested_id uuid,representation text
)
RETURNS jsonb
LANGUAGE plpgsql VOLATILE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    authority record;
    payload jsonb;
    outcome text;
BEGIN
    SELECT * INTO STRICT authority
    FROM workspace.mistake_authority(session_token,false);
    IF authority.status='unauthenticated' THEN
        RETURN pg_catalog.jsonb_build_object('status','unauthenticated');
    ELSIF authority.status='restricted' THEN
        RETURN pg_catalog.jsonb_build_object('status','restricted');
    END IF;
    IF requested_id IS NULL OR representation IS NULL
       OR representation NOT IN ('evidence','context') THEN
        RETURN pg_catalog.jsonb_build_object('status','invalid');
    END IF;

    PERFORM pg_catalog.pg_advisory_xact_lock_shared(pg_catalog.hashtextextended(
        pg_catalog.jsonb_build_array(
            authority.tenant_id,authority.learner_id,requested_id
        )::text,48
    ));

    IF EXISTS (
        SELECT FROM retrieval.evidence_tombstone tombstone
        WHERE (tombstone.tenant_id,tombstone.learner_id,tombstone.evidence_id)=
              (authority.tenant_id,authority.learner_id,requested_id)
    ) THEN
        outcome := 'gone';
    ELSIF EXISTS (
        SELECT FROM retrieval.evidence_set evidence
        WHERE (evidence.tenant_id,evidence.learner_id,evidence.evidence_id)=
              (authority.tenant_id,authority.learner_id,requested_id)
    ) THEN
        IF representation='evidence' THEN
            payload := retrieval.current_evidence_set(
                authority.tenant_id,authority.learner_id,requested_id
            );
        ELSE
            payload := retrieval.current_evidence_context(
                authority.tenant_id,authority.learner_id,requested_id
            );
        END IF;
        outcome := CASE WHEN payload IS NULL THEN 'stale' ELSE 'found' END;
    ELSE
        outcome := 'not_found';
    END IF;

    -- Re-read the session after all waits and source work. This binds the
    -- returned representation to the same verified tenant and stable user.
    IF authority.expires_at<=clock_timestamp() OR NOT EXISTS (
        SELECT FROM identity.session active_session
        WHERE active_session.token_hash=public.digest(session_token,'sha256')
          AND active_session.tenant_id=authority.tenant_id
          AND active_session.user_id=authority.learner_id
          AND active_session.expires_at>clock_timestamp()
          AND active_session.revoked_at IS NULL
    ) THEN
        RETURN pg_catalog.jsonb_build_object('status','unauthenticated');
    END IF;
    IF outcome='found' THEN
        RETURN pg_catalog.jsonb_build_object(
            'status','found',representation,payload
        );
    END IF;
    RETURN pg_catalog.jsonb_build_object('status',outcome);
END
$function$;

-- CREATE OR REPLACE retains all explicit execution grants on the existing API.
CREATE OR REPLACE FUNCTION retrieval.read_evidence_set(
    session_token text,requested_id uuid
)
RETURNS jsonb
LANGUAGE sql VOLATILE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
    SELECT retrieval.resolve_evidence_read(
        session_token,requested_id,'evidence'
    )
$function$;

CREATE FUNCTION retrieval.read_evidence_context(
    session_token text,requested_id uuid
)
RETURNS jsonb
LANGUAGE sql VOLATILE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
    SELECT retrieval.resolve_evidence_read(
        session_token,requested_id,'context'
    )
$function$;

REVOKE ALL ON FUNCTION
    retrieval.current_evidence_context(uuid,uuid,uuid),
    retrieval.resolve_evidence_read(text,uuid,text),
    retrieval.read_evidence_set(text,uuid),
    retrieval.read_evidence_context(text,uuid)
FROM PUBLIC;

COMMIT;
