CREATE SCHEMA assessment;

CREATE FUNCTION assessment.valid_single_choice_options(candidate jsonb)
RETURNS boolean LANGUAGE sql IMMUTABLE PARALLEL SAFE SET search_path=pg_catalog AS $$
    SELECT CASE
        WHEN jsonb_typeof(candidate) IS DISTINCT FROM 'array' THEN false
        WHEN jsonb_array_length(candidate) NOT BETWEEN 2 AND 6 THEN false
        ELSE NOT EXISTS (
            SELECT FROM jsonb_array_elements(candidate) AS entry(option)
            WHERE CASE
                WHEN jsonb_typeof(option) IS DISTINCT FROM 'object' THEN true
                ELSE (SELECT count(*) FROM jsonb_object_keys(option))<>2
                  OR jsonb_typeof(option->'id') IS DISTINCT FROM 'string'
                  OR jsonb_typeof(option->'text') IS DISTINCT FROM 'string'
                  OR option->>'id' !~ '^[A-Za-z0-9][A-Za-z0-9._:-]{0,127}$'
                  OR length(btrim(option->>'text')) NOT BETWEEN 1 AND 8192
                  OR option->>'text'<>btrim(option->>'text')
            END
        ) AND (SELECT count(DISTINCT option->>'id') FROM jsonb_array_elements(candidate) AS entry(option))
                  =jsonb_array_length(candidate)
    END
$$;

CREATE FUNCTION assessment.valid_authoritative_references(candidate text[])
RETURNS boolean LANGUAGE sql IMMUTABLE PARALLEL SAFE SET search_path=pg_catalog AS $$
    SELECT coalesce(cardinality(candidate) BETWEEN 1 AND 32,false)
       AND NOT EXISTS (SELECT FROM unnest(candidate) AS reference(value)
                       WHERE value IS NULL OR length(btrim(value)) NOT BETWEEN 1 AND 2048
                          OR value<>btrim(value))
$$;

CREATE TABLE assessment.item_version (
    program_id text NOT NULL,
    curriculum_version text NOT NULL,
    objective_id text NOT NULL,
    item_id text NOT NULL CHECK(item_id ~ '^[A-Za-z0-9][A-Za-z0-9._:-]{0,127}$'),
    revision integer NOT NULL CHECK(revision>0),
    locale text NOT NULL CHECK(locale IN ('en-US','pt-BR')),
    stem text NOT NULL CHECK(length(btrim(stem)) BETWEEN 1 AND 16384 AND stem=btrim(stem)),
    options jsonb NOT NULL CHECK(assessment.valid_single_choice_options(options)),
    policy text NOT NULL CHECK(policy='single-choice-exact/1'),
    authoritative_references text[] NOT NULL CHECK(assessment.valid_authoritative_references(authoritative_references)),
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY(program_id,curriculum_version,objective_id,item_id,revision,locale),
    FOREIGN KEY(program_id,curriculum_version) REFERENCES curriculum.inventory
);

CREATE FUNCTION assessment.check_item_objective() RETURNS trigger
LANGUAGE plpgsql SET search_path=pg_catalog AS $$
BEGIN
    IF NOT EXISTS (SELECT FROM curriculum.objective o WHERE o.program_id=NEW.program_id
                   AND o.version=NEW.curriculum_version AND o.objective_id=NEW.objective_id) THEN
        RAISE EXCEPTION 'unknown assessment objective'
            USING ERRCODE='23503',CONSTRAINT='item_version_objective';
    END IF;
    RETURN NEW;
END
$$;
CREATE TRIGGER item_version_objective BEFORE INSERT ON assessment.item_version
FOR EACH ROW EXECUTE FUNCTION assessment.check_item_objective();

