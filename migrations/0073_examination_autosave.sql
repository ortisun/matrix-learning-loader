BEGIN;

-- Return only the concurrency token needed by the browser autosave loop. The
-- authoritative save function owns access, deadline and answer validation;
-- its row lock remains held until this wrapper has read the resulting revision.
CREATE FUNCTION examination.autosave_answer(
 session_token text,requested_attempt uuid,requested_ordinal integer,
 expected_revision integer,selected text,flagged boolean
) RETURNS TABLE(status text,revision integer)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE outcome text; current_revision integer;
BEGIN
 outcome:=examination.save_answer(
  session_token,requested_attempt,requested_ordinal,expected_revision,selected,flagged
 );
 IF outcome IN ('saved','replayed') THEN
  SELECT item.answer_revision INTO STRICT current_revision
  FROM examination.attempt_item item
  WHERE item.attempt_id=requested_attempt AND item.ordinal=requested_ordinal;
  IF outcome='replayed' AND
   (current_revision::bigint-expected_revision::bigint) NOT BETWEEN 0 AND 1 THEN
   RETURN QUERY SELECT 'stale'::text,NULL::integer;
   RETURN;
  END IF;
  RETURN QUERY SELECT outcome,current_revision;
 ELSE
  RETURN QUERY SELECT outcome,NULL::integer;
 END IF;
END $f$;

REVOKE ALL ON FUNCTION examination.autosave_answer(
 text,uuid,integer,integer,text,boolean) FROM PUBLIC;

COMMIT;
