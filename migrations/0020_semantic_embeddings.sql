BEGIN;

-- Models are versioned registry entries. Runtime roles receive only the narrow
-- configuration function; registering a new version remains an operator action.
CREATE TABLE retrieval.embedding_model (
    id text PRIMARY KEY CHECK(length(id) BETWEEN 1 AND 128 AND id=btrim(id)),
    provider text NOT NULL CHECK(length(provider) BETWEEN 1 AND 128 AND provider=btrim(provider)),
    provider_model text NOT NULL CHECK(length(provider_model) BETWEEN 1 AND 256 AND provider_model=btrim(provider_model)),
    provider_digest text NOT NULL CHECK(provider_digest ~ '^[0-9a-f]{64}$'),
    dimensions integer NOT NULL CHECK(dimensions>0),
    modality text NOT NULL CHECK(modality='text'),
    distance text NOT NULL CHECK(distance='cosine'),
    normalization text NOT NULL CHECK(normalization='unit'),
    preprocessing_version text NOT NULL
        CHECK(length(preprocessing_version) BETWEEN 1 AND 128
              AND preprocessing_version=btrim(preprocessing_version)),
    registered_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    UNIQUE(provider,provider_model,provider_digest,preprocessing_version)
);

CREATE FUNCTION retrieval.lesson_embedding_input_hash(title text,body text)
RETURNS text
LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
SET search_path=pg_catalog
AS $function$
    SELECT pg_catalog.encode(
        public.digest(
            pg_catalog.convert_to(title,'UTF8')
            || '\x00'::pg_catalog.bytea
            || pg_catalog.convert_to(body,'UTF8'),
            'sha256'
        ),
        'hex'
    )
$function$;

CREATE TABLE retrieval.lesson_embedding (
    model_id text NOT NULL REFERENCES retrieval.embedding_model(id),
    edition_id uuid NOT NULL REFERENCES content.lesson(edition_id) ON DELETE CASCADE,
    revision integer NOT NULL CHECK(revision>0),
    input_hash text NOT NULL CHECK(input_hash ~ '^[0-9a-f]{64}$'),
    embedding public.vector NOT NULL,
    stored_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY(model_id,edition_id)
);

-- Retry state is scoped to the exact immutable input. Stale hashes and editions
-- never delay a newly published lesson revision. Consecutive deferrals wait
-- 1, 2, 4, 8, 16, 32, 60 and then 60 minutes, with the counter capped at 8.
CREATE TABLE retrieval.lesson_embedding_retry (
    model_id text NOT NULL REFERENCES retrieval.embedding_model(id),
    edition_id uuid NOT NULL REFERENCES content.lesson(edition_id) ON DELETE CASCADE,
    revision integer NOT NULL CHECK(revision>0),
    input_hash text NOT NULL CHECK(input_hash ~ '^[0-9a-f]{64}$'),
    failure_count integer NOT NULL CHECK(failure_count BETWEEN 1 AND 8),
    deferred_at timestamptz NOT NULL,
    next_attempt_at timestamptz NOT NULL CHECK(next_attempt_at>deferred_at),
    PRIMARY KEY(model_id,edition_id,revision,input_hash)
);

-- This trigger preserves table invariants even for an operator inserting rows
-- directly during recovery. Normal runtime writes use store_lesson_embedding.
CREATE FUNCTION retrieval.validate_lesson_embedding()
RETURNS trigger
LANGUAGE plpgsql
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE expected_dimensions integer;
BEGIN
    SELECT model.dimensions INTO expected_dimensions
    FROM retrieval.embedding_model model WHERE model.id=NEW.model_id;
    IF NOT FOUND
       OR public.vector_dims(NEW.embedding)<>expected_dimensions
       OR pg_catalog.abs(public.vector_norm(NEW.embedding)-1.0)>0.000001 THEN
        RAISE EXCEPTION 'incompatible lesson embedding'
            USING ERRCODE='23514',CONSTRAINT='lesson_embedding_vector';
    END IF;
    IF NOT EXISTS (
        SELECT FROM content.published_lesson lesson
        WHERE lesson.edition_id=NEW.edition_id AND lesson.revision=NEW.revision
          AND retrieval.lesson_embedding_input_hash(lesson.title,lesson.body)=NEW.input_hash
    ) THEN
        RAISE EXCEPTION 'lesson embedding is not current public content'
            USING ERRCODE='23514',CONSTRAINT='lesson_embedding_content';
    END IF;
    RETURN NEW;
END
$function$;

CREATE TRIGGER validate_lesson_embedding
BEFORE INSERT OR UPDATE ON retrieval.lesson_embedding
FOR EACH ROW EXECUTE FUNCTION retrieval.validate_lesson_embedding();

