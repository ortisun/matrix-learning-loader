BEGIN;

-- Saved evidence contains identifiers and validation metadata only. Search
-- text and source bodies remain in their authoritative domains.
CREATE TABLE retrieval.evidence_set (
    tenant_id uuid NOT NULL,
    learner_id uuid NOT NULL,
    evidence_id uuid NOT NULL,
    locale text NOT NULL CHECK(locale IN ('en-US','pt-BR')),
    program_id text CHECK(program_id IS NULL OR program_id<>''),
    curriculum_version text CHECK(
        curriculum_version IS NULL OR curriculum_version<>''
    ),
    channels jsonb NOT NULL CHECK(pg_catalog.jsonb_typeof(channels)='object'),
    embedding_model_id text,
    embedding_model_digest text,
    embedding_model jsonb,
    ranking_policy jsonb NOT NULL CHECK(
        ranking_policy='{"method":"reciprocal_rank_fusion","constant":60}'::jsonb
    ),
    captured_count smallint NOT NULL CHECK(captured_count BETWEEN 0 AND 20),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY(tenant_id,learner_id,evidence_id),
    FOREIGN KEY(tenant_id,learner_id)
        REFERENCES identity.membership(tenant_id,user_id) ON DELETE CASCADE,
    CHECK(
        (embedding_model_id IS NULL AND embedding_model_digest IS NULL
         AND embedding_model IS NULL)
        OR
        (embedding_model_id IS NOT NULL
         AND embedding_model_digest ~ '^[0-9a-f]{64}$'
         AND pg_catalog.jsonb_typeof(embedding_model)='object')
    )
);

CREATE TABLE retrieval.evidence_item (
    tenant_id uuid NOT NULL,
    learner_id uuid NOT NULL,
    evidence_id uuid NOT NULL,
    final_rank smallint NOT NULL CHECK(final_rank BETWEEN 1 AND 20),
    kind text NOT NULL CHECK(kind IN ('lesson','note')),
    source_id uuid NOT NULL,
    source_revision integer NOT NULL CHECK(source_revision>0),
    note_id uuid REFERENCES workspace.note(note_id) ON DELETE CASCADE,
    content_hash text NOT NULL CHECK(content_hash ~ '^[0-9a-f]{64}$'),
    channel_ranks jsonb NOT NULL CHECK(
        pg_catalog.jsonb_typeof(channel_ranks)='array'
        AND pg_catalog.jsonb_array_length(channel_ranks) BETWEEN 1 AND 3
    ),
    graph_path jsonb,
    PRIMARY KEY(tenant_id,learner_id,evidence_id,final_rank),
    UNIQUE(tenant_id,learner_id,evidence_id,kind,source_id),
    FOREIGN KEY(tenant_id,learner_id,evidence_id)
        REFERENCES retrieval.evidence_set(tenant_id,learner_id,evidence_id)
        ON DELETE CASCADE,
    CHECK(
        (kind='note' AND note_id IS NOT NULL AND note_id=source_id)
        OR (kind='lesson' AND note_id IS NULL)
    ),
    CHECK(graph_path IS NULL OR pg_catalog.jsonb_typeof(graph_path)='object')
);
CREATE INDEX evidence_items_by_note ON retrieval.evidence_item(note_id)
WHERE note_id IS NOT NULL;

-- A tombstone reserves only the owner's opaque request ID. It makes delete
-- idempotent and prevents a late retry from recreating purged evidence.
CREATE TABLE retrieval.evidence_tombstone (
    tenant_id uuid NOT NULL,
    learner_id uuid NOT NULL,
    evidence_id uuid NOT NULL,
    PRIMARY KEY(tenant_id,learner_id,evidence_id),
    FOREIGN KEY(tenant_id,learner_id)
        REFERENCES identity.membership(tenant_id,user_id) ON DELETE CASCADE
);

-- Validate a bounded witness path against the current reviewed prerequisite
-- release. The anchor may be any approved edition in the destination scope.
CREATE FUNCTION retrieval.evidence_graph_path_valid(
    proposed_path jsonb,
    expected_program text,
    expected_curriculum text,
    expected_objective text,
    expected_destination uuid
)
RETURNS boolean
LANGUAGE plpgsql STABLE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    anchor_id uuid;
    anchor_objective text;
    route text[];
    route_count integer;
    expected_revision integer;
    release_digest text;
    position integer;
