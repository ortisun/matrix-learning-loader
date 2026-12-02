BEGIN;

-- Learner home ("Painel"): one private read of what the learner has done and
-- what comes next. Everything here is evidence already stored elsewhere:
--
-- * study: active study seconds from workspace.study_time per UTC day for the
--   last 154 days (22 weeks), 30-day totals, and streaks of consecutive days
--   with at least one minute of study;
-- * cards: flashcards due now and the reviews and "again" ratings of the last
--   30 days;
-- * tracks: programs in the study plan or with study time, with published
--   lessons in the page's language, lessons started (one minute or more) and
--   the last lesson opened;
-- * domains: for the focus program (the study plan's, otherwise the most
--   recently studied), lessons started per curriculum domain and the score of
--   theoretical practice answers in that domain;
-- * exams: submitted timed examinations, oldest first;
-- * resume: the last lesson studied and an active laboratory attempt;
-- * mistakes: the latest error notebook entries.
--
-- The session is checked by workspace.mistake_authority, which also sets the
-- row-level security scope used by memory, simulation and workspace tables.
-- Listed programs in the learner's study plan or with recorded study time.
CREATE FUNCTION workspace.home_programs(tenant uuid, learner uuid)
RETURNS TABLE(program_id text, curriculum_version text, planned boolean, last_at timestamptz)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
    SELECT source.program_id, source.curriculum_version, bool_or(source.planned), max(source.last_at)
    FROM (
        SELECT preference.program_id, preference.curriculum_version, true AS planned, NULL::timestamptz AS last_at
        FROM study_planner.preference AS preference
        WHERE (preference.tenant_id, preference.learner_id)=(tenant, learner)
        UNION ALL
        SELECT spent.program_id, spent.curriculum_version, false, max(spent.last_beat_at)
        FROM workspace.study_time AS spent
        WHERE (spent.tenant_id, spent.learner_id)=(tenant, learner)
        GROUP BY spent.program_id, spent.curriculum_version
    ) AS source
    WHERE EXISTS (SELECT FROM catalog.public_program AS listed WHERE listed.program_id=source.program_id)
    GROUP BY source.program_id, source.curriculum_version
$function$;

CREATE FUNCTION workspace.home_dashboard(session_token text, requested_locale text)
RETURNS jsonb LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; today date:=(clock_timestamp() AT TIME ZONE 'UTC')::date;
    focus record; study jsonb; cards jsonb; tracks jsonb; domains jsonb; exams jsonb;
    resume jsonb; lab jsonb; mistakes jsonb; plan jsonb;
