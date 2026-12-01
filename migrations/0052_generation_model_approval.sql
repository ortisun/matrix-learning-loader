BEGIN;

CREATE TABLE retrieval.generation_model_approval (
    approval_id uuid PRIMARY KEY,
    provider_model text NOT NULL CHECK(length(provider_model) BETWEEN 1 AND 256 AND provider_model=btrim(provider_model)),
    provider_digest text NOT NULL CHECK(provider_digest ~ '^[0-9a-f]{64}$'),
    prompt_policy text NOT NULL CHECK(prompt_policy='grounded-draft/1'),
    prompt_sha256 text NOT NULL CHECK(prompt_sha256 ~ '^[0-9a-f]{64}$'),
    dataset_sha256 text NOT NULL CHECK(dataset_sha256 ~ '^[0-9a-f]{64}$'),
    capture_sha256 text NOT NULL CHECK(capture_sha256 ~ '^[0-9a-f]{64}$'),
    report_sha256 text NOT NULL CHECK(report_sha256 ~ '^[0-9a-f]{64}$'),
    reviewer text NOT NULL CHECK(char_length(reviewer) BETWEEN 1 AND 120 AND reviewer=btrim(reviewer)),
    approved_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    UNIQUE(approval_id,provider_model,provider_digest)
);

ALTER TABLE retrieval.generation_model
    ADD COLUMN approval_id uuid UNIQUE,
    ADD COLUMN retired boolean NOT NULL DEFAULT false,
    ADD FOREIGN KEY(approval_id,provider_model,provider_digest)
        REFERENCES retrieval.generation_model_approval(approval_id,provider_model,provider_digest);

-- An old job must never inherit an approval granted after its consent and lease.
UPDATE retrieval.generation_model SET enabled=false,retired=true;

ALTER TABLE retrieval.generation_model ADD CONSTRAINT generation_model_release_approval
    CHECK(NOT enabled OR (approval_id IS NOT NULL AND NOT retired));

CREATE FUNCTION retrieval.generation_approval_immutable()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
    RAISE EXCEPTION 'generation model approval is immutable' USING ERRCODE='23514';
END
$function$;

CREATE TRIGGER generation_approval_immutable
BEFORE UPDATE OR DELETE ON retrieval.generation_model_approval
FOR EACH ROW EXECUTE FUNCTION retrieval.generation_approval_immutable();

CREATE FUNCTION retrieval.preserve_generation_model_binding()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
    -- A retired ID remains reserved, including IDs registered before approvals existed.
    IF TG_OP='DELETE' THEN
        IF OLD.retired OR OLD.approval_id IS NOT NULL THEN
            RAISE EXCEPTION 'generation model identity is reserved' USING ERRCODE='23514';
        END IF;
        RETURN OLD;
    END IF;
    IF OLD.retired AND NEW IS DISTINCT FROM OLD THEN
        RAISE EXCEPTION 'generation model is retired' USING ERRCODE='23514';
    END IF;
    IF OLD.approval_id IS NOT NULL AND
       (NEW.model_id,NEW.provider_model,NEW.provider_digest,NEW.approval_id)
        IS DISTINCT FROM
       (OLD.model_id,OLD.provider_model,OLD.provider_digest,OLD.approval_id) THEN
        RAISE EXCEPTION 'approved generation model binding is immutable' USING ERRCODE='23514';
    END IF;
    IF OLD.enabled AND NOT NEW.enabled THEN
        NEW.retired:=true;
    END IF;
    RETURN NEW;
END
$function$;

CREATE TRIGGER preserve_generation_model_binding
BEFORE UPDATE OR DELETE ON retrieval.generation_model
FOR EACH ROW EXECUTE FUNCTION retrieval.preserve_generation_model_binding();

CREATE FUNCTION retrieval.generation_model_available(requested_model text)
RETURNS boolean LANGUAGE sql STABLE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
    SELECT EXISTS(
        SELECT FROM retrieval.generation_model model
        WHERE model.model_id=requested_model AND model.enabled
    );
$function$;

REVOKE ALL ON retrieval.generation_model_approval FROM PUBLIC;
REVOKE ALL ON FUNCTION retrieval.generation_approval_immutable(),
    retrieval.preserve_generation_model_binding(),retrieval.generation_model_available(text) FROM PUBLIC;

COMMIT;
