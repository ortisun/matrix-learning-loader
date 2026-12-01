BEGIN;

ALTER TABLE study_planner.day_plan
    DROP CONSTRAINT day_plan_activity_reason_check,
    ADD CONSTRAINT day_plan_activity_reason_check
    CHECK (activity_reason IN ('practice','lab','continue','prerequisite'));

-- Publication and ordering are scoped to the exact curriculum version.
CREATE OR REPLACE FUNCTION study_planner.rank_activities(
    owner_tenant uuid, owner_learner uuid, study_program text, study_version text, study_locale text
)
RETURNS TABLE(edition_id uuid,title text,locale text,objective_id text,
              reason text,source_id uuid,source_locale text,priority bigint)
LANGUAGE sql STABLE SET search_path=pg_catalog,pg_temp AS $function$
    WITH RECURSIVE lessons AS MATERIALIZED (
        SELECT lesson.edition_id,lesson.title,lesson.locale,lesson.objective_id,
               lesson.lesson_id,lesson.revision
        FROM content.published_lesson lesson
        WHERE lesson.program_id=study_program AND lesson.curriculum_version=study_version
    ),theory_outcome AS (
        SELECT attempt.id,attempt.objective_id,attempt.locale,response.responded_at AS happened,
               response.result,
               row_number() OVER (
                   PARTITION BY attempt.objective_id,attempt.item_id,attempt.revision,attempt.locale
                   ORDER BY response.responded_at DESC,attempt.id DESC
               ) AS outcome_rank
        FROM assessment.attempt attempt
        JOIN assessment.response response ON response.attempt_id=attempt.id
        WHERE attempt.tenant_id=owner_tenant AND attempt.learner_id=owner_learner
          AND attempt.program_id=study_program AND attempt.curriculum_version=study_version
    ),lab_outcome AS (
        SELECT evidence.attempt_id AS id,evidence.objective_id,source_lesson.locale,
               evidence.sealed_at AS happened,evidence.result,
               row_number() OVER (
                   PARTITION BY evidence.scenario_id,evidence.scenario_fingerprint,evidence.evaluator
                   ORDER BY evidence.sealed_at DESC,evidence.attempt_id DESC
               ) AS outcome_rank
        FROM simulation.my_practical_evidence evidence
        JOIN content.lesson source_lesson ON source_lesson.edition_id=evidence.edition_id
        WHERE evidence.program_id=study_program AND evidence.curriculum_version=study_version
          AND evidence.scenario_fingerprint IS NOT NULL AND evidence.evaluator IS NOT NULL
          AND owner_tenant=nullif(current_setting('learning.tenant',true),'')::uuid
          AND owner_learner=nullif(current_setting('learning.user',true),'')::uuid
    ),outcome AS (
        SELECT theory.*,'practice'::text AS reason,0 AS kind_order FROM theory_outcome theory
        UNION ALL
        SELECT lab.*,'lab'::text AS reason,1 AS kind_order FROM lab_outcome lab
    ),graded_outcomes AS MATERIALIZED (
        SELECT candidate.*,analytics.safe_u32(candidate.result->'score') AS points,
               analytics.safe_u32(candidate.result->'maximum') AS maximum
        FROM outcome candidate
        WHERE candidate.outcome_rank=1
    ),miss_by_objective AS (
        SELECT DISTINCT ON (candidate.objective_id)
               candidate.objective_id,candidate.id,candidate.locale,
               candidate.reason,candidate.happened,candidate.kind_order
        FROM graded_outcomes candidate
        WHERE candidate.maximum>0 AND candidate.points<candidate.maximum
        ORDER BY candidate.objective_id,candidate.happened DESC,candidate.kind_order,candidate.id
    ),preferred_lesson AS (
        SELECT DISTINCT ON (lesson.objective_id) lesson.*
        FROM lessons lesson
        ORDER BY lesson.objective_id,(lesson.locale=study_locale) DESC,
                 lesson.lesson_id COLLATE "C",lesson.revision DESC
    ),base_ranking AS MATERIALIZED (
        SELECT lesson.edition_id,lesson.title,lesson.locale,lesson.objective_id,
               coalesce(miss.reason,'continue') AS reason,miss.id AS source_id,miss.locale AS source_locale,
               row_number() OVER(
                   ORDER BY miss.happened DESC NULLS LAST,miss.kind_order,miss.id,
                            (lesson.locale=study_locale) DESC,lesson.objective_id COLLATE "C",
                            lesson.lesson_id COLLATE "C",lesson.revision DESC
               ) AS base_priority
        FROM preferred_lesson lesson
        LEFT JOIN miss_by_objective miss USING(objective_id)
    ),supported AS (
        -- Full credit across the currently observed comparable contexts allows
        -- the planner to sequence past this objective.
        SELECT candidate.objective_id
        FROM graded_outcomes candidate
        WHERE candidate.maximum>0 AND candidate.points BETWEEN 0 AND candidate.maximum
        GROUP BY candidate.objective_id
        HAVING bool_and(candidate.points=candidate.maximum)
    ),active_edges AS MATERIALIZED (
        SELECT edge.prerequisite_id,edge.objective_id
        FROM curriculum.published_prerequisites(study_program,study_version) edge
        WHERE NOT EXISTS(SELECT FROM supported
                         WHERE supported.objective_id=edge.prerequisite_id)
    ),dependents(prerequisite_id,objective_id) AS (
        SELECT edge.prerequisite_id,edge.objective_id FROM active_edges edge
        UNION
        SELECT edge.prerequisite_id,path.objective_id
        FROM active_edges edge
        JOIN dependents path ON path.prerequisite_id=edge.objective_id
    ),ordered_dependencies AS (
        SELECT path.prerequisite_id,count(*) AS dependent_count,min(later.base_priority) AS inherited_priority
        FROM dependents path
        JOIN base_ranking later ON later.objective_id=path.objective_id
        GROUP BY path.prerequisite_id
    )
    SELECT ranked.edition_id,ranked.title,ranked.locale,ranked.objective_id,
           CASE WHEN ranked.reason='continue' AND dependency.dependent_count>0
                THEN 'prerequisite' ELSE ranked.reason END,
           ranked.source_id,ranked.source_locale,
           -- An earlier required objective inherits its earliest descendant's
           -- priority. Break ties by reachable lesson count. A prerequisite
           -- reaches the dependent and all of its descendants, so it sorts first.
           row_number() OVER(
               ORDER BY least(ranked.base_priority,dependency.inherited_priority),
                        coalesce(dependency.dependent_count,0) DESC,ranked.base_priority
           )
    FROM base_ranking ranked
    LEFT JOIN ordered_dependencies dependency ON dependency.prerequisite_id=ranked.objective_id
$function$;

COMMIT;
