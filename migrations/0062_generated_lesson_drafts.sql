BEGIN;

-- Lesson-family serialization is shared by trusted authoring and raw SQL. It
-- closes the otherwise invisible gap between checking that a family is empty
-- and recording a generated revision 1.
CREATE FUNCTION content.lesson_family_key(
    program text,curriculum text,lesson text,locale text
)
RETURNS bigint
LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
SET search_path=pg_catalog,pg_temp
RETURN hashtextextended(jsonb_build_array(program,curriculum,lesson,locale)::text,62);

CREATE FUNCTION content.lock_lesson_family_insert()
RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
BEGIN
    PERFORM pg_advisory_xact_lock(content.lesson_family_key(
        NEW.program_id,NEW.curriculum_version,NEW.lesson_id,NEW.locale
    ));
    RETURN NEW;
END
$function$;

CREATE TRIGGER serialize_lesson_family_insert
BEFORE INSERT ON content.lesson
FOR EACH ROW EXECUTE FUNCTION content.lock_lesson_family_insert();

-- This durable editorial provenance intentionally has no foreign key to the
-- private generation job. Removing learner evidence must not rewrite an
-- already-saved editorial draft or erase why its family needs human review.
CREATE TABLE content.generated_lesson_origin (
    origin_edition_id uuid PRIMARY KEY REFERENCES content.lesson(edition_id),
    actor_tenant_id uuid NOT NULL,
    actor_user_id uuid NOT NULL,
    request_nonce uuid NOT NULL,
    evidence_id uuid NOT NULL,
    receipt_id uuid NOT NULL,
    claim_ordinal smallint NOT NULL CHECK(claim_ordinal BETWEEN 1 AND 2),
    program_id text NOT NULL,
    curriculum_version text NOT NULL,
    objective_id text NOT NULL,
    lesson_id text NOT NULL,
    locale text NOT NULL CHECK(locale IN ('en-US','pt-BR')),
    source_text text NOT NULL CHECK(length(btrim(source_text)) BETWEEN 1 AND 250),
    source_quote text NOT NULL CHECK(char_length(source_quote) BETWEEN 5 AND 200),
    source_title text NOT NULL CHECK(length(btrim(source_title)) BETWEEN 1 AND 256),
    source_id uuid NOT NULL,
    source_revision integer NOT NULL CHECK(source_revision>0),
    source_locale text NOT NULL CHECK(source_locale IN ('en-US','pt-BR')),
    source_content_hash text NOT NULL CHECK(source_content_hash ~ '^[0-9a-f]{64}$'),
    source_urls text[] NOT NULL CHECK(cardinality(source_urls)>0),
    model_id text NOT NULL CHECK(length(model_id) BETWEEN 1 AND 128),
    model_digest text NOT NULL CHECK(model_digest ~ '^[0-9a-f]{64}$'),
    public_program_id uuid NOT NULL,
    program_name text NOT NULL CHECK(length(btrim(program_name)) BETWEEN 1 AND 256),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    UNIQUE(actor_tenant_id,actor_user_id,request_nonce),
    UNIQUE(program_id,curriculum_version,lesson_id,locale)
);

CREATE FUNCTION content.reject_generated_lesson_origin_mutation()
RETURNS trigger
LANGUAGE plpgsql
SET search_path=pg_catalog
AS $function$
BEGIN
    RAISE EXCEPTION 'generated lesson provenance is immutable' USING ERRCODE='55000';
END
$function$;

CREATE TRIGGER immutable_generated_lesson_origin
BEFORE UPDATE OR DELETE ON content.generated_lesson_origin
FOR EACH ROW EXECUTE FUNCTION content.reject_generated_lesson_origin_mutation();

