BEGIN;

LOAD 'age';
SET LOCAL search_path=pg_catalog,ag_catalog;
SELECT ag_catalog.create_graph('personal_knowledge');
SELECT ag_catalog.create_vlabel('personal_knowledge','PersonalNote');
SELECT ag_catalog.create_elabel('personal_knowledge','NOTE_LINK');

-- Raw AGE schemas are never an application interface.  Callers receive only
-- the focused, owner-scoped read function below.
REVOKE ALL ON SCHEMA personal_knowledge FROM PUBLIC;
REVOKE ALL ON ALL TABLES IN SCHEMA personal_knowledge FROM PUBLIC;
REVOKE ALL ON ALL SEQUENCES IN SCHEMA personal_knowledge FROM PUBLIC;

CREATE FUNCTION workspace.project_personal_note_link()
RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,ag_catalog,pg_temp AS $function$
DECLARE
    parameters ag_catalog.agtype;
BEGIN
    -- A canonical link is projected only when both exact endpoints are still
    -- public contextual editions.  The link table has already been written;
    -- no AGE lookup participates in authorization or canonical validation.
    IF NOT EXISTS (
        SELECT FROM workspace.personal_graph_note source
        JOIN workspace.personal_graph_note target
          ON target.note_id=NEW.target_note_id
         AND target.tenant_id=NEW.tenant_id
         AND target.author_id=NEW.author_id
        WHERE source.note_id=NEW.source_note_id
          AND source.tenant_id=NEW.tenant_id
          AND source.author_id=NEW.author_id
    ) THEN
        RETURN NEW;
    END IF;

    -- Rebuilds exclude all writers.  Ordinary writers can proceed for different
    -- owners, while an owner lock serializes AGE MERGE without being acquired
    -- until after the authoritative relational insert has succeeded.
    PERFORM pg_catalog.pg_advisory_xact_lock_shared(
        pg_catalog.hashtextextended('workspace.personal_knowledge.projection',57)
    );
    PERFORM pg_catalog.pg_advisory_xact_lock(
        pg_catalog.hashtextextended(
            NEW.tenant_id::pg_catalog.text||':'||NEW.author_id::pg_catalog.text,57
        )
    );
    LOAD 'age';

    parameters := pg_catalog.jsonb_build_object(
        'link_id',NEW.id::pg_catalog.text,
        'tenant_id',NEW.tenant_id::pg_catalog.text,
        'author_id',NEW.author_id::pg_catalog.text,
        'source_note_id',NEW.source_note_id::pg_catalog.text,
        'target_note_id',NEW.target_note_id::pg_catalog.text
    )::pg_catalog.text::ag_catalog.agtype;

    PERFORM * FROM ag_catalog.cypher('personal_knowledge',$cypher$
        MERGE (source:PersonalNote {
          note_id:$source_note_id,tenant_id:$tenant_id,author_id:$author_id
        })
        MERGE (target:PersonalNote {
          note_id:$target_note_id,tenant_id:$tenant_id,author_id:$author_id
        })
        MERGE (source)-[:NOTE_LINK {
          link_id:$link_id,tenant_id:$tenant_id,author_id:$author_id
        }]->(target)
    $cypher$,parameters) AS (ignored ag_catalog.agtype);

    RETURN NEW;
END
$function$;

CREATE FUNCTION workspace.remove_personal_note_link_projection()
RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,ag_catalog,pg_temp AS $function$
DECLARE
    parameters ag_catalog.agtype;