CREATE TABLE assessment.item_key (
    program_id text NOT NULL,curriculum_version text NOT NULL,objective_id text NOT NULL,
    item_id text NOT NULL,revision integer NOT NULL,locale text NOT NULL,
    correct_option_id text NOT NULL CHECK(correct_option_id ~ '^[A-Za-z0-9][A-Za-z0-9._:-]{0,127}$'),
    correct_feedback text NOT NULL CHECK(length(btrim(correct_feedback)) BETWEEN 1 AND 16384 AND correct_feedback=btrim(correct_feedback)),
    incorrect_feedback text NOT NULL CHECK(length(btrim(incorrect_feedback)) BETWEEN 1 AND 16384 AND incorrect_feedback=btrim(incorrect_feedback)),
    PRIMARY KEY(program_id,curriculum_version,objective_id,item_id,revision,locale),
    FOREIGN KEY(program_id,curriculum_version,objective_id,item_id,revision,locale) REFERENCES assessment.item_version
);

CREATE FUNCTION assessment.check_item_key() RETURNS trigger
LANGUAGE plpgsql SET search_path=pg_catalog AS $$
BEGIN
    IF NOT EXISTS (
        SELECT FROM assessment.item_version i
        CROSS JOIN LATERAL jsonb_array_elements(i.options) AS entry(option)
        WHERE i.program_id=NEW.program_id AND i.curriculum_version=NEW.curriculum_version
          AND i.objective_id=NEW.objective_id AND i.item_id=NEW.item_id
          AND i.revision=NEW.revision AND i.locale=NEW.locale AND option->>'id'=NEW.correct_option_id
    ) THEN
        RAISE EXCEPTION 'assessment key does not match an option'
            USING ERRCODE='23514',CONSTRAINT='item_key_option';
    END IF;
    RETURN NEW;
END
$$;
CREATE TRIGGER item_key_option BEFORE INSERT ON assessment.item_key
FOR EACH ROW EXECUTE FUNCTION assessment.check_item_key();

CREATE TABLE assessment.approval (
    program_id text NOT NULL,curriculum_version text NOT NULL,objective_id text NOT NULL,
    item_id text NOT NULL,revision integer NOT NULL,locale text NOT NULL,
    reviewer text NOT NULL DEFAULT session_user,approved_at timestamptz NOT NULL DEFAULT now(),
    rationale text NOT NULL CHECK(length(btrim(rationale)) BETWEEN 1 AND 8192),
    PRIMARY KEY(program_id,curriculum_version,objective_id,item_id,revision,locale),
    FOREIGN KEY(program_id,curriculum_version,objective_id,item_id,revision,locale) REFERENCES assessment.item_key
);

CREATE TABLE assessment.attempt (
    id uuid PRIMARY KEY,tenant_id uuid NOT NULL,learner_id uuid NOT NULL,
    edition_id uuid NOT NULL REFERENCES content.lesson(edition_id),
    program_id text NOT NULL,curriculum_version text NOT NULL,objective_id text NOT NULL,
    item_id text NOT NULL,revision integer NOT NULL,locale text NOT NULL,
    started_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY(tenant_id,learner_id) REFERENCES identity.membership ON DELETE CASCADE,
    FOREIGN KEY(program_id,curriculum_version,objective_id,item_id,revision,locale) REFERENCES assessment.approval
);
CREATE INDEX theoretical_attempt_owner ON assessment.attempt(tenant_id,learner_id,started_at);
ALTER TABLE assessment.attempt ENABLE ROW LEVEL SECURITY;
ALTER TABLE assessment.attempt FORCE ROW LEVEL SECURITY;
CREATE POLICY own_theoretical_attempt ON assessment.attempt USING (
    tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid
    AND learner_id=nullif(current_setting('learning.user',true),'')::uuid
);

