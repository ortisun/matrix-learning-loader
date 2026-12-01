BEGIN;

-- A prerequisite revision is one complete immutable graph document. Keeping the
-- document whole makes review bind to exactly the material the author saw and
-- prevents a mix of reviewed and unreviewed edges from becoming publishable.
CREATE FUNCTION curriculum.prerequisite_set_digest(
    study_program text,study_version text,set_revision integer,objectives jsonb
)
RETURNS text
LANGUAGE sql IMMUTABLE STRICT SECURITY INVOKER
SET search_path=pg_catalog,pg_temp
AS $function$
    SELECT pg_catalog.encode(
        public.digest(
            pg_catalog.convert_to(pg_catalog.jsonb_build_object(
                'program',study_program,
                'version',study_version,
                'revision',set_revision,
                'objectives',objectives
            )::text,'UTF8'),
            'sha256'
        ),
        'hex'
    )
$function$;

CREATE FUNCTION curriculum.canonical_prerequisite_document(document jsonb)
RETURNS jsonb
LANGUAGE sql IMMUTABLE STRICT SECURITY INVOKER
SET search_path=pg_catalog,pg_temp
AS $function$
    SELECT COALESCE(
        pg_catalog.jsonb_agg(
            pg_catalog.jsonb_build_object(
                'objective_id',normalized.objective_id,
                'requires',normalized.requirements
            )
            ORDER BY normalized.objective_id COLLATE "C"
        ),
        '[]'::jsonb
    )
    FROM (
        SELECT node->>'objective_id' AS objective_id,
               COALESCE((
                   SELECT pg_catalog.jsonb_agg(
                       pg_catalog.jsonb_build_object(
                           'objective_id',requirement->>'objective_id',
                           'source',requirement->>'source',
                           'rationale',requirement->>'rationale'
                       )
                       ORDER BY requirement->>'objective_id' COLLATE "C",
                                requirement->>'source' COLLATE "C",
                                requirement->>'rationale' COLLATE "C"
                   )
                   FROM pg_catalog.jsonb_array_elements(node->'requires') requirement
               ),'[]'::jsonb) AS requirements
        FROM pg_catalog.jsonb_array_elements(document) node
    ) normalized
$function$;

-- This validator is used by the scoped command and by the table trigger. The
-- recursive closure deliberately uses UNION, not UNION ALL, so even a dense
-- but bounded graph cannot multiply the same reachability pair indefinitely.
CREATE FUNCTION curriculum.prerequisite_document_valid(
    study_program text,study_version text,document jsonb
)
RETURNS boolean
LANGUAGE plpgsql STABLE SECURITY INVOKER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    node jsonb;
    required_edge jsonb;
    known_count integer;
    known_distinct integer;
    edge_count integer := 0;
