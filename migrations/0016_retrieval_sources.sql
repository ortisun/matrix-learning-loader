CREATE SCHEMA retrieval;

-- Require access to the authoritative views and apply note RLS as the caller.
CREATE VIEW retrieval.authorized_source WITH (security_invoker=true,security_barrier=true) AS
SELECT 'lesson'::text AS kind,edition_id AS source_id,revision,edition_id,
       program_id,curriculum_version,objective_id,locale,title,body
FROM content.published_lesson
UNION ALL
SELECT 'note',n.note_id,n.revision,l.edition_id,
       l.program_id,l.curriculum_version,l.objective_id,l.locale,l.title,n.body
FROM workspace.note n
JOIN content.approved_edition l USING(edition_id);

CREATE FUNCTION retrieval.lexical_candidates(
    phrase text, language text, program_filter text, curriculum_filter text, result_limit integer
)
RETURNS TABLE(kind text,source_id uuid,revision integer,score real)
LANGUAGE sql STABLE SET search_path=pg_catalog AS $$
    WITH input AS (
        SELECT CASE language WHEN 'en-US' THEN 'pg_catalog.english'::regconfig
                             WHEN 'pt-BR' THEN 'pg_catalog.portuguese'::regconfig END AS configuration
        WHERE length(btrim(phrase)) BETWEEN 1 AND 2000 AND result_limit BETWEEN 1 AND 50
    ), query AS (
        SELECT configuration,websearch_to_tsquery(configuration,phrase) AS terms
        FROM input WHERE configuration IS NOT NULL
    ), documents AS (
        SELECT s.kind,s.source_id,s.revision,
               setweight(to_tsvector(q.configuration,s.title),'A') ||
               setweight(to_tsvector(q.configuration,s.body),'B') AS terms,q.terms AS query
        FROM retrieval.authorized_source s CROSS JOIN query q
        WHERE s.locale=language
          AND (program_filter IS NULL OR s.program_id=program_filter)
          AND (curriculum_filter IS NULL OR s.curriculum_version=curriculum_filter)
    )
    SELECT d.kind,d.source_id,d.revision,ts_rank_cd(d.terms,d.query) AS score
    FROM documents d
    WHERE d.terms @@ d.query
    ORDER BY score DESC,d.kind,d.source_id
    LIMIT greatest(0,least(result_limit,50))
$$;

REVOKE ALL ON retrieval.authorized_source FROM PUBLIC;
REVOKE ALL ON FUNCTION retrieval.lexical_candidates(text,text,text,text,integer) FROM PUBLIC;
