BEGIN;

CREATE TABLE retrieval.context_graph_refresh (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    requested_generation bigint NOT NULL CHECK (requested_generation > 0),
    completed_generation bigint NOT NULL CHECK (
        completed_generation >= 0 AND completed_generation <= requested_generation
    ),
    requested_at timestamptz NOT NULL,
    completed_at timestamptz
);
INSERT INTO retrieval.context_graph_refresh(
    singleton,requested_generation,completed_generation,requested_at
) VALUES (true,1,0,clock_timestamp());
REVOKE ALL ON retrieval.context_graph_refresh FROM PUBLIC;

CREATE FUNCTION retrieval.invalidate_context_graph()
RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
    -- Draft lesson edits do not affect this public projection. Approval changes
    -- invalidate independently, including withdrawal before lesson deletion.
    IF TG_RELID='content.lesson'::regclass THEN
        IF NOT EXISTS (
            SELECT FROM content.approval approval
            WHERE (approval.program_id,approval.curriculum_version,
                   approval.lesson_id,approval.locale,approval.revision)=
                  (NEW.program_id,NEW.curriculum_version,
                   NEW.lesson_id,NEW.locale,NEW.revision)
               OR (approval.program_id,approval.curriculum_version,
                   approval.lesson_id,approval.locale,approval.revision)=
                  (OLD.program_id,OLD.curriculum_version,
                   OLD.lesson_id,OLD.locale,OLD.revision)
        ) THEN
            RETURN NEW;
        END IF;
    END IF;

    -- Publication mutations and refreshes use one lock order: advisory lock,
    -- then the singleton row. A mutation that commits after a refresh therefore
    -- increments a later generation instead of being acknowledged by that run.
    PERFORM pg_advisory_xact_lock(
        hashtextextended('retrieval.refresh_context_graph',0)
    );
    UPDATE retrieval.context_graph_refresh
    SET requested_generation=requested_generation+1,
        requested_at=clock_timestamp()
    WHERE singleton;

    IF TG_OP='DELETE' THEN RETURN OLD; END IF;
    RETURN NEW;
END
$function$;

CREATE TRIGGER invalidate_context_after_approval
AFTER INSERT OR UPDATE OR DELETE ON content.approval
FOR EACH ROW EXECUTE FUNCTION retrieval.invalidate_context_graph();

CREATE TRIGGER invalidate_context_after_approved_edition
AFTER UPDATE ON content.lesson
FOR EACH ROW EXECUTE FUNCTION retrieval.invalidate_context_graph();

CREATE TRIGGER invalidate_context_after_program_listing
AFTER UPDATE OF listed ON catalog.program
FOR EACH ROW WHEN (OLD.listed IS DISTINCT FROM NEW.listed)
EXECUTE FUNCTION retrieval.invalidate_context_graph();

CREATE FUNCTION retrieval.refresh_context_if_dirty()
RETURNS TABLE(
    refreshed boolean,
    requested_generation bigint,
    completed_generation bigint,
    edition_count bigint,
    objective_count bigint,
    relationship_count bigint
)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,ag_catalog,pg_temp AS $function$
DECLARE
    target_generation bigint;
    previous_generation bigint;
    projection record;
BEGIN
    PERFORM pg_advisory_xact_lock(
        hashtextextended('retrieval.refresh_context_graph',0)
    );
    SELECT state.requested_generation,state.completed_generation
    INTO STRICT target_generation,previous_generation
    FROM retrieval.context_graph_refresh state
    WHERE state.singleton
    FOR UPDATE;

    IF previous_generation>=target_generation THEN
        RETURN QUERY
        SELECT false,target_generation,previous_generation,
               (SELECT count(*) FROM ONLY retrieval_context."Edition")::bigint,
               (SELECT count(*) FROM ONLY retrieval_context."Objective")::bigint,
               (SELECT count(*) FROM ONLY retrieval_context."COVERS")::bigint;
        RETURN;
    END IF;

    SELECT * INTO STRICT projection FROM retrieval.refresh_context_graph();
    UPDATE retrieval.context_graph_refresh state
    SET completed_generation=target_generation,
        completed_at=clock_timestamp()
    WHERE state.singleton;

    RETURN QUERY
    SELECT true,target_generation,target_generation,
           projection.edition_count,projection.objective_count,
           projection.relationship_count;
END
$function$;

REVOKE ALL ON FUNCTION retrieval.invalidate_context_graph() FROM PUBLIC;
REVOKE ALL ON FUNCTION retrieval.refresh_context_if_dirty() FROM PUBLIC;

COMMENT ON FUNCTION retrieval.refresh_context_if_dirty() IS
'Refreshes the public AGE context projection only when canonical publication is dirty. Opt in as the trusted projector with: SELECT cron.schedule(''matrix-retrieval-context-refresh'',''* * * * *'',''SELECT * FROM retrieval.refresh_context_if_dirty()''); Remove with: SELECT cron.unschedule(''matrix-retrieval-context-refresh'');';

COMMIT;