BEGIN
    IF study_program IS NULL OR study_program=''
       OR study_version IS NULL OR length(study_version) NOT BETWEEN 1 AND 4096
       OR document IS NULL
       OR pg_catalog.jsonb_typeof(document) IS DISTINCT FROM 'array'
       OR pg_catalog.pg_column_size(document)>1048576 THEN
        RETURN false;
    END IF;
    IF pg_catalog.jsonb_array_length(document) NOT BETWEEN 1 AND 512 THEN
        RETURN false;
    END IF;

    SELECT count(*)::integer,count(DISTINCT objective.objective_id)::integer
    INTO known_count,known_distinct
    FROM curriculum.objective objective
    WHERE objective.program_id=study_program AND objective.version=study_version;
    IF known_count=0 OR known_count<>known_distinct THEN
        RETURN false;
    END IF;

    IF EXISTS (
        SELECT FROM pg_catalog.jsonb_array_elements(document) candidate
        GROUP BY candidate->>'objective_id'
        HAVING count(*)>1
    ) THEN
        RETURN false;
    END IF;

    FOR node IN SELECT value FROM pg_catalog.jsonb_array_elements(document) LOOP
        IF pg_catalog.jsonb_typeof(node) IS DISTINCT FROM 'object'
        THEN
            RETURN false;
        END IF;
        IF (SELECT count(*) FROM pg_catalog.jsonb_object_keys(node))<>2
           OR pg_catalog.jsonb_typeof(node->'objective_id') IS DISTINCT FROM 'string'
           OR pg_catalog.jsonb_typeof(node->'requires') IS DISTINCT FROM 'array' THEN
            RETURN false;
        END IF;
        IF length(btrim(node->>'objective_id'))=0
           OR pg_catalog.jsonb_array_length(node->'requires')>512
           OR NOT EXISTS (
               SELECT FROM curriculum.objective objective
               WHERE objective.program_id=study_program
                 AND objective.version=study_version
                 AND objective.objective_id=node->>'objective_id'
           ) THEN
            RETURN false;
        END IF;

        edge_count := edge_count+pg_catalog.jsonb_array_length(node->'requires');
        IF edge_count>4096 THEN RETURN false; END IF;

        FOR required_edge IN
            SELECT value FROM pg_catalog.jsonb_array_elements(node->'requires')
        LOOP
            IF pg_catalog.jsonb_typeof(required_edge) IS DISTINCT FROM 'object'
            THEN
                RETURN false;
            END IF;
            IF (SELECT count(*) FROM pg_catalog.jsonb_object_keys(required_edge))<>3
               OR pg_catalog.jsonb_typeof(required_edge->'objective_id') IS DISTINCT FROM 'string'
               OR pg_catalog.jsonb_typeof(required_edge->'source') IS DISTINCT FROM 'string'
               OR pg_catalog.jsonb_typeof(required_edge->'rationale') IS DISTINCT FROM 'string' THEN
                RETURN false;
            END IF;
            IF length(btrim(required_edge->>'objective_id'))=0
               OR length(required_edge->>'source') NOT BETWEEN 9 AND 2048
               OR required_edge->>'source' !~ E'^https://(\\[[0-9A-Fa-f:.]+\\]|[^/@:\\\\[:space:]]+)(:[0-9]{1,5})?([/?#][^\\\\[:space:]]*)?$'
               OR required_edge->>'source' ~ '[[:cntrl:]]'
               OR length(required_edge->>'rationale') NOT BETWEEN 1 AND 2000
               OR length(btrim(required_edge->>'rationale',E' \t\n\r'))=0
               OR pg_catalog.translate(required_edge->>'rationale',E'\n\r\t','') ~ '[[:cntrl:]]'
               OR NOT EXISTS (
                   SELECT FROM curriculum.objective objective
                   WHERE objective.program_id=study_program
                     AND objective.version=study_version
                     AND objective.objective_id=required_edge->>'objective_id'
               ) THEN
                RETURN false;
            END IF;
        END LOOP;
    END LOOP;

    IF EXISTS (
        SELECT
        FROM pg_catalog.jsonb_array_elements(document) owner
        CROSS JOIN LATERAL pg_catalog.jsonb_array_elements(owner->'requires') requirement
        GROUP BY owner->>'objective_id',requirement->>'objective_id'
        HAVING count(*)>1
    ) THEN
        RETURN false;
    END IF;

    IF EXISTS (
        WITH RECURSIVE edge(objective_id,prerequisite_id) AS (
            SELECT owner->>'objective_id',requirement->>'objective_id'
            FROM pg_catalog.jsonb_array_elements(document) owner
            CROSS JOIN LATERAL pg_catalog.jsonb_array_elements(owner->'requires') requirement
        ),
        closure(origin_id,prerequisite_id) AS (
            SELECT edge.objective_id,edge.prerequisite_id FROM edge
            UNION
            SELECT closure.origin_id,edge.prerequisite_id
            FROM closure JOIN edge ON edge.objective_id=closure.prerequisite_id
        )
        SELECT FROM closure WHERE origin_id=prerequisite_id
    ) THEN
        RETURN false;
    END IF;

    RETURN true;
EXCEPTION WHEN data_exception THEN
    -- Malformed JSON or a legacy malformed inventory must be a bounded invalid
    -- result at the command boundary, never an uncaught parser exception.
    RETURN false;
END
$function$;

CREATE TABLE curriculum.prerequisite_set (
    program_id text NOT NULL,
    curriculum_version text NOT NULL,
    revision integer NOT NULL CHECK(revision>0),
    objectives jsonb NOT NULL CHECK(
        CASE WHEN pg_catalog.jsonb_typeof(objectives)='array'
             THEN pg_catalog.jsonb_array_length(objectives) BETWEEN 1 AND 512
                  AND pg_catalog.pg_column_size(objectives)<=1048576
             ELSE false END
    ),
    material_digest text GENERATED ALWAYS AS (
        curriculum.prerequisite_set_digest(
            program_id,curriculum_version,revision,objectives
        )
    ) STORED,
    author_tenant_id uuid NOT NULL,
    author_user_id uuid NOT NULL,
    authored_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY(program_id,curriculum_version,revision),
    UNIQUE(program_id,curriculum_version,revision,material_digest),
    FOREIGN KEY(program_id,curriculum_version)
        REFERENCES curriculum.inventory(program_id,version)
);