CREATE FUNCTION retrieval.embedding_configuration(model_id text)
RETURNS TABLE(
    provider text,
    provider_model text,
    provider_digest text,
    dimensions integer,
    preprocessing text
)
LANGUAGE sql STABLE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
    SELECT model.provider,model.provider_model,model.provider_digest,
           model.dimensions,model.preprocessing_version
    FROM retrieval.embedding_model model
    WHERE model.id=$1
$function$;

CREATE FUNCTION retrieval.embedding_pending(model_id text,result_limit integer)
RETURNS TABLE(
    edition_id uuid,
    revision integer,
    title text,
    body text,
    input_hash text
)
LANGUAGE sql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
    WITH selected_model AS MATERIALIZED (
        SELECT model.id
        FROM retrieval.embedding_model model
        WHERE model.id=$1 AND $2 BETWEEN 1 AND 100
    ), eligible AS MATERIALIZED (
        SELECT lesson.edition_id,lesson.revision,lesson.title,lesson.body,
               retrieval.lesson_embedding_input_hash(lesson.title,lesson.body) AS input_hash,
               lesson.program_id,lesson.curriculum_version,lesson.lesson_id,lesson.locale
        FROM selected_model model
        CROSS JOIN content.published_lesson lesson
    )
    SELECT candidate.edition_id,candidate.revision,candidate.title,candidate.body,
           candidate.input_hash
    FROM eligible candidate
    WHERE NOT EXISTS (
        SELECT FROM retrieval.lesson_embedding stored
        WHERE stored.model_id=$1 AND stored.edition_id=candidate.edition_id
          AND stored.revision=candidate.revision AND stored.input_hash=candidate.input_hash
    ) AND NOT EXISTS (
        SELECT FROM retrieval.lesson_embedding_retry retry
        WHERE retry.model_id=$1 AND retry.edition_id=candidate.edition_id
          AND retry.revision=candidate.revision AND retry.input_hash=candidate.input_hash
          AND retry.next_attempt_at>pg_catalog.clock_timestamp()
    )
    ORDER BY candidate.program_id,candidate.curriculum_version,
             candidate.lesson_id,candidate.locale,candidate.edition_id
    LIMIT greatest(0,least(coalesce($2,0),100))
$function$;

CREATE FUNCTION retrieval.store_lesson_embedding(
    model_id text,edition uuid,revision integer,input_hash text,embedding public.vector
)
RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE inserted integer;
BEGIN
    IF model_id IS NULL OR length(model_id) NOT BETWEEN 1 AND 128
       OR edition IS NULL OR revision IS NULL OR revision<=0
       OR input_hash IS NULL OR input_hash !~ '^[0-9a-f]{64}$'
       OR embedding IS NULL THEN
        RETURN false;
    END IF;
    PERFORM pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended(
        $1||$2::text||$3::text||$4,20
    ));
    INSERT INTO retrieval.lesson_embedding(model_id,edition_id,revision,input_hash,embedding)
    SELECT model.id,lesson.edition_id,lesson.revision,$4,$5
    FROM retrieval.embedding_model model
    JOIN content.published_lesson lesson ON lesson.edition_id=$2
    WHERE model.id=$1 AND lesson.revision=$3
      AND retrieval.lesson_embedding_input_hash(lesson.title,lesson.body)=$4
      AND public.vector_dims($5)=model.dimensions
      AND pg_catalog.abs(public.vector_norm($5)-1.0)<=0.000001
    ON CONFLICT DO NOTHING;
    GET DIAGNOSTICS inserted=ROW_COUNT;
    IF inserted=1 THEN
        DELETE FROM retrieval.lesson_embedding_retry retry
        WHERE retry.model_id=$1 AND retry.edition_id=$2
          AND retry.revision=$3 AND retry.input_hash=$4;
        RETURN true;
    END IF;
    IF EXISTS (
        SELECT FROM retrieval.lesson_embedding stored
        JOIN retrieval.embedding_model model ON model.id=stored.model_id
        JOIN content.published_lesson lesson ON lesson.edition_id=stored.edition_id
        WHERE stored.model_id=$1 AND stored.edition_id=$2
          AND stored.revision=$3 AND stored.input_hash=$4
          AND stored.embedding::pg_catalog.text=$5::pg_catalog.text
          AND lesson.revision=$3
          AND retrieval.lesson_embedding_input_hash(lesson.title,lesson.body)=$4
          AND public.vector_dims($5)=model.dimensions
          AND pg_catalog.abs(public.vector_norm($5)-1.0)<=0.000001
    ) THEN
        DELETE FROM retrieval.lesson_embedding_retry retry
        WHERE retry.model_id=$1 AND retry.edition_id=$2
          AND retry.revision=$3 AND retry.input_hash=$4;
        RETURN true;
    END IF;
    RETURN false;