-- Generated revisions are immutable material snapshots. Manual lesson families
-- retain their existing update behavior.
CREATE FUNCTION content.protect_generated_lesson_material()
RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE generated_family boolean;
BEGIN
    PERFORM pg_advisory_xact_lock(content.lesson_family_key(
        OLD.program_id,OLD.curriculum_version,OLD.lesson_id,OLD.locale
    ));
    IF (NEW.program_id,NEW.curriculum_version,NEW.lesson_id,NEW.locale)
       IS DISTINCT FROM
       (OLD.program_id,OLD.curriculum_version,OLD.lesson_id,OLD.locale) THEN
        PERFORM pg_advisory_xact_lock(content.lesson_family_key(
            NEW.program_id,NEW.curriculum_version,NEW.lesson_id,NEW.locale
        ));
    END IF;
    SELECT EXISTS(
        SELECT FROM content.generated_lesson_origin origin
        WHERE (origin.program_id,origin.curriculum_version,origin.lesson_id,origin.locale)=
              (OLD.program_id,OLD.curriculum_version,OLD.lesson_id,OLD.locale)
           OR (origin.program_id,origin.curriculum_version,origin.lesson_id,origin.locale)=
              (NEW.program_id,NEW.curriculum_version,NEW.lesson_id,NEW.locale)
    ) INTO generated_family;
    IF generated_family AND NEW IS DISTINCT FROM OLD THEN
        RAISE EXCEPTION 'generated lesson editions are immutable' USING ERRCODE='55000';
    END IF;
    RETURN NEW;
END
$function$;

CREATE TRIGGER immutable_generated_lesson_material
BEFORE UPDATE ON content.lesson
FOR EACH ROW EXECUTE FUNCTION content.protect_generated_lesson_material();

-- Both reads and writes require the learner's strict-policy authority first,
-- followed by the exact catalog-manager grant. The returned projection contains
-- one verified public citation and never the private question or sibling sources.
CREATE FUNCTION content.generated_lesson_source(
    session_token text,requested_evidence uuid,requested_receipt uuid,
    requested_ordinal smallint
)
RETURNS jsonb
LANGUAGE plpgsql VOLATILE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    learner_authority record;
    manager_authority record;
    initial jsonb;
    resolved jsonb;
    selected_source jsonb;
    source_job retrieval.generation_job%ROWTYPE;
    source_edition content.lesson%ROWTYPE;
    source_program catalog.program%ROWTYPE;
BEGIN
    SELECT * INTO STRICT learner_authority
    FROM workspace.mistake_authority(session_token,false);
    IF learner_authority.status<>'authorized' THEN
        RETURN jsonb_build_object('status',learner_authority.status);
    END IF;
    SELECT * INTO STRICT manager_authority
    FROM identity.lock_platform_catalog_manager(session_token,false);
    IF manager_authority.status<>'authorized'
       OR (manager_authority.actor_tenant_id,manager_authority.actor_user_id)
          IS DISTINCT FROM (learner_authority.tenant_id,learner_authority.learner_id) THEN
        RETURN jsonb_build_object('status',CASE
            WHEN manager_authority.status='unauthenticated' THEN 'unauthenticated'
            ELSE 'forbidden' END);
    END IF;
    IF requested_evidence IS NULL OR requested_receipt IS NULL
       OR requested_ordinal IS NULL OR requested_ordinal NOT BETWEEN 1 AND 2 THEN
        RETURN jsonb_build_object('status','not_found');
    END IF;

    initial:=retrieval.verified_generation_claim(
        session_token,requested_evidence,requested_receipt,requested_ordinal
    );
    IF initial->>'status' IS DISTINCT FROM 'found' THEN RETURN initial; END IF;
    selected_source:=initial->'source';

    SELECT job.* INTO source_job
    FROM retrieval.generation_job job
    WHERE (job.tenant_id,job.learner_id,job.evidence_id,job.receipt_id)=
          (learner_authority.tenant_id,learner_authority.learner_id,
           requested_evidence,requested_receipt)
      AND job.state='completed'
    FOR KEY SHARE;
    IF NOT FOUND THEN RETURN jsonb_build_object('status','not_found'); END IF;

    SELECT program.* INTO source_program
    FROM content.lesson lesson
    JOIN catalog.program program ON program.program_id=lesson.program_id
    WHERE lesson.edition_id::text=selected_source->>'source_id'
      AND lesson.revision=analytics.safe_u32(selected_source->'revision')
      AND program.listed
    FOR SHARE OF program;
    IF NOT FOUND THEN RETURN jsonb_build_object('status','stale'); END IF;

    SELECT lesson.* INTO source_edition
    FROM content.lesson lesson
    WHERE lesson.edition_id::text=selected_source->>'source_id'
      AND lesson.revision=analytics.safe_u32(selected_source->'revision')
      AND lesson.locale=selected_source->>'locale'
      AND lesson.program_id=source_program.program_id
    FOR SHARE;
    IF NOT FOUND THEN RETURN jsonb_build_object('status','stale'); END IF;

    PERFORM FROM content.approval approval
    WHERE (approval.program_id,approval.curriculum_version,approval.lesson_id,
           approval.locale,approval.revision)=
          (source_edition.program_id,source_edition.curriculum_version,
           source_edition.lesson_id,source_edition.locale,source_edition.revision)
    FOR SHARE;
    IF NOT FOUND THEN RETURN jsonb_build_object('status','stale'); END IF;

    resolved:=retrieval.verified_generation_claim(
        session_token,requested_evidence,requested_receipt,requested_ordinal
    );
    IF resolved->>'status' IS DISTINCT FROM 'found' THEN RETURN resolved; END IF;
    IF resolved->'source' IS DISTINCT FROM selected_source THEN
        RETURN jsonb_build_object('status','stale');
    END IF;
    IF manager_authority.expires_at<=clock_timestamp()
       OR NOT EXISTS(
           SELECT FROM identity.session active_session
           JOIN identity.platform_catalog_manager manager
             ON (manager.tenant_id,manager.user_id)=
                (active_session.tenant_id,active_session.user_id)
           WHERE active_session.token_hash=public.digest(session_token,'sha256')
             AND (active_session.tenant_id,active_session.user_id)=
                 (manager_authority.actor_tenant_id,manager_authority.actor_user_id)
             AND active_session.expires_at>clock_timestamp()
             AND active_session.revoked_at IS NULL
       ) THEN
        RETURN jsonb_build_object('status','unauthenticated');
    END IF;
    IF length(btrim(source_program.name)) NOT BETWEEN 1 AND 256 THEN
        RETURN jsonb_build_object('status','not_found');
    END IF;
    IF cardinality(source_edition.source_urls) NOT BETWEEN 1 AND 20
       OR EXISTS(
           SELECT FROM unnest(source_edition.source_urls) source_url
           WHERE source_url IS NULL OR length(btrim(source_url)) NOT BETWEEN 1 AND 2048
       ) THEN
        RETURN jsonb_build_object('status','not_found');
    END IF;

    RETURN jsonb_build_object('status','found','source',jsonb_build_object(
        'text',selected_source->>'text',
        'quote',selected_source->>'quote',
        'title',selected_source->>'title',
        'source_id',selected_source->>'source_id',
        'revision',source_edition.revision,
        'locale',source_edition.locale,
        'content_hash',selected_source->>'content_hash',
        'model_id',source_job.model_id,
        'model_digest',source_job.provider_digest,
        'program_id',source_program.public_id,
        'program_name',source_program.name,
        'curriculum',source_edition.curriculum_version,
        'objective',source_edition.objective_id,
        'source_urls',source_edition.source_urls
    ));