BEGIN
    PERFORM pg_catalog.pg_advisory_xact_lock_shared(
        pg_catalog.hashtextextended('workspace.personal_knowledge.projection',57)
    );
    PERFORM pg_catalog.pg_advisory_xact_lock(
        pg_catalog.hashtextextended(
            OLD.tenant_id::pg_catalog.text||':'||OLD.author_id::pg_catalog.text,57
        )
    );
    LOAD 'age';

    parameters := pg_catalog.jsonb_build_object(
        'link_id',OLD.id::pg_catalog.text,
        'tenant_id',OLD.tenant_id::pg_catalog.text,
        'author_id',OLD.author_id::pg_catalog.text
    )::pg_catalog.text::ag_catalog.agtype;

    -- Delete every duplicate projection of this exact canonical relationship.
    -- Endpoint cleanup is handled by note deletion or a deterministic rebuild.
    PERFORM * FROM ag_catalog.cypher('personal_knowledge',$cypher$
        MATCH ()-[edge:NOTE_LINK {
          link_id:$link_id,tenant_id:$tenant_id,author_id:$author_id
        }]->()
        DELETE edge
    $cypher$,parameters) AS (ignored ag_catalog.agtype);

    RETURN OLD;
END
$function$;

CREATE FUNCTION workspace.remove_personal_note_vertex_projection()
RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,ag_catalog,pg_temp AS $function$
DECLARE
    parameters ag_catalog.agtype;
BEGIN
    PERFORM pg_catalog.pg_advisory_xact_lock_shared(
        pg_catalog.hashtextextended('workspace.personal_knowledge.projection',57)
    );
    PERFORM pg_catalog.pg_advisory_xact_lock(
        pg_catalog.hashtextextended(
            OLD.tenant_id::pg_catalog.text||':'||OLD.author_id::pg_catalog.text,57
        )
    );
    LOAD 'age';

    parameters := pg_catalog.jsonb_build_object(
        'note_id',OLD.note_id::pg_catalog.text,
        'tenant_id',OLD.tenant_id::pg_catalog.text,
        'author_id',OLD.author_id::pg_catalog.text
    )::pg_catalog.text::ag_catalog.agtype;

    -- Scope every identity property so a malformed cross-owner projection
    -- cannot cause another learner's vertex to be detached.
    PERFORM * FROM ag_catalog.cypher('personal_knowledge',$cypher$
        MATCH (note:PersonalNote {
          note_id:$note_id,tenant_id:$tenant_id,author_id:$author_id
        })
        DETACH DELETE note
    $cypher$,parameters) AS (ignored ag_catalog.agtype);

    RETURN OLD;
END
$function$;

CREATE FUNCTION workspace.reject_personal_note_link_update()
RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
    -- Projection maintenance deliberately has only insert/delete semantics.
    -- Replacing a relationship is an explicit delete followed by an insert.
    RAISE EXCEPTION 'personal note links are immutable'
        USING ERRCODE='55000';
END
$function$;

CREATE TRIGGER reject_personal_note_link_update
BEFORE UPDATE ON workspace.note_link
FOR EACH ROW EXECUTE FUNCTION workspace.reject_personal_note_link_update();

CREATE TRIGGER project_personal_note_link_after_insert
AFTER INSERT ON workspace.note_link
FOR EACH ROW EXECUTE FUNCTION workspace.project_personal_note_link();

CREATE TRIGGER remove_personal_note_link_after_delete
AFTER DELETE ON workspace.note_link
FOR EACH ROW EXECUTE FUNCTION workspace.remove_personal_note_link_projection();

CREATE TRIGGER remove_personal_note_vertex_after_delete
AFTER DELETE ON workspace.note
FOR EACH ROW EXECUTE FUNCTION workspace.remove_personal_note_vertex_projection();

CREATE FUNCTION workspace.rebuild_personal_note_graph()
RETURNS TABLE(vertex_count bigint,relationship_count bigint)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,ag_catalog,pg_temp AS $function$
DECLARE
    owner record;
    link record;
    parameters ag_catalog.agtype;
    previous_tenant text := pg_catalog.current_setting('learning.tenant',true);
    previous_user text := pg_catalog.current_setting('learning.user',true);