END
$function$;

CREATE FUNCTION retrieval.defer_lesson_embedding(
    model_id text,edition uuid,revision integer,input_hash text
)
RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE deferred integer;
BEGIN
    IF model_id IS NULL OR length(model_id) NOT BETWEEN 1 AND 128
       OR edition IS NULL OR revision IS NULL OR revision<=0
       OR input_hash IS NULL OR input_hash !~ '^[0-9a-f]{64}$' THEN
        RETURN false;
    END IF;
    PERFORM pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended(
        $1||$2::text||$3::text||$4,20
    ));
    INSERT INTO retrieval.lesson_embedding_retry(
        model_id,edition_id,revision,input_hash,failure_count,deferred_at,next_attempt_at
    )
    SELECT model.id,lesson.edition_id,lesson.revision,$4,1,
           pg_catalog.clock_timestamp(),
           pg_catalog.clock_timestamp()+pg_catalog.make_interval(mins=>1)
    FROM retrieval.embedding_model model
    JOIN content.published_lesson lesson ON lesson.edition_id=$2
    WHERE model.id=$1 AND lesson.revision=$3
      AND retrieval.lesson_embedding_input_hash(lesson.title,lesson.body)=$4
      AND NOT EXISTS (
          SELECT FROM retrieval.lesson_embedding stored
          WHERE stored.model_id=model.id AND stored.edition_id=lesson.edition_id
            AND stored.revision=lesson.revision AND stored.input_hash=$4
      )
    ON CONFLICT ON CONSTRAINT lesson_embedding_retry_pkey DO UPDATE
       SET failure_count=least(8,retrieval.lesson_embedding_retry.failure_count+1),
           deferred_at=pg_catalog.clock_timestamp(),
           next_attempt_at=pg_catalog.clock_timestamp()+pg_catalog.make_interval(
               mins=>least(
                   60,
                   1 << least(retrieval.lesson_embedding_retry.failure_count,6)
               )
           );
    GET DIAGNOSTICS deferred=ROW_COUNT;
    RETURN deferred=1;
END
$function$;

CREATE FUNCTION retrieval.vector_candidates(
    model_id text,
    embedding public.vector,
    language text,
    program_filter text,
    curriculum_filter text,
    result_limit integer
)
RETURNS TABLE(kind text,source_id uuid,revision integer,distance double precision)
LANGUAGE sql STABLE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
    WITH selected_model AS MATERIALIZED (
        SELECT model.id,model.dimensions
        FROM retrieval.embedding_model model
        WHERE model.id=$1 AND $2 IS NOT NULL
          AND public.vector_dims($2)=model.dimensions
          AND pg_catalog.abs(public.vector_norm($2)-1.0)<=0.000001
          AND $3 IN ('en-US','pt-BR') AND $6 BETWEEN 1 AND 50
    ), eligible AS MATERIALIZED (
        SELECT stored.edition_id,stored.revision,stored.embedding
        FROM selected_model model
        JOIN retrieval.lesson_embedding stored ON stored.model_id=model.id
        JOIN content.published_lesson lesson
          ON lesson.edition_id=stored.edition_id AND lesson.revision=stored.revision
        WHERE lesson.locale=$3
          AND ($4 IS NULL OR lesson.program_id=$4)
          AND ($5 IS NULL OR lesson.curriculum_version=$5)
          AND stored.input_hash=
              retrieval.lesson_embedding_input_hash(lesson.title,lesson.body)
          AND public.vector_dims(stored.embedding)=model.dimensions
    ), ranked AS (
        SELECT 'lesson'::text AS kind,candidate.edition_id AS source_id,
               candidate.revision,
               candidate.embedding OPERATOR(public.<=>) $2 AS distance
        FROM eligible candidate
    )
    SELECT ranked.kind,ranked.source_id,ranked.revision,ranked.distance
    FROM ranked
    ORDER BY ranked.distance,ranked.source_id
    LIMIT greatest(0,least(coalesce($6,0),50))
$function$;

REVOKE ALL ON retrieval.embedding_model,retrieval.lesson_embedding,
    retrieval.lesson_embedding_retry FROM PUBLIC;
REVOKE ALL ON FUNCTION retrieval.lesson_embedding_input_hash(text,text),
    retrieval.validate_lesson_embedding(),
    retrieval.embedding_configuration(text),
    retrieval.embedding_pending(text,integer),
    retrieval.store_lesson_embedding(text,uuid,integer,text,public.vector),
    retrieval.defer_lesson_embedding(text,uuid,integer,text),
    retrieval.vector_candidates(text,public.vector,text,text,text,integer)
FROM PUBLIC;

COMMIT;