CREATE TABLE curriculum.prerequisite_approval (
    program_id text NOT NULL,
    curriculum_version text NOT NULL,
    revision integer NOT NULL,
    material_digest text NOT NULL CHECK(material_digest ~ '^[0-9a-f]{64}$'),
    reviewer_tenant_id uuid NOT NULL,
    reviewer_user_id uuid NOT NULL,
    rationale text NOT NULL CHECK(
        length(rationale) BETWEEN 1 AND 2000
        AND length(btrim(rationale,E' \t\n\r'))>0
        AND pg_catalog.translate(rationale,E'\n\r\t','') !~ '[[:cntrl:]]'
    ),
    approved_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY(program_id,curriculum_version,revision),
    FOREIGN KEY(program_id,curriculum_version,revision,material_digest)
        REFERENCES curriculum.prerequisite_set(
            program_id,curriculum_version,revision,material_digest
        )
);

CREATE FUNCTION curriculum.enforce_prerequisite_set()
RETURNS trigger
LANGUAGE plpgsql SECURITY INVOKER
SET search_path=pg_catalog,pg_temp
AS $function$
BEGIN
    IF NOT curriculum.prerequisite_document_valid(
        NEW.program_id,NEW.curriculum_version,NEW.objectives
    ) THEN
        RAISE EXCEPTION 'invalid prerequisite set'
            USING ERRCODE='23514',CONSTRAINT='prerequisite_set_document';
    END IF;
    IF NEW.objectives IS DISTINCT FROM curriculum.canonical_prerequisite_document(NEW.objectives) THEN
        RAISE EXCEPTION 'invalid prerequisite set'
            USING ERRCODE='23514',CONSTRAINT='prerequisite_set_document';
    END IF;
    RETURN NEW;
END
$function$;

CREATE TRIGGER prerequisite_set_document
BEFORE INSERT ON curriculum.prerequisite_set
FOR EACH ROW EXECUTE FUNCTION curriculum.enforce_prerequisite_set();

CREATE FUNCTION curriculum.reject_prerequisite_mutation()
RETURNS trigger
LANGUAGE plpgsql SECURITY INVOKER
SET search_path=pg_catalog,pg_temp
AS $function$
BEGIN
    RAISE EXCEPTION 'prerequisite records are immutable' USING ERRCODE='55000';
END
$function$;

CREATE TRIGGER immutable_prerequisite_set
BEFORE UPDATE OR DELETE ON curriculum.prerequisite_set
FOR EACH ROW EXECUTE FUNCTION curriculum.reject_prerequisite_mutation();
CREATE TRIGGER immutable_prerequisite_approval
BEFORE UPDATE OR DELETE ON curriculum.prerequisite_approval
FOR EACH ROW EXECUTE FUNCTION curriculum.reject_prerequisite_mutation();

CREATE FUNCTION curriculum.author_store_prerequisites(
    session_token text,program_uuid uuid,study_version text,
    set_revision integer,document jsonb
)
RETURNS text
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    authority record;
    program_code text;
    canonical_document jsonb;
    existing curriculum.prerequisite_set%ROWTYPE;
    latest_revision integer;
    outcome text;
    authorization_failure text := 'unauthenticated';