BEGIN
    -- Only the migration owner can execute this function.  The exclusive lock
    -- gives a reproducible replacement while insert/delete triggers hold the
    -- shared form for the duration of their canonical transaction.
    PERFORM pg_catalog.pg_advisory_xact_lock(
        pg_catalog.hashtextextended('workspace.personal_knowledge.projection',57)
    );
    LOAD 'age';

    PERFORM * FROM ag_catalog.cypher('personal_knowledge',$cypher$
        MATCH (node) DETACH DELETE node
    $cypher$) AS (ignored ag_catalog.agtype);

    -- FORCE RLS also applies to a migration owner without BYPASSRLS. Walk each
    -- membership under its exact local scope instead of weakening the policy.
    FOR owner IN
        SELECT membership.tenant_id,membership.user_id
        FROM identity.membership membership
        ORDER BY membership.tenant_id,membership.user_id
    LOOP
        PERFORM pg_catalog.set_config('learning.tenant',owner.tenant_id::text,true),
                pg_catalog.set_config('learning.user',owner.user_id::text,true);
        FOR link IN
            SELECT relationship.id,relationship.tenant_id,relationship.author_id,
                   relationship.source_note_id,relationship.target_note_id
            FROM workspace.note_link relationship
            JOIN workspace.personal_graph_note source
              ON (source.note_id,source.tenant_id,source.author_id)=
                 (relationship.source_note_id,relationship.tenant_id,relationship.author_id)
            JOIN workspace.personal_graph_note target
              ON (target.note_id,target.tenant_id,target.author_id)=
                 (relationship.target_note_id,relationship.tenant_id,relationship.author_id)
            WHERE relationship.tenant_id=owner.tenant_id
              AND relationship.author_id=owner.user_id
            ORDER BY relationship.id
        LOOP
            parameters := pg_catalog.jsonb_build_object(
                'link_id',link.id::pg_catalog.text,
                'tenant_id',link.tenant_id::pg_catalog.text,
                'author_id',link.author_id::pg_catalog.text,
                'source_note_id',link.source_note_id::pg_catalog.text,
                'target_note_id',link.target_note_id::pg_catalog.text
            )::pg_catalog.text::ag_catalog.agtype;

            PERFORM * FROM ag_catalog.cypher('personal_knowledge',$cypher$
                MERGE (source:PersonalNote {
                  note_id:$source_note_id,tenant_id:$tenant_id,author_id:$author_id
                })
                MERGE (target:PersonalNote {
                  note_id:$target_note_id,tenant_id:$tenant_id,author_id:$author_id
                })
                MERGE (source)-[:NOTE_LINK {
                  link_id:$link_id,tenant_id:$tenant_id,author_id:$author_id
                }]->(target)
            $cypher$,parameters) AS (ignored ag_catalog.agtype);
        END LOOP;
    END LOOP;

    PERFORM pg_catalog.set_config('learning.tenant',coalesce(previous_tenant,''),true),
            pg_catalog.set_config('learning.user',coalesce(previous_user,''),true);

    RETURN QUERY
    SELECT (SELECT pg_catalog.count(*) FROM ONLY personal_knowledge."PersonalNote")::bigint,
           (SELECT pg_catalog.count(*) FROM ONLY personal_knowledge."NOTE_LINK")::bigint;
END
$function$;

CREATE FUNCTION workspace.read_personal_note_graph(
    session_token text,requested_focus uuid,after_link uuid,result_limit integer
)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,ag_catalog,pg_temp AS $function$
DECLARE
    authority record;
    focus workspace.personal_graph_note%ROWTYPE;
    candidate_ids uuid[];
    projected_ids uuid[];
    parameters ag_catalog.agtype;
    links jsonb := '[]'::jsonb;
    next_link uuid;
