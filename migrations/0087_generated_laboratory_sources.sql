BEGIN;

-- Approved lesson editions a catalog manager can cite for a generated
-- laboratory draft. Listing is not required: drafts precede release.
CREATE FUNCTION simulation.author_scenario_generation_sources(
 session_token text,program_uuid uuid,requested_curriculum text
)
RETURNS TABLE(edition_id uuid,title text,revision integer,objective_id text,locale text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
 SELECT * INTO STRICT authority FROM identity.lock_platform_catalog_manager(session_token,false);
 IF authority.status<>'authorized' THEN
  RAISE EXCEPTION 'laboratory generation is not authorized' USING ERRCODE='42501';
 END IF;
 RETURN QUERY
 SELECT edition.edition_id,edition.title,edition.revision,edition.objective_id,edition.locale
 FROM content.lesson AS edition
 JOIN content.approval AS approval USING(program_id,curriculum_version,lesson_id,locale,revision)
 JOIN catalog.program AS program ON program.program_id=edition.program_id
 WHERE program.public_id=author_scenario_generation_sources.program_uuid
  AND edition.curriculum_version=requested_curriculum
  AND edition.locale IN ('en-US','pt-BR')
  AND edition.source_urls[1] ~ '^https://'
 ORDER BY edition.objective_id COLLATE "C",edition.title COLLATE "C",edition.revision DESC,
  edition.edition_id
 LIMIT 200;
END
$function$;

REVOKE ALL ON FUNCTION simulation.author_scenario_generation_sources(text,uuid,text) FROM PUBLIC;

COMMIT;