BEGIN
    SELECT * INTO STRICT authority
    FROM identity.lock_platform_catalog_manager(session_token,true);
    IF authority.status<>'authorized' THEN RETURN authority.status; END IF;

    IF program_uuid IS NULL OR study_version IS NULL
       OR length(study_version) NOT BETWEEN 1 AND 4096
       OR set_revision IS NULL OR set_revision<=0
       OR document IS NULL
       OR pg_catalog.jsonb_typeof(document) IS DISTINCT FROM 'array'
       OR pg_catalog.pg_column_size(document)>1048576 THEN
        RETURN 'invalid';
    END IF;

    SELECT program.program_id INTO program_code
    FROM catalog.program program WHERE program.public_id=program_uuid;
    IF NOT FOUND THEN RETURN 'not_found'; END IF;

    BEGIN
        PERFORM pg_catalog.pg_advisory_xact_lock(
            pg_catalog.hashtextextended(
                pg_catalog.jsonb_build_array(program_code,study_version)::text,43
            )
        );
        PERFORM FROM catalog.program program
        WHERE program.program_id=program_code AND program.public_id=program_uuid
        FOR KEY SHARE;
        IF NOT FOUND THEN outcome := 'not_found'; END IF;
        IF outcome IS NULL THEN
            PERFORM FROM curriculum.inventory inventory
            WHERE inventory.program_id=program_code AND inventory.version=study_version
            FOR SHARE;
            IF NOT FOUND THEN outcome := 'not_found'; END IF;
        END IF;
        IF outcome IS NULL AND NOT curriculum.prerequisite_document_valid(
            program_code,study_version,document
        ) THEN
            outcome := 'invalid';
        END IF;
        IF outcome IS NULL THEN
            canonical_document := curriculum.canonical_prerequisite_document(document);
            SELECT stored.* INTO existing
            FROM curriculum.prerequisite_set stored
            WHERE stored.program_id=program_code
              AND stored.curriculum_version=study_version
              AND stored.revision=set_revision;
            IF FOUND THEN
                outcome := CASE WHEN existing.objectives=canonical_document
                                THEN 'replayed' ELSE 'conflict' END;
            ELSE
                SELECT max(stored.revision) INTO latest_revision
                FROM curriculum.prerequisite_set stored
                WHERE stored.program_id=program_code
                  AND stored.curriculum_version=study_version;
                IF latest_revision IS NOT NULL AND set_revision<latest_revision THEN
                    outcome := 'conflict';
                ELSE
                    INSERT INTO curriculum.prerequisite_set(
                        program_id,curriculum_version,revision,objectives,
                        author_tenant_id,author_user_id
                    ) VALUES (
                        program_code,study_version,set_revision,canonical_document,
                        authority.actor_tenant_id,authority.actor_user_id
                    );
                    outcome := 'created';
                END IF;
            END IF;
        END IF;

        IF authority.expires_at<=clock_timestamp() OR NOT EXISTS (
            SELECT FROM identity.session active_session
            WHERE active_session.token_hash=public.digest(session_token,'sha256')
              AND active_session.tenant_id=authority.actor_tenant_id
              AND active_session.user_id=authority.actor_user_id
              AND active_session.expires_at>clock_timestamp()
              AND active_session.revoked_at IS NULL
        ) THEN
            RAISE EXCEPTION 'prerequisite author session expired' USING ERRCODE='P0043';
        END IF;
        IF NOT EXISTS (
            SELECT FROM identity.platform_catalog_manager manager
            WHERE manager.tenant_id=authority.actor_tenant_id
              AND manager.user_id=authority.actor_user_id
        ) THEN
            authorization_failure := 'forbidden';
            RAISE EXCEPTION 'prerequisite author authority revoked' USING ERRCODE='P0043';
        END IF;
    EXCEPTION
        WHEN SQLSTATE 'P0043' THEN RETURN authorization_failure;
        WHEN unique_violation THEN RETURN 'conflict';
        WHEN check_violation OR foreign_key_violation THEN RETURN 'invalid';
    END;
    RETURN outcome;
END
$function$;

CREATE FUNCTION curriculum.reviewer_prerequisites(
    session_token text,program_uuid uuid,study_version text,set_revision integer
)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    authority record;
    program_code text;
    selected curriculum.prerequisite_set%ROWTYPE;
    approved boolean;
    can_approve boolean;