CREATE TABLE assessment.response (
    attempt_id uuid PRIMARY KEY REFERENCES assessment.attempt(id) ON DELETE CASCADE,
    answer jsonb NOT NULL CHECK(octet_length(answer::text) BETWEEN 2 AND 65536),
    result jsonb NOT NULL CHECK(octet_length(result::text) BETWEEN 2 AND 65536),
    responded_at timestamptz NOT NULL DEFAULT now()
);
ALTER TABLE assessment.response ENABLE ROW LEVEL SECURITY;
ALTER TABLE assessment.response FORCE ROW LEVEL SECURITY;
CREATE POLICY own_theoretical_response ON assessment.response USING (
    EXISTS (SELECT FROM assessment.attempt a WHERE a.id=response.attempt_id)
);

CREATE VIEW assessment.approved_prompt WITH (security_barrier=true) AS
SELECT DISTINCT ON (i.program_id,i.curriculum_version,i.objective_id,i.item_id,i.locale)
       i.program_id,i.curriculum_version,i.objective_id,i.item_id,i.revision,i.locale,
       i.stem,i.options,i.policy,i.authoritative_references,a.approved_at
FROM assessment.item_version i JOIN assessment.approval a
USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
ORDER BY i.program_id,i.curriculum_version,i.objective_id,i.item_id,i.locale,i.revision DESC;
CREATE VIEW assessment.my_prompt WITH (security_barrier=true) AS
SELECT a.id AS attempt_id,a.edition_id,a.started_at,
       i.program_id,i.curriculum_version,i.objective_id,i.item_id,i.revision,i.locale,
       i.stem,i.options,i.policy,i.authoritative_references
FROM assessment.attempt a JOIN assessment.item_version i
USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
WHERE a.tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid
  AND a.learner_id=nullif(current_setting('learning.user',true),'')::uuid;
CREATE VIEW assessment.my_result WITH (security_barrier=true) AS
SELECT a.id AS attempt_id,a.edition_id,a.started_at,
       i.program_id,i.curriculum_version,i.objective_id,i.item_id,i.revision,i.locale,
       i.stem,i.options,i.policy,i.authoritative_references,r.answer,r.result,r.responded_at
FROM assessment.attempt a JOIN assessment.item_version i
USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
JOIN assessment.response r ON r.attempt_id=a.id
WHERE a.tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid
  AND a.learner_id=nullif(current_setting('learning.user',true),'')::uuid;

CREATE FUNCTION assessment.start_attempt(request_id uuid,requested_edition uuid,requested_item text,requested_revision integer)
RETURNS uuid LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog AS $$
DECLARE
    tenant uuid := nullif(current_setting('learning.tenant',true),'')::uuid;
    learner uuid := nullif(current_setting('learning.user',true),'')::uuid;
    existing assessment.attempt%ROWTYPE;
    selected record;
BEGIN
    IF tenant IS NULL OR learner IS NULL OR request_id IS NULL OR requested_edition IS NULL
       OR requested_item IS NULL OR requested_revision IS NULL THEN
        RAISE EXCEPTION 'invalid assessment attempt request' USING ERRCODE='22023';
    END IF;
    PERFORM pg_advisory_xact_lock(hashtextextended(request_id::text,20));
    SELECT * INTO existing FROM assessment.attempt a WHERE a.id=request_id FOR UPDATE;
    IF FOUND THEN
        IF existing.tenant_id=tenant AND existing.learner_id=learner
           AND existing.edition_id=requested_edition AND existing.item_id=requested_item
           AND existing.revision=requested_revision THEN RETURN existing.id; END IF;
        RAISE EXCEPTION 'assessment request id reused for different inputs' USING ERRCODE='23505';
    END IF;
    SELECT e.program_id,e.curriculum_version,e.objective_id,e.locale INTO selected
    FROM content.approved_edition e JOIN assessment.approval a
      ON a.program_id=e.program_id AND a.curriculum_version=e.curriculum_version
     AND a.objective_id=e.objective_id AND a.locale=e.locale
     AND a.item_id=requested_item AND a.revision=requested_revision
    WHERE e.edition_id=requested_edition
      AND NOT EXISTS (
          SELECT FROM assessment.approval newer
          WHERE newer.program_id=a.program_id AND newer.curriculum_version=a.curriculum_version
            AND newer.objective_id=a.objective_id AND newer.item_id=a.item_id
            AND newer.locale=a.locale AND newer.revision>a.revision
      );
    IF NOT FOUND THEN RETURN NULL; END IF;
    INSERT INTO assessment.attempt(id,tenant_id,learner_id,edition_id,program_id,curriculum_version,objective_id,item_id,revision,locale)
    VALUES(request_id,tenant,learner,requested_edition,selected.program_id,selected.curriculum_version,
           selected.objective_id,requested_item,requested_revision,selected.locale);
    RETURN request_id;