END
$function$;

CREATE FUNCTION content.create_generated_lesson(
    session_token text,requested_evidence uuid,requested_receipt uuid,
    requested_ordinal smallint,requested_nonce uuid,expected_source jsonb,
    requested_lesson text,requested_title text,requested_body text
)
RETURNS TABLE(status text,edition_id uuid)
LANGUAGE plpgsql VOLATILE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    learner_authority record;
    manager_authority record;
    initial jsonb;
    resolved jsonb;
    selected_source jsonb;
    existing_origin content.generated_lesson_origin%ROWTYPE;
    existing_lesson content.lesson%ROWTYPE;
    stored_status text;
    stored_edition uuid;
    internal_program text;
    origin_lesson_found boolean;
BEGIN
    -- The strict/workspace write lock must precede the manager session/grant lock.
    SELECT * INTO STRICT learner_authority
    FROM workspace.mistake_authority(session_token,true);
    IF learner_authority.status<>'authorized' THEN
        RETURN QUERY SELECT learner_authority.status,NULL::uuid;
        RETURN;
    END IF;
    SELECT * INTO STRICT manager_authority
    FROM identity.lock_platform_catalog_manager(session_token,true);
    IF manager_authority.status<>'authorized'
       OR (manager_authority.actor_tenant_id,manager_authority.actor_user_id)
          IS DISTINCT FROM (learner_authority.tenant_id,learner_authority.learner_id) THEN
        RETURN QUERY SELECT CASE
            WHEN manager_authority.status='unauthenticated' THEN 'unauthenticated'::text
            ELSE 'forbidden'::text END,NULL::uuid;
        RETURN;
    END IF;
    IF requested_evidence IS NULL OR requested_receipt IS NULL
       OR requested_ordinal IS NULL OR requested_ordinal NOT BETWEEN 1 AND 2
       OR requested_nonce IS NULL OR expected_source IS NULL
       OR jsonb_typeof(expected_source) IS DISTINCT FROM 'object'
       OR pg_column_size(expected_source)>65536
       OR requested_lesson IS NULL
       OR length(btrim(requested_lesson)) NOT BETWEEN 1 AND 96
       OR pg_column_size(requested_lesson)>768
       OR requested_title IS NULL
       OR length(btrim(requested_title)) NOT BETWEEN 1 AND 200
       OR pg_column_size(requested_title)>1600
       OR requested_body IS NULL
       OR btrim(requested_body)=''
       OR octet_length(requested_body)>61440 THEN
        RETURN QUERY SELECT 'invalid'::text,NULL::uuid;
        RETURN;
    END IF;

    BEGIN
        initial:=content.generated_lesson_source(
            session_token,requested_evidence,requested_receipt,requested_ordinal
        );
        IF initial->>'status' IS DISTINCT FROM 'found' THEN
            RETURN QUERY SELECT initial->>'status',NULL::uuid;
            RETURN;
        END IF;
        selected_source:=initial->'source';
        IF selected_source IS DISTINCT FROM expected_source THEN
            RETURN QUERY SELECT 'stale'::text,NULL::uuid;
            RETURN;
        END IF;
        SELECT program.program_id INTO internal_program
        FROM catalog.program program
        WHERE program.public_id=(selected_source->>'program_id')::uuid
          AND program.name=selected_source->>'program_name'
        FOR SHARE;
        IF NOT FOUND THEN
            RETURN QUERY SELECT 'stale'::text,NULL::uuid;
            RETURN;
        END IF;

        PERFORM pg_advisory_xact_lock(content.lesson_family_key(
            internal_program,selected_source->>'curriculum',
            requested_lesson,selected_source->>'locale'
        ));

        SELECT origin.* INTO existing_origin
        FROM content.generated_lesson_origin origin
        WHERE (origin.actor_tenant_id,origin.actor_user_id,origin.request_nonce)=
              (learner_authority.tenant_id,learner_authority.learner_id,requested_nonce)
        FOR UPDATE;
        IF FOUND THEN
            SELECT lesson.* INTO existing_lesson
            FROM content.lesson lesson
            WHERE lesson.edition_id=existing_origin.origin_edition_id;
            origin_lesson_found:=FOUND;
            resolved:=content.generated_lesson_source(
                session_token,requested_evidence,requested_receipt,requested_ordinal
            );
            IF resolved->>'status' IS DISTINCT FROM 'found' THEN
                RETURN QUERY SELECT resolved->>'status',NULL::uuid;
                RETURN;
            END IF;
            IF resolved->'source' IS DISTINCT FROM selected_source
               OR selected_source IS DISTINCT FROM expected_source THEN
                RETURN QUERY SELECT 'stale'::text,NULL::uuid;
                RETURN;
            END IF;
            IF origin_lesson_found
               AND existing_origin.evidence_id=requested_evidence
               AND existing_origin.receipt_id=requested_receipt
               AND existing_origin.claim_ordinal=requested_ordinal
               AND existing_origin.program_id=internal_program
               AND existing_origin.curriculum_version=selected_source->>'curriculum'
               AND existing_origin.objective_id=selected_source->>'objective'
               AND existing_origin.lesson_id=requested_lesson
               AND existing_origin.locale=selected_source->>'locale'
               AND existing_origin.source_text=selected_source->>'text'
               AND existing_origin.source_quote=selected_source->>'quote'
               AND existing_origin.source_title=selected_source->>'title'
               AND existing_origin.source_id=(selected_source->>'source_id')::uuid
               AND existing_origin.source_revision=(selected_source->>'revision')::integer
               AND existing_origin.source_locale=selected_source->>'locale'
               AND existing_origin.source_content_hash=selected_source->>'content_hash'
               AND existing_origin.source_urls=ARRAY(
                   SELECT jsonb_array_elements_text(selected_source->'source_urls'))
               AND existing_origin.model_id=selected_source->>'model_id'
               AND existing_origin.model_digest=selected_source->>'model_digest'
               AND existing_origin.public_program_id=(selected_source->>'program_id')::uuid
               AND existing_origin.program_name=selected_source->>'program_name'
               AND existing_lesson.revision=1
               AND existing_lesson.objective_id=existing_origin.objective_id
               AND existing_lesson.title=requested_title
               AND existing_lesson.body=requested_body
               AND existing_lesson.source_urls=existing_origin.source_urls THEN
                RETURN QUERY SELECT 'replayed'::text,existing_origin.origin_edition_id;
            ELSE
                RETURN QUERY SELECT 'conflict'::text,NULL::uuid;
            END IF;
            RETURN;
        END IF;

        IF EXISTS(
            SELECT FROM content.lesson lesson
            WHERE (lesson.program_id,lesson.curriculum_version,lesson.lesson_id,lesson.locale)=
                  (internal_program,selected_source->>'curriculum',requested_lesson,
                   selected_source->>'locale')
        ) OR EXISTS(
            SELECT FROM content.generated_lesson_origin origin
            WHERE (origin.program_id,origin.curriculum_version,origin.lesson_id,origin.locale)=
                  (internal_program,selected_source->>'curriculum',requested_lesson,
                   selected_source->>'locale')
        ) THEN
            RETURN QUERY SELECT 'conflict'::text,NULL::uuid;
            RETURN;
        END IF;

        SELECT draft.status,draft.edition_id INTO STRICT stored_status,stored_edition
        FROM content.author_store_lesson(
            session_token,(selected_source->>'program_id')::uuid,
            selected_source->>'curriculum',selected_source->>'objective',
            requested_lesson,1,selected_source->>'locale',requested_title,requested_body,
            ARRAY(SELECT jsonb_array_elements_text(selected_source->'source_urls'))
        ) draft;
        IF stored_status<>'created' THEN
            RETURN QUERY SELECT CASE WHEN stored_status IN
                ('unauthenticated','forbidden','not_found') THEN stored_status ELSE 'conflict' END,
                NULL::uuid;
            RETURN;
        END IF;

        resolved:=content.generated_lesson_source(
            session_token,requested_evidence,requested_receipt,requested_ordinal
        );
        IF resolved->>'status' IS DISTINCT FROM 'found'
           OR resolved->'source' IS DISTINCT FROM selected_source
           OR resolved->'source' IS DISTINCT FROM expected_source THEN
            RAISE EXCEPTION 'generated lesson source changed' USING ERRCODE='P0062';
        END IF;

        INSERT INTO content.generated_lesson_origin(
            origin_edition_id,actor_tenant_id,actor_user_id,request_nonce,
            evidence_id,receipt_id,claim_ordinal,program_id,curriculum_version,
            objective_id,lesson_id,locale,source_text,
            source_quote,source_title,source_id,source_revision,source_locale,
            source_content_hash,source_urls,model_id,model_digest,
            public_program_id,program_name
        ) VALUES (
            stored_edition,learner_authority.tenant_id,learner_authority.learner_id,
            requested_nonce,requested_evidence,requested_receipt,requested_ordinal,
            internal_program,selected_source->>'curriculum',selected_source->>'objective',
            requested_lesson,selected_source->>'locale',selected_source->>'text',
            selected_source->>'quote',selected_source->>'title',
            (selected_source->>'source_id')::uuid,(selected_source->>'revision')::integer,
            selected_source->>'locale',selected_source->>'content_hash',
            ARRAY(SELECT jsonb_array_elements_text(selected_source->'source_urls')),
            selected_source->>'model_id',selected_source->>'model_digest',
            (selected_source->>'program_id')::uuid,selected_source->>'program_name'
        );

        -- Revalidate after every potentially waiting write, including provenance
        -- uniqueness arbitration and testable late revocation/expiry hooks.
        resolved:=content.generated_lesson_source(
            session_token,requested_evidence,requested_receipt,requested_ordinal
        );
        IF resolved->>'status' IS DISTINCT FROM 'found'
           OR resolved->'source' IS DISTINCT FROM selected_source
           OR resolved->'source' IS DISTINCT FROM expected_source THEN
            RAISE EXCEPTION 'generated lesson source changed' USING ERRCODE='P0062';
        END IF;
        RETURN QUERY SELECT 'created'::text,stored_edition;
        RETURN;
    EXCEPTION
        WHEN SQLSTATE 'P0062' THEN
            RETURN QUERY SELECT CASE WHEN resolved->>'status'='found'
                THEN 'stale' ELSE coalesce(resolved->>'status','stale') END,NULL::uuid;
            RETURN;
        WHEN unique_violation THEN
            RETURN QUERY SELECT 'conflict'::text,NULL::uuid;
            RETURN;
    END;
