BEGIN;

CREATE INDEX generation_jobs_library_history
ON retrieval.generation_job(
    tenant_id,learner_id,evidence_id,created_at DESC,receipt_id DESC
)
INCLUDE(state,model_id,expires_at);

CREATE FUNCTION retrieval.library_generations(
    session_token text,requested_evidence uuid
)
RETURNS jsonb
LANGUAGE plpgsql VOLATILE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    authority record;
    manifest jsonb;
    jobs jsonb;
    outcome text;
    now_at timestamptz;
BEGIN
    SELECT * INTO STRICT authority
    FROM workspace.mistake_authority(session_token,false);
    IF authority.status='unauthenticated' THEN
        RETURN pg_catalog.jsonb_build_object('status','unauthenticated');
    ELSIF authority.status='restricted' THEN
        RETURN pg_catalog.jsonb_build_object('status','restricted');
    END IF;
    IF requested_evidence IS NULL THEN
        RETURN pg_catalog.jsonb_build_object('status','invalid');
    END IF;

    PERFORM pg_catalog.pg_advisory_xact_lock_shared(
        pg_catalog.hashtextextended(pg_catalog.jsonb_build_array(
            authority.tenant_id,authority.learner_id,requested_evidence
        )::text,48)
    );

    IF EXISTS (
        SELECT FROM retrieval.evidence_tombstone tombstone
        WHERE (tombstone.tenant_id,tombstone.learner_id,tombstone.evidence_id)=
              (authority.tenant_id,authority.learner_id,requested_evidence)
    ) THEN
        outcome:='gone';
    ELSIF EXISTS (
        SELECT FROM retrieval.evidence_set evidence
        WHERE (evidence.tenant_id,evidence.learner_id,evidence.evidence_id)=
              (authority.tenant_id,authority.learner_id,requested_evidence)
    ) THEN
        manifest:=retrieval.current_evidence_set(
            authority.tenant_id,authority.learner_id,requested_evidence
        );
        IF manifest IS NULL THEN
            outcome:='stale';
        ELSE
            now_at:=clock_timestamp();
            SELECT coalesce(pg_catalog.jsonb_agg(
                pg_catalog.jsonb_build_object(
                    'id',history.receipt_id,
                    'state',CASE WHEN history.state='leased'
                                 THEN 'running' ELSE history.state END,
                    'model_id',history.model_id,
                    'created_at',history.created_at
                ) ORDER BY history.created_at DESC,history.receipt_id DESC
            ),'[]'::jsonb)
            INTO jobs
            FROM (
                SELECT job.receipt_id,job.state,job.model_id,job.created_at
                FROM retrieval.generation_job job
                WHERE (job.tenant_id,job.learner_id,job.evidence_id)=
                      (authority.tenant_id,authority.learner_id,requested_evidence)
                  AND (job.state='completed' OR job.expires_at>now_at)
                ORDER BY job.created_at DESC,job.receipt_id DESC
                LIMIT 10
            ) history;
            outcome:='found';
        END IF;
    ELSE
        outcome:='not_found';
    END IF;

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
        RETURN pg_catalog.jsonb_build_object('status','found','jobs',jobs);
    END IF;
    RETURN pg_catalog.jsonb_build_object('status',outcome);
END
$function$;

REVOKE ALL ON FUNCTION retrieval.library_generations(text,uuid) FROM PUBLIC;

COMMIT;