BEGIN
    IF requested_locale IS NULL OR requested_locale NOT IN ('en-US','pt-BR') THEN
        RETURN jsonb_build_object('status','invalid');
    END IF;
    SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token, false);
    IF authority.status<>'authorized' THEN
        RETURN jsonb_build_object('status', authority.status);
    END IF;

    -- Study days, totals and streaks.
    WITH day AS (
        SELECT spent.study_day, sum(spent.seconds)::bigint AS seconds
        FROM workspace.study_time AS spent
        WHERE (spent.tenant_id, spent.learner_id)=(authority.tenant_id, authority.learner_id)
        GROUP BY spent.study_day
    ), active AS (
        SELECT study_day, study_day - (row_number() OVER (ORDER BY study_day))::integer AS run
        FROM day WHERE seconds>=60
    ), runs AS (
        SELECT min(study_day) AS first_day, max(study_day) AS last_day, count(*)::integer AS length
        FROM active GROUP BY run
    )
    SELECT jsonb_build_object(
        'today', coalesce((SELECT seconds FROM day WHERE study_day=today), 0),
        'last_30', coalesce((SELECT sum(seconds) FROM day WHERE study_day>today-30), 0),
        'previous_30', coalesce((SELECT sum(seconds) FROM day WHERE study_day<=today-30 AND study_day>today-60), 0),
        'streak', coalesce((SELECT length FROM runs WHERE last_day>=today-1 ORDER BY last_day DESC LIMIT 1), 0),
        'best_streak', coalesce((SELECT max(length) FROM runs), 0),
        'active_days', (SELECT count(*) FROM day WHERE seconds>=60 AND study_day>today-154),
        'days', coalesce((SELECT jsonb_agg(jsonb_build_object('date', study_day, 'seconds', seconds) ORDER BY study_day)
                          FROM day WHERE study_day>today-154 AND seconds>0), '[]'::jsonb)
    ) INTO study;

    SELECT jsonb_build_object(
        'due', (SELECT count(*) FROM memory.schedule AS card
                WHERE (card.tenant_id, card.learner_id)=(authority.tenant_id, authority.learner_id)
                  AND card.due_at<=clock_timestamp()),
        'total', (SELECT count(*) FROM memory.schedule AS card
                  WHERE (card.tenant_id, card.learner_id)=(authority.tenant_id, authority.learner_id)),
        'reviews_30', count(*),
        'again_30', count(*) FILTER (WHERE review.rating=1)
    ) INTO cards
    FROM memory.review AS review
    JOIN memory.schedule AS card ON card.id=review.card_id
    WHERE (card.tenant_id, card.learner_id)=(authority.tenant_id, authority.learner_id)
      AND review.reviewed_at>clock_timestamp()-interval '30 days';

    -- Programs the learner follows and the focus among them.
    SELECT program.program_id, program.curriculum_version INTO focus
    FROM workspace.home_programs(authority.tenant_id, authority.learner_id) AS program
    ORDER BY program.planned DESC, program.last_at DESC NULLS LAST LIMIT 1;

    SELECT coalesce(jsonb_agg(jsonb_build_object(
        'program', catalog_entry.public_id::text,
        'name', catalog_entry.name,
        'version', track.curriculum_version,
        'focus', (track.program_id, track.curriculum_version)=(focus.program_id, focus.curriculum_version),
        'lessons', (SELECT count(*) FROM content.published_lesson AS published
                    WHERE published.program_id=track.program_id
                      AND published.curriculum_version=track.curriculum_version
                      AND published.locale=requested_locale),
        'started', started.lessons,
        'last', (SELECT jsonb_build_object('edition', published.edition_id::text, 'title', published.title)
                 FROM workspace.study_time AS spent
                 JOIN content.published_lesson AS published USING (program_id, curriculum_version, lesson_id)
                 WHERE (spent.tenant_id, spent.learner_id)=(authority.tenant_id, authority.learner_id)
                   AND spent.program_id=track.program_id AND spent.curriculum_version=track.curriculum_version
                   AND published.locale=requested_locale
                 ORDER BY spent.last_beat_at DESC LIMIT 1)
    ) ORDER BY (track.program_id, track.curriculum_version)=(focus.program_id, focus.curriculum_version) DESC,
               track.last_at DESC NULLS LAST, catalog_entry.name), '[]'::jsonb)
    INTO tracks
    FROM workspace.home_programs(authority.tenant_id, authority.learner_id) AS track
    JOIN catalog.public_program AS catalog_entry USING (program_id)
    CROSS JOIN LATERAL (
        SELECT count(*) AS lessons FROM (
            SELECT spent.lesson_id FROM workspace.study_time AS spent
            WHERE (spent.tenant_id, spent.learner_id)=(authority.tenant_id, authority.learner_id)
              AND spent.program_id=track.program_id AND spent.curriculum_version=track.curriculum_version
              AND EXISTS (SELECT FROM content.published_lesson AS published
                          WHERE published.program_id=spent.program_id
                            AND published.curriculum_version=spent.curriculum_version
                            AND published.lesson_id=spent.lesson_id AND published.locale=requested_locale)
            GROUP BY spent.lesson_id HAVING sum(spent.seconds)>=60) AS started_lesson
    ) AS started;

    IF focus.program_id IS NOT NULL THEN
        WITH module AS (
            SELECT entry->>'id' AS domain_id, position,
                   coalesce(nullif(btrim(entry->'title'->>requested_locale), ''),
                            nullif(btrim(entry->'title'->>'en-US'), '')) AS title,
                   CASE WHEN jsonb_typeof(entry->'source_weight')='number'
                        THEN (entry->>'source_weight')::numeric END AS weight
            FROM curriculum.inventory AS inventory
            CROSS JOIN LATERAL jsonb_array_elements(inventory.document->'domains') WITH ORDINALITY AS d(entry, position)
            WHERE inventory.program_id=focus.program_id AND inventory.version=focus.curriculum_version
        ), lesson AS (
            SELECT objective.domain_id, published.lesson_id,
                   coalesce((SELECT sum(spent.seconds) FROM workspace.study_time AS spent
                             WHERE (spent.tenant_id, spent.learner_id)=(authority.tenant_id, authority.learner_id)
                               AND spent.program_id=published.program_id
                               AND spent.curriculum_version=published.curriculum_version
                               AND spent.lesson_id=published.lesson_id), 0) AS seconds
            FROM content.published_lesson AS published
            JOIN curriculum.objective AS objective
              ON (objective.program_id, objective.version, objective.objective_id)
               =(published.program_id, published.curriculum_version, published.objective_id)
            WHERE published.program_id=focus.program_id AND published.curriculum_version=focus.curriculum_version
              AND published.locale=requested_locale
        ), practice AS (
            SELECT objective.domain_id,
                   sum((response.result->>'score')::numeric) AS earned,
                   sum((response.result->>'maximum')::numeric) AS possible
            FROM assessment.attempt AS attempt
            JOIN assessment.response AS response ON response.attempt_id=attempt.id
            JOIN curriculum.objective AS objective
              ON (objective.program_id, objective.version, objective.objective_id)
               =(attempt.program_id, attempt.curriculum_version, attempt.objective_id)
            WHERE (attempt.tenant_id, attempt.learner_id)=(authority.tenant_id, authority.learner_id)
              AND attempt.program_id=focus.program_id AND attempt.curriculum_version=focus.curriculum_version
              AND jsonb_typeof(response.result->'score')='number' AND jsonb_typeof(response.result->'maximum')='number'
            GROUP BY objective.domain_id
        )
        SELECT coalesce(jsonb_agg(jsonb_build_object(
            'id', module.domain_id, 'title', module.title, 'weight', module.weight,
            'lessons', (SELECT count(*) FROM lesson WHERE lesson.domain_id=module.domain_id),
            'started', (SELECT count(*) FROM lesson WHERE lesson.domain_id=module.domain_id AND lesson.seconds>=60),
            'earned', practice.earned, 'possible', practice.possible
        ) ORDER BY module.position), '[]'::jsonb)
        INTO domains
        FROM module LEFT JOIN practice USING (domain_id);
    END IF;

    SELECT coalesce(jsonb_agg(jsonb_build_object(
        'title', attempt.title, 'submitted_at', attempt.submitted_at,
        'score', attempt.result->'score', 'maximum', attempt.result->'maximum'
    ) ORDER BY attempt.submitted_at), '[]'::jsonb)
    INTO exams
    FROM (SELECT * FROM examination.attempt AS attempt
          WHERE (attempt.tenant_id, attempt.learner_id)=(authority.tenant_id, authority.learner_id)
            AND attempt.submitted_at IS NOT NULL
            AND jsonb_typeof(attempt.result->'score')='number' AND jsonb_typeof(attempt.result->'maximum')='number'
          ORDER BY attempt.submitted_at DESC LIMIT 12) AS attempt;

    SELECT jsonb_build_object('edition', published.edition_id::text, 'title', published.title,
                              'program_name', program.name, 'last_at', spent.last_beat_at,
                              'seconds', (SELECT sum(total.seconds) FROM workspace.study_time AS total
                                          WHERE (total.tenant_id, total.learner_id)=(authority.tenant_id, authority.learner_id)
                                            AND total.program_id=spent.program_id
                                            AND total.curriculum_version=spent.curriculum_version
                                            AND total.lesson_id=spent.lesson_id))
    INTO resume
    FROM workspace.study_time AS spent
    JOIN content.published_lesson AS published USING (program_id, curriculum_version, lesson_id)
    JOIN catalog.public_program AS program USING (program_id)
    WHERE (spent.tenant_id, spent.learner_id)=(authority.tenant_id, authority.learner_id)
      AND published.locale=requested_locale
    ORDER BY spent.last_beat_at DESC LIMIT 1;

    SELECT jsonb_build_object('id', attempt.id::text, 'title', attempt.title, 'state', attempt.state,
                              'expires_at', attempt.expires_at)
    INTO lab
    FROM simulation.my_attempt AS attempt
    WHERE attempt.state IN ('queued','provisioning','ready','assessing') AND attempt.expires_at>clock_timestamp()
    ORDER BY attempt.created_at DESC LIMIT 1;

    SELECT coalesce(jsonb_agg(jsonb_build_object(
        'id', entry.entry_id::text, 'question', left(entry.question, 240), 'category', entry.category,
        'kind', entry.source_kind, 'saved_at', entry.saved_at) ORDER BY entry.saved_at DESC), '[]'::jsonb)
    INTO mistakes
    FROM (SELECT * FROM workspace.mistake_entry AS entry
          WHERE (entry.tenant_id, entry.learner_id)=(authority.tenant_id, authority.learner_id)
          ORDER BY entry.saved_at DESC LIMIT 3) AS entry;

    SELECT jsonb_build_object('target_date', preference.target_date, 'daily_minutes', preference.daily_minutes,
                              'program', program.public_id::text, 'version', preference.curriculum_version)
    INTO plan
    FROM study_planner.preference AS preference
    JOIN catalog.public_program AS program USING (program_id)
    WHERE (preference.tenant_id, preference.learner_id)=(authority.tenant_id, authority.learner_id);

    RETURN jsonb_build_object(
        'status', 'ok', 'today', today, 'study', study, 'cards', cards, 'tracks', tracks,
        'domains', coalesce(domains, '[]'::jsonb), 'exams', exams, 'resume', resume, 'lab', lab,
        'mistakes', mistakes, 'plan', plan);
END
$function$;

REVOKE ALL ON FUNCTION workspace.home_programs(uuid,uuid), workspace.home_dashboard(text,text) FROM PUBLIC;

COMMIT;