END
$function$;

CREATE FUNCTION content.lesson_generation_provenance(
    session_token text,program_uuid uuid,requested_edition uuid
)
RETURNS jsonb
LANGUAGE plpgsql VOLATILE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE learner_authority record;manager_authority record;reviewer_authority record;snapshot jsonb;
BEGIN
    SELECT * INTO STRICT learner_authority
    FROM workspace.mistake_authority(session_token,false);
    IF learner_authority.status<>'authorized' THEN RETURN NULL; END IF;
    SELECT * INTO STRICT manager_authority
    FROM identity.lock_platform_catalog_manager(session_token,false);
    IF manager_authority.status='authorized' THEN
        IF (manager_authority.actor_tenant_id,manager_authority.actor_user_id)
           IS DISTINCT FROM (learner_authority.tenant_id,learner_authority.learner_id) THEN
            RETURN NULL;
        END IF;
    ELSE
        SELECT * INTO STRICT reviewer_authority
        FROM identity.lock_platform_content_reviewer(session_token,false);
        IF reviewer_authority.status<>'authorized'
           OR (reviewer_authority.actor_tenant_id,reviewer_authority.actor_user_id)
              IS DISTINCT FROM (learner_authority.tenant_id,learner_authority.learner_id) THEN
            RETURN NULL;
        END IF;
    END IF;
    IF program_uuid IS NULL OR requested_edition IS NULL THEN RETURN NULL; END IF;
    SELECT jsonb_build_object(
        'text',origin.source_text,'quote',origin.source_quote,
        'title',origin.source_title,'source_id',origin.source_id,
        'revision',origin.source_revision,'locale',origin.source_locale,
        'content_hash',origin.source_content_hash,'model_id',origin.model_id,
        'model_digest',origin.model_digest,'receipt_id',origin.receipt_id,
        'ordinal',origin.claim_ordinal
    ) INTO snapshot
    FROM catalog.program program
    JOIN content.lesson edition ON edition.program_id=program.program_id
    JOIN content.generated_lesson_origin origin
      ON (origin.program_id,origin.curriculum_version,origin.lesson_id,origin.locale)=
         (edition.program_id,edition.curriculum_version,edition.lesson_id,edition.locale)
    WHERE program.public_id=program_uuid AND edition.edition_id=requested_edition;
    IF learner_authority.expires_at<=clock_timestamp() OR NOT EXISTS(
        SELECT FROM identity.session active_session
        WHERE active_session.token_hash=public.digest(session_token,'sha256')
          AND (active_session.tenant_id,active_session.user_id)=
              (learner_authority.tenant_id,learner_authority.learner_id)
          AND active_session.expires_at>clock_timestamp()
          AND active_session.revoked_at IS NULL
    ) THEN RETURN NULL; END IF;
    RETURN snapshot;