BEGIN
    IF proposed_path IS NULL OR expected_program IS NULL
       OR expected_curriculum IS NULL OR expected_objective IS NULL
       OR expected_destination IS NULL
       OR pg_catalog.jsonb_typeof(proposed_path) IS DISTINCT FROM 'object'
       OR (SELECT count(*) FROM pg_catalog.jsonb_object_keys(proposed_path))<>5
       OR pg_catalog.jsonb_typeof(proposed_path->'anchor_edition_id') IS DISTINCT FROM 'string'
       OR pg_catalog.jsonb_typeof(proposed_path->'program_id') IS DISTINCT FROM 'string'
       OR pg_catalog.jsonb_typeof(proposed_path->'curriculum_version') IS DISTINCT FROM 'string'
       OR pg_catalog.jsonb_typeof(proposed_path->'objectives') IS DISTINCT FROM 'array'
       OR NOT proposed_path ? 'prerequisite_release'
       OR proposed_path->>'program_id' IS DISTINCT FROM expected_program
       OR proposed_path->>'curriculum_version' IS DISTINCT FROM expected_curriculum
       OR pg_catalog.jsonb_array_length(proposed_path->'objectives') NOT BETWEEN 1 AND 4 THEN
        RETURN false;
    END IF;

    anchor_id := (proposed_path->>'anchor_edition_id')::uuid;
    IF anchor_id=expected_destination THEN RETURN false; END IF;

    SELECT pg_catalog.array_agg(value #>> '{}' ORDER BY ordinal),count(*)::integer
    INTO route,route_count
    FROM pg_catalog.jsonb_array_elements(proposed_path->'objectives')
         WITH ORDINALITY AS objective(value,ordinal)
    WHERE pg_catalog.jsonb_typeof(value)='string'
      AND length(btrim(value #>> '{}'))>0;
    IF route_count<>pg_catalog.jsonb_array_length(proposed_path->'objectives')
       OR (SELECT count(DISTINCT objective) FROM unnest(route) objective)<>route_count
       OR route[route_count] IS DISTINCT FROM expected_objective THEN
        RETURN false;
    END IF;

    SELECT approved.objective_id INTO anchor_objective
    FROM content.approved_edition approved
    WHERE approved.edition_id=anchor_id
      AND approved.program_id=expected_program
      AND approved.curriculum_version=expected_curriculum;
    IF NOT FOUND OR route[1] IS DISTINCT FROM anchor_objective THEN RETURN false; END IF;

    IF route_count=1 THEN
        RETURN proposed_path->'prerequisite_release'='null'::jsonb;
    END IF;
    IF pg_catalog.jsonb_typeof(proposed_path->'prerequisite_release') IS DISTINCT FROM 'object'
       OR (SELECT count(*) FROM pg_catalog.jsonb_object_keys(
               proposed_path->'prerequisite_release'))<>2
       OR pg_catalog.jsonb_typeof(
               proposed_path->'prerequisite_release'->'revision') IS DISTINCT FROM 'number'
       OR pg_catalog.jsonb_typeof(
               proposed_path->'prerequisite_release'->'material_digest') IS DISTINCT FROM 'string'
       OR proposed_path->'prerequisite_release'->>'revision' !~ '^[1-9][0-9]{0,9}$'
       OR proposed_path->'prerequisite_release'->>'material_digest' !~ '^[0-9a-f]{64}$' THEN
        RETURN false;
    END IF;
    IF (proposed_path->'prerequisite_release'->>'revision')::bigint>2147483647 THEN
        RETURN false;
    END IF;
    expected_revision := (proposed_path->'prerequisite_release'->>'revision')::integer;
    release_digest := proposed_path->'prerequisite_release'->>'material_digest';

    FOR position IN 1..route_count-1 LOOP
        IF NOT EXISTS (
            SELECT FROM curriculum.active_prerequisite_edges edge
            WHERE edge.program_id=expected_program
              AND edge.curriculum_version=expected_curriculum
              AND edge.objective_id=route[position]
              AND edge.prerequisite_id=route[position+1]
              AND edge.release_revision=expected_revision
              AND edge.material_digest=release_digest
        ) THEN
            RETURN false;
        END IF;
    END LOOP;
    RETURN true;
EXCEPTION WHEN data_exception THEN
    RETURN false;
END
$function$;

CREATE FUNCTION retrieval.read_evidence_set(session_token text,requested_id uuid)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    authority record;
    manifest jsonb;
    outcome text;
BEGIN
    SELECT * INTO STRICT authority
    FROM workspace.mistake_authority(session_token,false);
    IF authority.status='unauthenticated' THEN
        RETURN pg_catalog.jsonb_build_object('status','unauthenticated');
    ELSIF authority.status='restricted' THEN
        RETURN pg_catalog.jsonb_build_object('status','restricted');
    END IF;
    IF requested_id IS NULL THEN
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
        manifest := retrieval.current_evidence_set(
            authority.tenant_id,authority.learner_id,requested_id
        );
        outcome := CASE WHEN manifest IS NULL THEN 'stale' ELSE 'found' END;
    ELSE
        outcome := 'not_found';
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
        RETURN pg_catalog.jsonb_build_object('status','found','evidence',manifest);
    END IF;
    RETURN pg_catalog.jsonb_build_object('status',outcome);
END
$function$;

CREATE FUNCTION retrieval.delete_evidence_set(session_token text,requested_id uuid)
RETURNS text
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    authority record;
    removed integer;
    already_gone boolean;
BEGIN
    SELECT * INTO STRICT authority
    FROM workspace.mistake_authority(session_token,true);
    IF authority.status='unauthenticated' THEN RETURN 'unauthenticated';
    ELSIF authority.status='restricted' THEN RETURN 'restricted';
    END IF;
    IF requested_id IS NULL THEN RETURN 'invalid'; END IF;

    PERFORM pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended(
        pg_catalog.jsonb_build_array(
            authority.tenant_id,authority.learner_id,requested_id
        )::text,48
    ));
    BEGIN
        SELECT true INTO already_gone
        FROM retrieval.evidence_tombstone tombstone
        WHERE (tombstone.tenant_id,tombstone.learner_id,tombstone.evidence_id)=
              (authority.tenant_id,authority.learner_id,requested_id);
        IF NOT coalesce(already_gone,false) THEN
            DELETE FROM retrieval.evidence_set evidence
            WHERE (evidence.tenant_id,evidence.learner_id,evidence.evidence_id)=
                  (authority.tenant_id,authority.learner_id,requested_id);
            GET DIAGNOSTICS removed=ROW_COUNT;
            IF removed=1 THEN
                INSERT INTO retrieval.evidence_tombstone(
                    tenant_id,learner_id,evidence_id
                ) VALUES (
                    authority.tenant_id,authority.learner_id,requested_id
                );
            END IF;
        END IF;

        IF authority.expires_at<=clock_timestamp() OR NOT EXISTS (
            SELECT FROM identity.session active_session
            WHERE active_session.token_hash=public.digest(session_token,'sha256')
              AND active_session.tenant_id=authority.tenant_id
              AND active_session.user_id=authority.learner_id
              AND active_session.expires_at>clock_timestamp()
              AND active_session.revoked_at IS NULL
        ) THEN
            RAISE EXCEPTION 'session expired during delete' USING ERRCODE='P0049';
        END IF;
        IF coalesce(already_gone,false) OR removed=1 THEN RETURN 'deleted'; END IF;
        RETURN 'not_found';
    EXCEPTION WHEN SQLSTATE 'P0049' THEN
        RETURN 'unauthenticated';
    END;
END
$function$;

CREATE FUNCTION retrieval.save_evidence_set(
    session_token text,requested_id uuid,proposed jsonb
)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    authority record;
    existing boolean;
    manifest jsonb;
    proposed_channels jsonb;
    proposed_items jsonb;
    proposed_locale text;
    proposed_program text;
    proposed_curriculum text;
    model_id text;
    model_digest text;
    model_snapshot jsonb;
    item jsonb;
    stored_ranks jsonb;
    item_kind text;
    item_source uuid;
    item_revision integer;
    item_hash text;
    item_path jsonb;
    item_ordinal integer;
    source_program text;
    source_curriculum text;
    source_objective text;
BEGIN
    SELECT * INTO STRICT authority
    FROM workspace.mistake_authority(session_token,true);
    IF authority.status='unauthenticated' THEN
        RETURN pg_catalog.jsonb_build_object('status','unauthenticated');
    ELSIF authority.status='restricted' THEN
        RETURN pg_catalog.jsonb_build_object('status','restricted');
    END IF;
    IF requested_id IS NULL THEN
        RETURN pg_catalog.jsonb_build_object('status','invalid');
    END IF;

    PERFORM pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended(
        pg_catalog.jsonb_build_array(
            authority.tenant_id,authority.learner_id,requested_id
        )::text,48
    ));
    IF EXISTS (
        SELECT FROM retrieval.evidence_tombstone tombstone
        WHERE (tombstone.tenant_id,tombstone.learner_id,tombstone.evidence_id)=
              (authority.tenant_id,authority.learner_id,requested_id)
    ) THEN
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
        RETURN pg_catalog.jsonb_build_object('status','gone');
    END IF;

    SELECT true INTO existing
    FROM retrieval.evidence_set evidence
    WHERE (evidence.tenant_id,evidence.learner_id,evidence.evidence_id)=
          (authority.tenant_id,authority.learner_id,requested_id)
    FOR UPDATE;
    IF FOUND THEN
        manifest := retrieval.current_evidence_set(
            authority.tenant_id,authority.learner_id,requested_id
        );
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
        IF manifest IS NULL THEN
            RETURN pg_catalog.jsonb_build_object('status','stale');
        END IF;
        RETURN pg_catalog.jsonb_build_object('status','replayed','evidence',manifest);
    END IF;

    BEGIN
        IF proposed IS NULL
           OR pg_catalog.jsonb_typeof(proposed) IS DISTINCT FROM 'object'
           OR pg_catalog.pg_column_size(proposed)>262144
           OR (SELECT count(*) FROM pg_catalog.jsonb_object_keys(proposed))<>7
           OR NOT proposed ?& ARRAY[
               'locale','program','curriculum','channels',
               'embedding_model_id','embedding_model_digest','items'
           ]
           OR pg_catalog.jsonb_typeof(proposed->'locale') IS DISTINCT FROM 'string'
           OR pg_catalog.jsonb_typeof(proposed->'program') NOT IN ('null','string')
           OR pg_catalog.jsonb_typeof(proposed->'curriculum') NOT IN ('null','string')
           OR pg_catalog.jsonb_typeof(proposed->'channels') IS DISTINCT FROM 'object'
           OR pg_catalog.jsonb_typeof(proposed->'items') IS DISTINCT FROM 'array'
           OR (SELECT count(*) FROM pg_catalog.jsonb_object_keys(proposed->'channels'))<>3
           OR pg_catalog.jsonb_typeof(proposed->'channels'->'lexical') IS DISTINCT FROM 'boolean'
           OR pg_catalog.jsonb_typeof(proposed->'channels'->'graph') IS DISTINCT FROM 'boolean'
           OR pg_catalog.jsonb_typeof(proposed->'channels'->'semantic') IS DISTINCT FROM 'boolean'
           OR proposed->>'locale' NOT IN ('en-US','pt-BR')
           OR (pg_catalog.jsonb_typeof(proposed->'program')='string'
               AND length(proposed->>'program')=0)
           OR (pg_catalog.jsonb_typeof(proposed->'curriculum')='string'
               AND length(proposed->>'curriculum')=0)
           OR pg_catalog.jsonb_array_length(proposed->'items') NOT BETWEEN 0 AND 20
           OR NOT (
               (proposed->'channels'->>'lexical')::boolean
               OR (proposed->'channels'->>'graph')::boolean
               OR (proposed->'channels'->>'semantic')::boolean
           ) THEN
            RAISE EXCEPTION 'invalid evidence set' USING ERRCODE='P0048';
        END IF;
        proposed_channels := proposed->'channels';
        proposed_items := proposed->'items';
        proposed_locale := proposed->>'locale';
        proposed_program := proposed->>'program';
        proposed_curriculum := proposed->>'curriculum';

        IF (proposed_channels->>'semantic')::boolean THEN
            IF pg_catalog.jsonb_typeof(proposed->'embedding_model_id') IS DISTINCT FROM 'string'
               OR pg_catalog.jsonb_typeof(proposed->'embedding_model_digest') IS DISTINCT FROM 'string'
               OR length(proposed->>'embedding_model_id') NOT BETWEEN 1 AND 128
               OR proposed->>'embedding_model_digest' !~ '^[0-9a-f]{64}$' THEN
                RAISE EXCEPTION 'invalid evidence model' USING ERRCODE='P0048';
            END IF;
            model_id := proposed->>'embedding_model_id';
            model_digest := proposed->>'embedding_model_digest';
            SELECT pg_catalog.jsonb_build_object(
                'id',model.id,
                'provider',model.provider,
                'provider_model',model.provider_model,
                'provider_digest',model.provider_digest,
                'dimensions',model.dimensions,
                'modality',model.modality,
                'distance',model.distance,
                'normalization',model.normalization,
                'preprocessing_version',model.preprocessing_version
            ) INTO model_snapshot
            FROM retrieval.embedding_model model
            WHERE model.id=model_id AND model.provider_digest=model_digest;
            IF NOT FOUND THEN
                RAISE EXCEPTION 'stale evidence model' USING ERRCODE='P0050';
            END IF;
        ELSIF proposed->'embedding_model_id'<>'null'::jsonb
           OR proposed->'embedding_model_digest'<>'null'::jsonb THEN
            RAISE EXCEPTION 'invalid evidence model' USING ERRCODE='P0048';
        END IF;

        INSERT INTO retrieval.evidence_set(
            tenant_id,learner_id,evidence_id,locale,program_id,curriculum_version,
            channels,embedding_model_id,embedding_model_digest,embedding_model,
            ranking_policy,captured_count
        ) VALUES (
            authority.tenant_id,authority.learner_id,requested_id,proposed_locale,
            proposed_program,proposed_curriculum,proposed_channels,model_id,
            model_digest,model_snapshot,
            '{"method":"reciprocal_rank_fusion","constant":60}'::jsonb,
            pg_catalog.jsonb_array_length(proposed_items)
        );

        FOR item,item_ordinal IN
            SELECT value,ordinal::integer
            FROM pg_catalog.jsonb_array_elements(proposed_items)
                 WITH ORDINALITY AS candidate(value,ordinal)
        LOOP
            IF pg_catalog.jsonb_typeof(item) IS DISTINCT FROM 'object'
               OR (SELECT count(*) FROM pg_catalog.jsonb_object_keys(item))<>6
               OR pg_catalog.jsonb_typeof(item->'kind') IS DISTINCT FROM 'string'
               OR pg_catalog.jsonb_typeof(item->'source_id') IS DISTINCT FROM 'string'
               OR pg_catalog.jsonb_typeof(item->'revision') IS DISTINCT FROM 'number'
               OR pg_catalog.jsonb_typeof(item->'content_hash') IS DISTINCT FROM 'string'
               OR pg_catalog.jsonb_typeof(item->'channel_ranks') IS DISTINCT FROM 'array'
               OR item->>'kind' NOT IN ('lesson','note')
               OR item->>'revision' !~ '^[1-9][0-9]{0,9}$'
               OR (item->>'revision')::bigint>2147483647
               OR item->>'content_hash' !~ '^[0-9a-f]{64}$'
               OR pg_catalog.jsonb_array_length(item->'channel_ranks') NOT BETWEEN 1 AND 3 THEN
                RAISE EXCEPTION 'invalid evidence item' USING ERRCODE='P0048';
            END IF;
            item_kind := item->>'kind';
            item_source := (item->>'source_id')::uuid;
            item_revision := (item->>'revision')::integer;
            item_hash := item->>'content_hash';
            item_path := item->'graph_path';
            IF item_path IS NULL
               OR pg_catalog.jsonb_typeof(item_path) NOT IN ('null','object') THEN
                RAISE EXCEPTION 'invalid graph path' USING ERRCODE='P0048';
            END IF;
            IF item_path='null'::jsonb THEN item_path:=NULL; END IF;
            IF item_path IS NOT NULL THEN
                IF (SELECT count(*) FROM pg_catalog.jsonb_object_keys(item_path))<>5
                   OR NOT item_path ?& ARRAY[
                       'anchor_edition_id','program_id','curriculum_version',
                       'objectives','prerequisite_release'
                   ]
                   OR pg_catalog.jsonb_typeof(item_path->'anchor_edition_id')<>'string'
                   OR pg_catalog.jsonb_typeof(item_path->'program_id')<>'string'
                   OR pg_catalog.jsonb_typeof(item_path->'curriculum_version')<>'string'
                   OR pg_catalog.jsonb_typeof(item_path->'objectives')<>'array'
                   OR length(item_path->>'program_id')=0
                   OR length(item_path->>'curriculum_version')=0
                   OR pg_catalog.jsonb_array_length(item_path->'objectives') NOT BETWEEN 1 AND 4
                   OR EXISTS (
                       SELECT FROM pg_catalog.jsonb_array_elements(item_path->'objectives') objective
                       WHERE pg_catalog.jsonb_typeof(objective)<>'string'
                          OR length(btrim(objective #>> '{}'))=0
                   ) THEN
                    RAISE EXCEPTION 'invalid graph path' USING ERRCODE='P0048';
                END IF;
                PERFORM (item_path->>'anchor_edition_id')::uuid;
                IF pg_catalog.jsonb_array_length(item_path->'objectives')=1 THEN
                    IF item_path->'prerequisite_release'<>'null'::jsonb THEN
                        RAISE EXCEPTION 'invalid graph release' USING ERRCODE='P0048';
                    END IF;
                ELSIF pg_catalog.jsonb_typeof(item_path->'prerequisite_release')<>'object'
                   OR (SELECT count(*) FROM pg_catalog.jsonb_object_keys(
                           item_path->'prerequisite_release'))<>2
                   OR pg_catalog.jsonb_typeof(
                           item_path->'prerequisite_release'->'revision')<>'number'
                   OR pg_catalog.jsonb_typeof(
                           item_path->'prerequisite_release'->'material_digest')<>'string'
                   OR item_path->'prerequisite_release'->>'revision' !~ '^[1-9][0-9]{0,9}$'
                   OR (item_path->'prerequisite_release'->>'revision')::bigint>2147483647
                   OR item_path->'prerequisite_release'->>'material_digest' !~ '^[0-9a-f]{64}$' THEN
                    RAISE EXCEPTION 'invalid graph release' USING ERRCODE='P0048';
                END IF;
            END IF;

            IF EXISTS (
                SELECT FROM pg_catalog.jsonb_array_elements(item->'channel_ranks') rank
                WHERE pg_catalog.jsonb_typeof(rank) IS DISTINCT FROM 'object'
                   OR (SELECT count(*) FROM pg_catalog.jsonb_object_keys(rank))<>2
                   OR pg_catalog.jsonb_typeof(rank->'channel') IS DISTINCT FROM 'string'
                   OR pg_catalog.jsonb_typeof(rank->'rank') IS DISTINCT FROM 'number'
                   OR rank->>'channel' NOT IN ('lexical','graph','semantic')
                   OR rank->>'rank' !~ '^[1-9][0-9]?$'
                   OR (rank->>'rank')::integer>50
                   OR NOT (proposed_channels->>(rank->>'channel'))::boolean
            ) OR (
                SELECT count(DISTINCT rank->>'channel')
                FROM pg_catalog.jsonb_array_elements(item->'channel_ranks') rank
            )<>pg_catalog.jsonb_array_length(item->'channel_ranks') THEN
                RAISE EXCEPTION 'invalid channel ranks' USING ERRCODE='P0048';
            END IF;

            stored_ranks := item->'channel_ranks';

            IF item_kind='note' THEN
                IF EXISTS (
                    SELECT FROM pg_catalog.jsonb_array_elements(stored_ranks) rank
                    WHERE rank->>'channel'<>'lexical'
                ) OR item_path IS NOT NULL THEN
                    RAISE EXCEPTION 'notes are lexical evidence' USING ERRCODE='P0048';
                END IF;
                PERFORM 1 FROM workspace.note note
                WHERE note.note_id=item_source
                  AND note.tenant_id=authority.tenant_id
                  AND note.author_id=authority.learner_id
                  AND note.revision=item_revision
                FOR SHARE;
                IF NOT FOUND THEN
                    RAISE EXCEPTION 'stale note source' USING ERRCODE='P0050';
                END IF;
            ELSIF (EXISTS (
                SELECT FROM pg_catalog.jsonb_array_elements(stored_ranks) rank
                WHERE rank->>'channel'='graph'
            )) IS DISTINCT FROM (item_path IS NOT NULL) THEN
                RAISE EXCEPTION 'graph evidence is incomplete' USING ERRCODE='P0048';
            END IF;

            SELECT source.program_id,source.curriculum_version,source.objective_id
            INTO source_program,source_curriculum,source_objective
            FROM retrieval.authorized_source source
            WHERE source.kind=item_kind
              AND source.source_id=item_source
              AND source.revision=item_revision
              AND source.locale=proposed_locale
              AND (proposed_program IS NULL OR source.program_id=proposed_program)
              AND (proposed_curriculum IS NULL
                   OR source.curriculum_version=proposed_curriculum)
              AND retrieval.lesson_embedding_input_hash(source.title,source.body)=item_hash;
            IF NOT FOUND THEN
                RAISE EXCEPTION 'stale source evidence' USING ERRCODE='P0050';
            END IF;
            IF item_path IS NOT NULL AND (
                retrieval.evidence_graph_path_valid(
                    item_path,source_program,source_curriculum,
                    source_objective,item_source
                ) IS DISTINCT FROM TRUE
            ) THEN
                RAISE EXCEPTION 'stale graph evidence' USING ERRCODE='P0050';
            END IF;

            INSERT INTO retrieval.evidence_item(
                tenant_id,learner_id,evidence_id,final_rank,kind,source_id,
                source_revision,note_id,content_hash,channel_ranks,graph_path
            ) VALUES (
                authority.tenant_id,authority.learner_id,requested_id,item_ordinal,
                item_kind,item_source,item_revision,
                CASE WHEN item_kind='note' THEN item_source ELSE NULL END,
                item_hash,stored_ranks,item_path
            );
        END LOOP;

        IF EXISTS (
            SELECT rank->>'channel',rank->>'rank'
            FROM retrieval.evidence_item stored_item
            CROSS JOIN LATERAL pg_catalog.jsonb_array_elements(
                stored_item.channel_ranks
            ) rank
            WHERE (stored_item.tenant_id,stored_item.learner_id,stored_item.evidence_id)=
                  (authority.tenant_id,authority.learner_id,requested_id)
            GROUP BY rank->>'channel',rank->>'rank'
            HAVING count(*)>1
        ) THEN
            RAISE EXCEPTION 'duplicate channel rank' USING ERRCODE='P0048';
        END IF;

        manifest := retrieval.current_evidence_set(
            authority.tenant_id,authority.learner_id,requested_id
        );
        IF manifest IS NULL THEN
            RAISE EXCEPTION 'stale during capture' USING ERRCODE='P0050';
        END IF;
        IF authority.expires_at<=clock_timestamp() OR NOT EXISTS (
            SELECT FROM identity.session active_session
            WHERE active_session.token_hash=public.digest(session_token,'sha256')
              AND active_session.tenant_id=authority.tenant_id
              AND active_session.user_id=authority.learner_id
              AND active_session.expires_at>clock_timestamp()
              AND active_session.revoked_at IS NULL
        ) THEN
            RAISE EXCEPTION 'session expired during capture' USING ERRCODE='P0049';
        END IF;
        RETURN pg_catalog.jsonb_build_object('status','created','evidence',manifest);
    EXCEPTION
        WHEN SQLSTATE 'P0050' THEN
            RETURN pg_catalog.jsonb_build_object('status','stale');
        WHEN SQLSTATE 'P0048' OR unique_violation OR foreign_key_violation
             OR check_violation OR data_exception THEN
            RETURN pg_catalog.jsonb_build_object('status','invalid');
        WHEN SQLSTATE 'P0049' THEN
            RETURN pg_catalog.jsonb_build_object('status','unauthenticated');
    END;
END
$function$;

-- Return NULL unless every captured item still resolves to current authorized
-- material. Note ownership is repeated explicitly because this definer may be
-- owned by a role that bypasses note RLS.
CREATE FUNCTION retrieval.current_evidence_set(
    owner_tenant uuid,owner_learner uuid,requested_id uuid
)
RETURNS jsonb
LANGUAGE plpgsql STABLE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
    stored retrieval.evidence_set%ROWTYPE;
    item_count integer;
    items jsonb;
BEGIN
    SELECT evidence.* INTO stored
    FROM retrieval.evidence_set evidence
    WHERE evidence.tenant_id=owner_tenant
      AND evidence.learner_id=owner_learner
      AND evidence.evidence_id=requested_id;
    IF NOT FOUND THEN RETURN NULL; END IF;

    SELECT count(*)::integer INTO item_count
    FROM retrieval.evidence_item item
    WHERE (item.tenant_id,item.learner_id,item.evidence_id)=
          (owner_tenant,owner_learner,requested_id);
    IF item_count<>stored.captured_count THEN RETURN NULL; END IF;

    IF EXISTS (
        SELECT FROM retrieval.evidence_item item
        LEFT JOIN retrieval.authorized_source source
          ON source.kind=item.kind
         AND source.source_id=item.source_id
         AND source.revision=item.source_revision
         AND source.locale=stored.locale
         AND (stored.program_id IS NULL OR source.program_id=stored.program_id)
         AND (stored.curriculum_version IS NULL
              OR source.curriculum_version=stored.curriculum_version)
         AND retrieval.lesson_embedding_input_hash(source.title,source.body)=item.content_hash
        WHERE (item.tenant_id,item.learner_id,item.evidence_id)=
              (owner_tenant,owner_learner,requested_id)
          AND (
              source.source_id IS NULL
              OR (item.kind='note' AND NOT EXISTS (
                  SELECT FROM workspace.note note
                  WHERE note.note_id=item.note_id
                    AND note.note_id=item.source_id
                    AND note.tenant_id=owner_tenant
                    AND note.author_id=owner_learner
                    AND note.revision=item.source_revision
              ))
              OR ((EXISTS (
                    SELECT FROM pg_catalog.jsonb_array_elements(item.channel_ranks) rank
                    WHERE rank->>'channel'='graph'
                  )) IS DISTINCT FROM (item.graph_path IS NOT NULL))
              OR (item.kind='note' AND item.graph_path IS NOT NULL)
              OR (item.graph_path IS NOT NULL AND retrieval.evidence_graph_path_valid(
                  item.graph_path,source.program_id,source.curriculum_version,
                  source.objective_id,item.source_id
              ) IS DISTINCT FROM TRUE)
          )
    ) THEN
        RETURN NULL;
    END IF;

    SELECT pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
        'rank',item.final_rank,
        'kind',item.kind,
        'source_id',item.source_id,
        'revision',item.source_revision,
        'content_hash',item.content_hash,
        'channel_ranks',item.channel_ranks,
        'graph_path',item.graph_path
    ) ORDER BY item.final_rank)
    INTO items
    FROM retrieval.evidence_item item
    WHERE (item.tenant_id,item.learner_id,item.evidence_id)=
          (owner_tenant,owner_learner,requested_id);

    RETURN pg_catalog.jsonb_build_object(
        'id',stored.evidence_id,
        'locale',stored.locale,
        'program',stored.program_id,
        'curriculum',stored.curriculum_version,
        'channels',stored.channels,
        'embedding_model',stored.embedding_model,
        'ranking_policy',stored.ranking_policy,
        'created_at',stored.created_at,
        'items',coalesce(items,'[]'::jsonb)
    );
END
$function$;

REVOKE ALL ON retrieval.evidence_set,retrieval.evidence_item,
    retrieval.evidence_tombstone FROM PUBLIC;
REVOKE ALL ON FUNCTION
    retrieval.evidence_graph_path_valid(jsonb,text,text,text,uuid),
    retrieval.current_evidence_set(uuid,uuid,uuid),
    retrieval.save_evidence_set(text,uuid,jsonb),
    retrieval.read_evidence_set(text,uuid),
    retrieval.delete_evidence_set(text,uuid)
FROM PUBLIC;

COMMIT;
