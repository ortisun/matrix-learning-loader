CREATE SCHEMA content;
CREATE TABLE content.lesson (
    program_id text NOT NULL,
    curriculum_version text NOT NULL,
    objective_id text NOT NULL,
    lesson_id text NOT NULL,
    revision integer NOT NULL CHECK (revision > 0),
    locale text NOT NULL CHECK (locale IN ('en-US','pt-BR')),
    title text NOT NULL CHECK (btrim(title) <> ''),
    body text NOT NULL CHECK (btrim(body) <> ''),
    source_urls text[] NOT NULL CHECK (cardinality(source_urls) > 0),
    PRIMARY KEY (program_id, curriculum_version, lesson_id, locale, revision),
    FOREIGN KEY (program_id,curriculum_version) REFERENCES curriculum.inventory
);
CREATE FUNCTION content.check_objective() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog AS $$
BEGIN
    IF NOT EXISTS (
        SELECT FROM curriculum.objective o WHERE o.program_id=NEW.program_id
          AND o.version=NEW.curriculum_version AND o.objective_id=NEW.objective_id
    ) THEN RAISE EXCEPTION 'Unknown curriculum objective' USING ERRCODE='23503'; END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER check_objective BEFORE INSERT OR UPDATE ON content.lesson
FOR EACH ROW EXECUTE FUNCTION content.check_objective();

-- One explicit editorial decision per immutable lesson revision.
CREATE TABLE content.approval (
    program_id text NOT NULL,
    curriculum_version text NOT NULL,
    lesson_id text NOT NULL,
    locale text NOT NULL,
    revision integer NOT NULL,
    reviewer text NOT NULL DEFAULT session_user,
    approved_at timestamptz NOT NULL DEFAULT now(),
    rationale text NOT NULL CHECK (btrim(rationale) <> ''),
    PRIMARY KEY (program_id, curriculum_version, lesson_id, locale, revision),
    FOREIGN KEY (program_id,curriculum_version,lesson_id,locale,revision) REFERENCES content.lesson
);
CREATE VIEW content.published_lesson WITH (security_barrier=true) AS
SELECT DISTINCT ON (l.program_id,l.curriculum_version,l.lesson_id,l.locale) l.*
FROM content.lesson l
JOIN content.approval USING (program_id,curriculum_version,lesson_id,locale,revision)
JOIN catalog.program p USING (program_id)
WHERE p.listed
ORDER BY l.program_id,l.curriculum_version,l.lesson_id,l.locale,l.revision DESC;