END
$function$;

-- Approval writers take a shared family lock before the deferred policy check.
-- Generated creation and every lesson insert use the matching exclusive lock.
CREATE FUNCTION content.lock_approval_family()
RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
BEGIN
    IF TG_OP='UPDATE' THEN
        PERFORM pg_advisory_xact_lock_shared(content.lesson_family_key(
            OLD.program_id,OLD.curriculum_version,OLD.lesson_id,OLD.locale
        ));
    END IF;
    PERFORM pg_advisory_xact_lock_shared(content.lesson_family_key(
        NEW.program_id,NEW.curriculum_version,NEW.lesson_id,NEW.locale
    ));
    RETURN NEW;
END
$function$;

CREATE TRIGGER serialize_approval_family
BEFORE INSERT OR UPDATE ON content.approval
FOR EACH ROW EXECUTE FUNCTION content.lock_approval_family();

CREATE FUNCTION content.validate_generated_lesson_approval()
RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE edition content.lesson%ROWTYPE;origin content.generated_lesson_origin%ROWTYPE;
        review content.browser_review_event%ROWTYPE;material text;
BEGIN
    SELECT lesson.* INTO edition FROM content.lesson lesson
    WHERE (lesson.program_id,lesson.curriculum_version,lesson.lesson_id,
           lesson.locale,lesson.revision)=
          (NEW.program_id,NEW.curriculum_version,NEW.lesson_id,
           NEW.locale,NEW.revision);
    IF NOT FOUND THEN RETURN NEW; END IF;
    SELECT provenance.* INTO origin FROM content.generated_lesson_origin provenance
    WHERE (provenance.program_id,provenance.curriculum_version,
           provenance.lesson_id,provenance.locale)=
          (edition.program_id,edition.curriculum_version,
           edition.lesson_id,edition.locale);
    IF NOT FOUND THEN RETURN NEW; END IF;
    SELECT event.* INTO review FROM content.browser_review_event event
    WHERE event.edition_id=edition.edition_id;
    material:=content.lesson_material_digest(
        edition.program_id,edition.curriculum_version,edition.objective_id,
        edition.lesson_id,edition.revision,edition.locale,edition.title,
        edition.body,edition.source_urls
    );
    IF NOT FOUND OR review.rationale IS DISTINCT FROM NEW.rationale
       OR review.material_digest IS DISTINCT FROM material
       OR review.actor_user_id=origin.actor_user_id
       OR NOT EXISTS(
           SELECT FROM content.authoring_event authored
           WHERE authored.resource_kind='lesson'
             AND authored.edition_id=edition.edition_id
       )
       OR EXISTS(
           SELECT FROM content.authoring_event authored
           WHERE authored.resource_kind='lesson'
             AND authored.edition_id=edition.edition_id
             AND authored.actor_user_id=review.actor_user_id
       ) THEN
        RAISE EXCEPTION 'generated lessons require independent browser review'
            USING ERRCODE='23514',CONSTRAINT='generated_lesson_review';
    END IF;
    RETURN NEW;