BEGIN
    SELECT * INTO STRICT authority
    FROM identity.lock_platform_content_reviewer(session_token,false);
    IF authority.status<>'authorized' THEN
        RETURN pg_catalog.jsonb_build_object('status',authority.status);
    END IF;
    IF program_uuid IS NULL OR study_version IS NULL
       OR length(study_version) NOT BETWEEN 1 AND 4096
       OR set_revision IS NULL OR set_revision<=0 THEN
        RETURN pg_catalog.jsonb_build_object('status','invalid');
    END IF;
    SELECT program.program_id INTO program_code
    FROM catalog.program program WHERE program.public_id=program_uuid;
    IF NOT FOUND THEN RETURN pg_catalog.jsonb_build_object('status','not_found'); END IF;

    PERFORM pg_catalog.pg_advisory_xact_lock_shared(
        pg_catalog.hashtextextended(
            pg_catalog.jsonb_build_array(program_code,study_version)::text,43
        )
    );
    SELECT stored.* INTO selected
    FROM curriculum.prerequisite_set stored
    WHERE stored.program_id=program_code
      AND stored.curriculum_version=study_version
      AND stored.revision=set_revision
    FOR SHARE;
    IF NOT FOUND THEN
        IF authority.expires_at<=clock_timestamp() THEN
            RETURN pg_catalog.jsonb_build_object('status','unauthenticated');
        END IF;
        RETURN pg_catalog.jsonb_build_object('status','not_found');
    END IF;

    approved := EXISTS (
        SELECT FROM curriculum.prerequisite_approval approval
        WHERE approval.program_id=selected.program_id
          AND approval.curriculum_version=selected.curriculum_version
          AND approval.revision=selected.revision
    );
    can_approve := NOT approved
        AND selected.author_user_id<>authority.actor_user_id
        AND NOT EXISTS (
            SELECT FROM curriculum.prerequisite_approval approval
            WHERE approval.program_id=selected.program_id
              AND approval.curriculum_version=selected.curriculum_version
              AND approval.revision>selected.revision
        );

    IF authority.expires_at<=clock_timestamp() THEN
        RETURN pg_catalog.jsonb_build_object('status','unauthenticated');
    END IF;
    RETURN pg_catalog.jsonb_build_object(
        'status','found',
        'objectives',selected.objectives,
        'digest',selected.material_digest,
        'approved',approved,
        'can_approve',can_approve
    );
END
$function$;

CREATE FUNCTION curriculum.approve_prerequisites(
    session_token text,program_uuid uuid,study_version text,set_revision integer,
    expected_digest text,review_rationale text
)
RETURNS text
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    authority record;
    program_code text;
    selected curriculum.prerequisite_set%ROWTYPE;
    existing curriculum.prerequisite_approval%ROWTYPE;
    normalized_rationale text;
    outcome text;
    authorization_failure text := 'unauthenticated';