BEGIN
    SELECT * INTO STRICT authority
    FROM workspace.mistake_authority(session_token,false);
    IF authority.status='unauthenticated' THEN
        RETURN pg_catalog.jsonb_build_object('status','unauthenticated');
    ELSIF authority.status='restricted' THEN
        RETURN pg_catalog.jsonb_build_object('status','restricted');
    END IF;

    IF requested_focus IS NULL OR result_limit IS NULL
       OR result_limit NOT BETWEEN 1 AND 50 THEN
        RETURN pg_catalog.jsonb_build_object('status','invalid');
    END IF;

    -- Exact focus authorization and current canonical visibility are resolved
    -- before LOAD/cypher.  The caller's pre-existing RLS GUCs are irrelevant:
    -- mistake_authority replaced them with the verified session scope.
    SELECT note.* INTO focus
    FROM workspace.personal_graph_note note
    WHERE note.note_id=requested_focus
      AND note.tenant_id=authority.tenant_id
      AND note.author_id=authority.learner_id;
    IF NOT FOUND THEN
        RETURN pg_catalog.jsonb_build_object('status','not_found');
    END IF;

    -- Bound the AGE input to at most limit+1 exact canonical IDs.  AGE never
    -- chooses authorization candidates and graph-only IDs cannot enter here.
    SELECT pg_catalog.array_agg(candidate.id ORDER BY candidate.id)
    INTO candidate_ids
    FROM (
        SELECT relationship.id
        FROM workspace.note_link relationship
        JOIN workspace.personal_graph_note source
          ON (source.note_id,source.tenant_id,source.author_id)=
             (relationship.source_note_id,relationship.tenant_id,relationship.author_id)
        JOIN workspace.personal_graph_note target
          ON (target.note_id,target.tenant_id,target.author_id)=
             (relationship.target_note_id,relationship.tenant_id,relationship.author_id)
        WHERE relationship.tenant_id=authority.tenant_id
          AND relationship.author_id=authority.learner_id
          AND requested_focus IN (relationship.source_note_id,relationship.target_note_id)
          AND (after_link IS NULL OR relationship.id>after_link)
        ORDER BY relationship.id
        LIMIT result_limit+1
    ) candidate;

    IF coalesce(pg_catalog.cardinality(candidate_ids),0)>0 THEN
        -- The opaque UUID is only an ordering boundary. It need not remain a
        -- visible row, so saved pagination survives deletion or withdrawal.
        -- Derive the next boundary from canonical ordering even if a corrupt
        -- projection omits one of the admitted rows.
        IF pg_catalog.cardinality(candidate_ids)>result_limit THEN
            next_link:=candidate_ids[result_limit];
            projected_ids:=candidate_ids[1:result_limit];
        ELSE
            next_link:=NULL;
            projected_ids:=candidate_ids;
        END IF;
        parameters := pg_catalog.jsonb_build_object(
            'focus_note_id',requested_focus::pg_catalog.text,
            'tenant_id',authority.tenant_id::pg_catalog.text,
            'author_id',authority.learner_id::pg_catalog.text,
            'link_ids',projected_ids,
            'outgoing','outgoing',
            'incoming','incoming'
        )::pg_catalog.text::ag_catalog.agtype;
        LOAD 'age';

        WITH graph_rows AS (
            SELECT projected_link::pg_catalog.text AS link_id,
                   projected_direction::pg_catalog.text AS direction,
                   projected_neighbor::pg_catalog.text AS neighbor_id
            FROM ag_catalog.cypher('personal_knowledge',$cypher$
                MATCH (focus:PersonalNote)-[edge:NOTE_LINK]->(neighbor:PersonalNote)
                WHERE focus.note_id=$focus_note_id
                  AND focus.tenant_id=$tenant_id AND focus.author_id=$author_id
                  AND neighbor.tenant_id=$tenant_id AND neighbor.author_id=$author_id
                  AND edge.tenant_id=$tenant_id AND edge.author_id=$author_id
                  AND edge.link_id IN $link_ids
                RETURN edge.link_id,$outgoing,neighbor.note_id
                UNION ALL
                MATCH (neighbor:PersonalNote)-[edge:NOTE_LINK]->(focus:PersonalNote)
                WHERE focus.note_id=$focus_note_id
                  AND focus.tenant_id=$tenant_id AND focus.author_id=$author_id
                  AND neighbor.tenant_id=$tenant_id AND neighbor.author_id=$author_id
                  AND edge.tenant_id=$tenant_id AND edge.author_id=$author_id
                  AND edge.link_id IN $link_ids
                RETURN edge.link_id,$incoming,neighbor.note_id
            $cypher$,parameters) AS projected(
                projected_link ag_catalog.agtype,
                projected_direction ag_catalog.agtype,
                projected_neighbor ag_catalog.agtype
            )
        ), validated AS MATERIALIZED (
            SELECT DISTINCT ON (relationship.id)
                   relationship.id,relationship.kind,graph.direction,
                   neighbor.note_id,neighbor.title,neighbor.edition_id,neighbor.locale
            FROM graph_rows graph
            JOIN workspace.note_link relationship
              ON relationship.id::pg_catalog.text=graph.link_id
             AND relationship.tenant_id=authority.tenant_id
             AND relationship.author_id=authority.learner_id
            JOIN workspace.personal_graph_note source
              ON (source.note_id,source.tenant_id,source.author_id)=
                 (relationship.source_note_id,relationship.tenant_id,relationship.author_id)
            JOIN workspace.personal_graph_note target
              ON (target.note_id,target.tenant_id,target.author_id)=
                 (relationship.target_note_id,relationship.tenant_id,relationship.author_id)
            JOIN workspace.personal_graph_note neighbor
              ON neighbor.note_id::pg_catalog.text=graph.neighbor_id
             AND neighbor.tenant_id=authority.tenant_id
             AND neighbor.author_id=authority.learner_id
            WHERE (graph.direction='outgoing'
                   AND relationship.source_note_id=requested_focus
                   AND relationship.target_note_id=neighbor.note_id)
               OR (graph.direction='incoming'
                   AND relationship.target_note_id=requested_focus
                   AND relationship.source_note_id=neighbor.note_id)
            ORDER BY relationship.id,graph.direction
        )
        SELECT coalesce(pg_catalog.jsonb_agg(
                   pg_catalog.jsonb_build_object(
                       'id',page.id,
                       'kind',page.kind,
                       'direction',page.direction,
                       'note',pg_catalog.jsonb_build_object(
                           'id',page.note_id,
                           'title',page.title,
                           'edition_id',page.edition_id,
                           'locale',page.locale
                       )
                   ) ORDER BY page.id
               ),'[]'::jsonb)
        INTO links
        FROM validated page;
    END IF;

    -- AGE may be comparatively slow.  Suppress every hydrated field if the
    -- verified session expired or was revoked while graph work was in flight.
    IF authority.expires_at<=pg_catalog.clock_timestamp() OR NOT EXISTS (
        SELECT FROM identity.session active_session
        WHERE active_session.token_hash=public.digest(session_token,'sha256')
          AND active_session.tenant_id=authority.tenant_id
          AND active_session.user_id=authority.learner_id
          AND active_session.expires_at>pg_catalog.clock_timestamp()
          AND active_session.revoked_at IS NULL
    ) THEN
        RETURN pg_catalog.jsonb_build_object('status','unauthenticated');
    END IF;

    RETURN pg_catalog.jsonb_build_object(
        'status','found',
        'focus',pg_catalog.jsonb_build_object(
            'id',focus.note_id,
            'title',focus.title,
            'edition_id',focus.edition_id,
            'locale',focus.locale
        ),
        'links',links,
        'next',next_link
    );
END
$function$;

REVOKE ALL ON FUNCTION workspace.project_personal_note_link(),
    workspace.remove_personal_note_link_projection(),
    workspace.remove_personal_note_vertex_projection(),
    workspace.reject_personal_note_link_update(),
    workspace.rebuild_personal_note_graph(),
    workspace.read_personal_note_graph(text,uuid,uuid,integer)
FROM PUBLIC;

REVOKE ALL ON workspace.personal_graph_note FROM PUBLIC;
REVOKE ALL ON SCHEMA personal_knowledge FROM PUBLIC;
REVOKE ALL ON ALL TABLES IN SCHEMA personal_knowledge FROM PUBLIC;
REVOKE ALL ON ALL SEQUENCES IN SCHEMA personal_knowledge FROM PUBLIC;

-- Bring links that predate this migration into the projection under the same
-- deterministic policy used for recovery.
SELECT * FROM workspace.rebuild_personal_note_graph();

COMMIT;