END
$function$;

CREATE CONSTRAINT TRIGGER generated_lesson_review
AFTER INSERT OR UPDATE ON content.approval
DEFERRABLE INITIALLY DEFERRED
FOR EACH ROW EXECUTE FUNCTION content.validate_generated_lesson_approval();

-- Include the generated-family origin in the existing reviewer-facing self
-- review indicator. The result shape and all legacy behavior stay unchanged.
CREATE OR REPLACE FUNCTION content.reviewer_edition(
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
           ) OR EXISTS (
               SELECT FROM content.generated_lesson_origin origin
               WHERE (origin.program_id,origin.curriculum_version,
                      origin.lesson_id,origin.locale)=
                     (lesson.program_id,lesson.curriculum_version,
                      lesson.lesson_id,lesson.locale)
                 AND origin.actor_user_id=authority.actor_user_id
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

CREATE OR REPLACE FUNCTION content.approve_browser_edition(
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
    PERFORM pg_advisory_xact_lock_shared(content.lesson_family_key(
        lesson_record.program_id,lesson_record.curriculum_version,
        lesson_record.lesson_id,lesson_record.locale
    ));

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

    IF EXISTS (
        SELECT FROM content.authoring_event authored
        WHERE authored.resource_kind='lesson'
          AND authored.edition_id=lesson_record.edition_id
          AND authored.actor_user_id=authority.actor_user_id
    ) OR EXISTS (
        SELECT FROM content.generated_lesson_origin origin
        WHERE (origin.program_id,origin.curriculum_version,origin.lesson_id,origin.locale)=
              (lesson_record.program_id,lesson_record.curriculum_version,
               lesson_record.lesson_id,lesson_record.locale)
          AND origin.actor_user_id=authority.actor_user_id
    ) THEN
        RETURN 'self_review';
    END IF;
    IF EXISTS (
        SELECT FROM content.generated_lesson_origin origin
        WHERE (origin.program_id,origin.curriculum_version,origin.lesson_id,origin.locale)=
              (lesson_record.program_id,lesson_record.curriculum_version,
               lesson_record.lesson_id,lesson_record.locale)
    ) AND NOT EXISTS (
        SELECT FROM content.authoring_event authored
        WHERE authored.resource_kind='lesson'
          AND authored.edition_id=lesson_record.edition_id
    ) THEN
        RETURN 'conflict';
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

REVOKE ALL ON content.generated_lesson_origin FROM PUBLIC;
REVOKE ALL ON FUNCTION
    content.lesson_family_key(text,text,text,text),
    content.lock_lesson_family_insert(),
    content.reject_generated_lesson_origin_mutation(),
    content.protect_generated_lesson_material(),
    content.generated_lesson_source(text,uuid,uuid,smallint),
    content.create_generated_lesson(text,uuid,uuid,smallint,uuid,jsonb,text,text,text),
    content.lesson_generation_provenance(text,uuid,uuid),
    content.lock_approval_family(),
    content.validate_generated_lesson_approval()
FROM PUBLIC;

COMMIT;