BEGIN
    SELECT * INTO STRICT authority
    FROM identity.lock_platform_content_reviewer(session_token,true);
    IF authority.status<>'authorized' THEN RETURN authority.status; END IF;
    normalized_rationale := btrim(review_rationale,E' \t\n\r');
    IF program_uuid IS NULL OR study_version IS NULL
       OR length(study_version) NOT BETWEEN 1 AND 4096
       OR set_revision IS NULL OR set_revision<=0
       OR expected_digest IS NULL OR expected_digest !~ '^[0-9a-f]{64}$'
       OR normalized_rationale IS NULL
       OR length(normalized_rationale) NOT BETWEEN 1 AND 2000
       OR pg_catalog.translate(normalized_rationale,E'\n\r\t','') ~ '[[:cntrl:]]' THEN
        RETURN 'invalid';
    END IF;
    SELECT program.program_id INTO program_code
    FROM catalog.program program WHERE program.public_id=program_uuid;
    IF NOT FOUND THEN RETURN 'not_found'; END IF;

    BEGIN
        PERFORM pg_catalog.pg_advisory_xact_lock(
            pg_catalog.hashtextextended(
                pg_catalog.jsonb_build_array(program_code,study_version)::text,43
            )
        );
        SELECT stored.* INTO selected
        FROM curriculum.prerequisite_set stored
        WHERE stored.program_id=program_code
          AND stored.curriculum_version=study_version
          AND stored.revision=set_revision
        FOR SHARE;
        IF NOT FOUND THEN
            outcome := 'not_found';
        ELSIF selected.material_digest<>expected_digest THEN
            outcome := 'conflict';
        ELSIF selected.author_user_id=authority.actor_user_id THEN
            outcome := 'forbidden';
        ELSE
            SELECT approval.* INTO existing
            FROM curriculum.prerequisite_approval approval
            WHERE approval.program_id=program_code
              AND approval.curriculum_version=study_version
              AND approval.revision=set_revision;
            IF FOUND THEN
                IF existing.material_digest=expected_digest
                   AND existing.rationale=normalized_rationale
                   AND existing.reviewer_tenant_id=authority.actor_tenant_id
                   AND existing.reviewer_user_id=authority.actor_user_id THEN
                    outcome := 'replayed';
                ELSE
                    outcome := 'conflict';
                END IF;
            ELSIF EXISTS (
                SELECT FROM curriculum.prerequisite_approval approval
                WHERE approval.program_id=program_code
                  AND approval.curriculum_version=study_version
                  AND approval.revision>set_revision
            ) THEN
                outcome := 'conflict';
            ELSE
                INSERT INTO curriculum.prerequisite_approval(
                    program_id,curriculum_version,revision,material_digest,
                    reviewer_tenant_id,reviewer_user_id,rationale
                ) VALUES (
                    program_code,study_version,set_revision,expected_digest,
                    authority.actor_tenant_id,authority.actor_user_id,normalized_rationale
                );
                outcome := 'created';
            END IF;
        END IF;

        IF authority.expires_at<=clock_timestamp() OR NOT EXISTS (
            SELECT FROM identity.session active_session
            WHERE active_session.token_hash=public.digest(session_token,'sha256')
              AND active_session.tenant_id=authority.actor_tenant_id
              AND active_session.user_id=authority.actor_user_id
              AND active_session.expires_at>clock_timestamp()
              AND active_session.revoked_at IS NULL
        ) THEN
            RAISE EXCEPTION 'prerequisite reviewer session expired' USING ERRCODE='P0044';
        END IF;
        IF NOT EXISTS (
            SELECT FROM identity.platform_content_reviewer reviewer
            WHERE reviewer.tenant_id=authority.actor_tenant_id
              AND reviewer.user_id=authority.actor_user_id
        ) THEN
            authorization_failure := 'forbidden';
            RAISE EXCEPTION 'prerequisite reviewer authority revoked' USING ERRCODE='P0044';
        END IF;
    EXCEPTION
        WHEN SQLSTATE 'P0044' THEN RETURN authorization_failure;
        WHEN unique_violation THEN RETURN 'conflict';
        WHEN check_violation OR foreign_key_violation THEN RETURN 'invalid';
    END;
    RETURN outcome;
END
$function$;

-- This is the only prerequisite projection intended for learner consumers. It
-- emits edges from one highest approved revision and never returns private
-- source or rationale text. Unlisted programs have no published graph.
CREATE FUNCTION curriculum.published_prerequisites(
    study_program text,study_version text
)
RETURNS TABLE(objective_id text,prerequisite_id text)
LANGUAGE sql STABLE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
    WITH selected AS (
        SELECT stored.objectives
        FROM catalog.program program
        JOIN curriculum.prerequisite_set stored
          ON stored.program_id=program.program_id
        JOIN curriculum.prerequisite_approval approval
          ON approval.program_id=stored.program_id
         AND approval.curriculum_version=stored.curriculum_version
         AND approval.revision=stored.revision
         AND approval.material_digest=stored.material_digest
        WHERE program.program_id=study_program
          AND program.listed
          AND stored.curriculum_version=study_version
        ORDER BY stored.revision DESC
        LIMIT 1
    )
    SELECT owner->>'objective_id',requirement->>'objective_id'
    FROM selected
    CROSS JOIN LATERAL pg_catalog.jsonb_array_elements(selected.objectives) owner
    CROSS JOIN LATERAL pg_catalog.jsonb_array_elements(owner->'requires') requirement
    ORDER BY owner->>'objective_id' COLLATE "C",
             requirement->>'objective_id' COLLATE "C"
$function$;

REVOKE ALL ON curriculum.prerequisite_set,
    curriculum.prerequisite_approval FROM PUBLIC;
REVOKE ALL ON FUNCTION
    curriculum.prerequisite_set_digest(text,text,integer,jsonb),
    curriculum.canonical_prerequisite_document(jsonb),
    curriculum.prerequisite_document_valid(text,text,jsonb),
    curriculum.enforce_prerequisite_set(),
    curriculum.reject_prerequisite_mutation(),
    curriculum.author_store_prerequisites(text,uuid,text,integer,jsonb),
    curriculum.reviewer_prerequisites(text,uuid,text,integer),
    curriculum.approve_prerequisites(text,uuid,text,integer,text,text),
    curriculum.published_prerequisites(text,text)
FROM PUBLIC;

COMMIT;