END
$$;

CREATE FUNCTION assessment.lock_grading_inputs(requested_attempt uuid)
RETURNS TABLE(attempt_id uuid,prompt_id text,prompt_revision integer,stem text,options jsonb,policy text,
              correct_option_id text,correct_feedback text,incorrect_feedback text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog AS $$
DECLARE owned assessment.attempt%ROWTYPE;
BEGIN
    SELECT * INTO owned FROM assessment.attempt a WHERE a.id=requested_attempt
      AND a.tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid
      AND a.learner_id=nullif(current_setting('learning.user',true),'')::uuid FOR UPDATE;
    IF NOT FOUND OR EXISTS(SELECT FROM assessment.response r WHERE r.attempt_id=owned.id) THEN RETURN; END IF;
    RETURN QUERY SELECT owned.id,i.item_id,i.revision,i.stem,i.options,i.policy,
                        k.correct_option_id,k.correct_feedback,k.incorrect_feedback
    FROM assessment.item_version i JOIN assessment.item_key k
    USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
    WHERE i.program_id=owned.program_id AND i.curriculum_version=owned.curriculum_version
      AND i.objective_id=owned.objective_id AND i.item_id=owned.item_id
      AND i.revision=owned.revision AND i.locale=owned.locale;
END
$$;

CREATE FUNCTION assessment.record_response(requested_attempt uuid,submitted_answer jsonb,graded_result jsonb)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog AS $$
DECLARE owned uuid; prior assessment.response%ROWTYPE;
BEGIN
    IF submitted_answer IS NULL OR graded_result IS NULL
       OR octet_length(submitted_answer::text) NOT BETWEEN 2 AND 65536
       OR octet_length(graded_result::text) NOT BETWEEN 2 AND 65536 THEN RETURN false; END IF;
    SELECT a.id INTO owned FROM assessment.attempt a WHERE a.id=requested_attempt
      AND a.tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid
      AND a.learner_id=nullif(current_setting('learning.user',true),'')::uuid FOR UPDATE;
    IF NOT FOUND THEN RETURN false; END IF;
    SELECT * INTO prior FROM assessment.response r WHERE r.attempt_id=owned;
    IF FOUND THEN RETURN prior.answer=submitted_answer AND prior.result=graded_result; END IF;
    INSERT INTO assessment.response(attempt_id,answer,result) VALUES(owned,submitted_answer,graded_result);
    RETURN true;
END
$$;

REVOKE ALL ON SCHEMA assessment FROM PUBLIC;
REVOKE ALL ON assessment.item_version,assessment.item_key,assessment.approval,assessment.attempt,assessment.response FROM PUBLIC;
REVOKE ALL ON assessment.approved_prompt,assessment.my_prompt,assessment.my_result FROM PUBLIC;
REVOKE ALL ON FUNCTION assessment.valid_single_choice_options(jsonb),assessment.valid_authoritative_references(text[]),
    assessment.start_attempt(uuid,uuid,text,integer),assessment.lock_grading_inputs(uuid),
    assessment.record_response(uuid,jsonb,jsonb),assessment.check_item_objective(),assessment.check_item_key() FROM PUBLIC;
