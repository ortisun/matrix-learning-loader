BEGIN;

ALTER TABLE examination.attempt
 ADD COLUMN completion_source text,
 ADD COLUMN deadline_finalization_status text NOT NULL DEFAULT 'pending',
 ADD COLUMN deadline_finalization_retries smallint NOT NULL DEFAULT 0,
 ADD COLUMN deadline_finalization_next_try timestamptz NOT NULL DEFAULT '-infinity'::timestamptz,
 ADD COLUMN deadline_finalization_error text;

UPDATE examination.attempt SET completion_source='manual',deadline_finalization_status='completed'
WHERE state='submitted';

ALTER TABLE examination.attempt
 ADD CONSTRAINT examination_completion_source CHECK(completion_source IS NULL OR completion_source IN ('manual','deadline')),
 ADD CONSTRAINT examination_completion_matches_state CHECK((state='submitted')=(completion_source IS NOT NULL)),
 ADD CONSTRAINT examination_finalization_status CHECK(deadline_finalization_status IN ('pending','deferred','quarantined','completed')),
 ADD CONSTRAINT examination_finalization_retries CHECK(deadline_finalization_retries BETWEEN 0 AND 5),
 ADD CONSTRAINT examination_finalization_error CHECK(deadline_finalization_error IS NULL OR deadline_finalization_error IN ('invalid_snapshot','invalid_result')),
 ADD CONSTRAINT examination_finalization_consistent CHECK(
  (state='submitted' AND deadline_finalization_status='completed' AND deadline_finalization_error IS NULL)
  OR (state='active' AND deadline_finalization_status<>'completed')
 );

CREATE INDEX examination_expired_attempt_due
ON examination.attempt(deadline_at,id,deadline_finalization_next_try)
WHERE state='active' AND deadline_finalization_status IN ('pending','deferred');

CREATE FUNCTION examination.set_completion_provenance()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $f$
BEGIN
 IF TG_OP='UPDATE' AND OLD.state='submitted'
  AND (NEW.state,NEW.result,NEW.submitted_at,NEW.completion_source)
      IS DISTINCT FROM (OLD.state,OLD.result,OLD.submitted_at,OLD.completion_source) THEN
  RAISE EXCEPTION 'examination result and provenance are immutable' USING ERRCODE='55000';
 END IF;
 IF NEW.state='submitted' THEN
  IF NEW.completion_source IS NULL THEN NEW.completion_source:='manual'; END IF;
  NEW.deadline_finalization_status:='completed'; NEW.deadline_finalization_error:=NULL; NEW.prepared_xid:=NULL;
 ELSIF NEW.completion_source IS NOT NULL THEN
  RAISE EXCEPTION 'active examination cannot have completion provenance' USING ERRCODE='55000';
 END IF;
 RETURN NEW;
END $f$;
CREATE TRIGGER aa_set_completion_provenance BEFORE INSERT OR UPDATE ON examination.attempt
FOR EACH ROW EXECUTE FUNCTION examination.set_completion_provenance();

CREATE FUNCTION examination.grading_snapshot(requested_attempt uuid)
RETURNS jsonb LANGUAGE sql STABLE SET search_path=pg_catalog,pg_temp AS $f$
 SELECT jsonb_agg(jsonb_build_object(
  'ordinal',item.ordinal,'prompt_id',item.prompt_id,'stem',item.stem,'options',item.options,
  'correct_option_id',item.correct_option_id,'correct_feedback',item.correct_feedback,
  'incorrect_feedback',item.incorrect_feedback,'selected',item.selected_option
 ) ORDER BY item.ordinal)
 FROM examination.attempt_item item WHERE item.attempt_id=requested_attempt
$f$;

CREATE OR REPLACE FUNCTION examination.prepare_submission(session_token text,requested_attempt uuid)
RETURNS TABLE(status text,inputs jsonb)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE
 decision text;
 authority record;
 selected_attempt examination.attempt%ROWTYPE;
 grading jsonb;
BEGIN
 decision:=examination.exam_operation_guard(session_token,requested_attempt,true);
 IF decision<>'allowed' THEN RETURN QUERY SELECT decision,NULL::jsonb; RETURN; END IF;
 SELECT * INTO STRICT authority FROM examination.lock_learner_session(session_token,true);
 IF authority.status<>'authenticated' THEN RETURN QUERY SELECT 'unauthenticated'::text,NULL::jsonb; RETURN; END IF;

 BEGIN
  SELECT attempt.* INTO selected_attempt FROM examination.attempt attempt
  WHERE attempt.id=requested_attempt AND attempt.tenant_id=authority.tenant_id
    AND attempt.learner_id=authority.learner_id FOR UPDATE;
  IF NOT FOUND THEN RETURN QUERY SELECT 'not_found'::text,NULL::jsonb; RETURN; END IF;
  IF authority.expires_at<=clock_timestamp() THEN RAISE EXCEPTION 'learner session expired' USING ERRCODE='P0028'; END IF;
  IF selected_attempt.state='submitted' THEN RETURN QUERY SELECT 'replayed'::text,NULL::jsonb; RETURN; END IF;

  grading:=examination.grading_snapshot(selected_attempt.id);
  UPDATE examination.attempt SET prepared_xid=pg_current_xact_id() WHERE id=selected_attempt.id;
  IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
   SELECT FROM identity.session session WHERE session.token_hash=public.digest(session_token,'sha256')
    AND session.tenant_id=authority.tenant_id AND session.user_id=authority.learner_id
    AND session.expires_at>clock_timestamp() AND session.revoked_at IS NULL
  ) THEN RAISE EXCEPTION 'learner session expired' USING ERRCODE='P0028'; END IF;
  RETURN QUERY SELECT 'ready'::text,grading;
 EXCEPTION WHEN SQLSTATE 'P0028' THEN
  RETURN QUERY SELECT 'unauthenticated'::text,NULL::jsonb;
 END;
END $f$;

CREATE OR REPLACE FUNCTION examination.valid_submission_result(requested_attempt uuid,candidate jsonb)
RETURNS boolean LANGUAGE plpgsql STABLE SECURITY INVOKER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
    result_item jsonb; snapshot examination.attempt_item%ROWTYPE;
    expected_items integer; seen_ordinals integer[] := ARRAY[]::integer[];
    item_ordinal numeric; item_earned numeric; result_score numeric; result_maximum numeric;
    earned_total numeric := 0; correct_text text; selected_text text;
BEGIN
    IF jsonb_typeof(candidate) IS DISTINCT FROM 'object' THEN RETURN false; END IF;
    -- Fifty allowed results fit within 16 MiB even when four text fields
    -- expand to six JSON bytes per character. The fields are checked below.
    IF octet_length(candidate::text) NOT BETWEEN 2 AND 16777216 THEN RETURN false; END IF;
    IF NOT (candidate ?& ARRAY['score','maximum','items'])
       OR (SELECT count(*) FROM jsonb_object_keys(candidate))<>3
       OR jsonb_typeof(candidate->'score') IS DISTINCT FROM 'number'
       OR jsonb_typeof(candidate->'maximum') IS DISTINCT FROM 'number'
       OR jsonb_typeof(candidate->'items') IS DISTINCT FROM 'array' THEN RETURN false; END IF;
    result_score := (candidate->>'score')::numeric;
    result_maximum := (candidate->>'maximum')::numeric;
    IF result_score<>trunc(result_score) OR result_maximum<>trunc(result_maximum)
       OR result_score NOT BETWEEN 0 AND 4294967295
       OR result_maximum NOT BETWEEN 0 AND 4294967295
       OR result_score>result_maximum THEN RETURN false; END IF;
    SELECT count(*) INTO expected_items FROM examination.attempt_item item
    WHERE item.attempt_id=requested_attempt;
    IF jsonb_array_length(candidate->'items')<>expected_items
       OR result_maximum<>expected_items THEN RETURN false; END IF;

    FOR result_item IN SELECT value FROM jsonb_array_elements(candidate->'items') LOOP
        IF jsonb_typeof(result_item) IS DISTINCT FROM 'object'
           OR NOT (result_item ?& ARRAY['ordinal','stem','selected','correct','earned','feedback'])
           OR (SELECT count(*) FROM jsonb_object_keys(result_item))<>6
           OR jsonb_typeof(result_item->'ordinal') IS DISTINCT FROM 'number'
           OR jsonb_typeof(result_item->'stem') IS DISTINCT FROM 'string'
           OR jsonb_typeof(result_item->'correct') IS DISTINCT FROM 'string'
           OR jsonb_typeof(result_item->'earned') IS DISTINCT FROM 'number'
           OR (jsonb_typeof(result_item->'selected') IS DISTINCT FROM 'string'
               AND jsonb_typeof(result_item->'selected') IS DISTINCT FROM 'null')
           OR (jsonb_typeof(result_item->'feedback') IS DISTINCT FROM 'string'
               AND jsonb_typeof(result_item->'feedback') IS DISTINCT FROM 'null') THEN RETURN false; END IF;
        IF (jsonb_typeof(result_item->'selected')='string'
            AND length(result_item->>'selected')>8192)
           OR (jsonb_typeof(result_item->'feedback')='string'
               AND length(result_item->>'feedback')>16384) THEN RETURN false; END IF;
        item_ordinal := (result_item->>'ordinal')::numeric;
        item_earned := (result_item->>'earned')::numeric;
        IF item_ordinal<>trunc(item_ordinal) OR item_ordinal NOT BETWEEN 1 AND 50
           OR item_earned<>trunc(item_earned) OR item_earned NOT BETWEEN 0 AND 1
           OR item_ordinal::integer=ANY(seen_ordinals) THEN RETURN false; END IF;
        SELECT item.* INTO snapshot FROM examination.attempt_item item
        WHERE item.attempt_id=requested_attempt AND item.ordinal=item_ordinal::integer;
        IF NOT FOUND OR result_item->>'stem'<>snapshot.stem THEN RETURN false; END IF;
        selected_text := NULL;
        IF snapshot.selected_option IS NOT NULL THEN
            SELECT option->>'text' INTO selected_text
            FROM jsonb_array_elements(snapshot.options) entry(option)
            WHERE option->>'id'=snapshot.selected_option;
            IF selected_text IS NULL THEN RETURN false; END IF;
        END IF;
        IF (CASE WHEN jsonb_typeof(result_item->'selected')='null' THEN NULL
                 ELSE result_item->>'selected' END)
           IS DISTINCT FROM selected_text THEN RETURN false; END IF;
        SELECT option->>'text' INTO correct_text
        FROM jsonb_array_elements(snapshot.options) entry(option)
        WHERE option->>'id'=snapshot.correct_option_id;
        IF correct_text IS NULL OR result_item->>'correct'<>correct_text THEN RETURN false; END IF;
        seen_ordinals := array_append(seen_ordinals,item_ordinal::integer);
        earned_total := earned_total+item_earned;
    END LOOP;
    RETURN cardinality(seen_ordinals)=expected_items AND result_score=earned_total;
EXCEPTION WHEN numeric_value_out_of_range OR invalid_text_representation THEN RETURN false;
END
$function$;

CREATE FUNCTION examination.claim_expired_attempt()
RETURNS TABLE(attempt_id uuid,inputs jsonb)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE chosen examination.attempt%ROWTYPE; claim_at timestamptz:=clock_timestamp();
BEGIN
 SELECT a.* INTO chosen FROM examination.attempt a
 WHERE a.state='active' AND a.deadline_at<=claim_at
  AND a.deadline_finalization_status IN ('pending','deferred')
  AND a.deadline_finalization_next_try<=claim_at
 ORDER BY a.deadline_at,a.id
 FOR UPDATE SKIP LOCKED LIMIT 1;
 IF NOT FOUND OR chosen.state<>'active' OR chosen.deadline_at>clock_timestamp() THEN RETURN; END IF;
 UPDATE examination.attempt a SET prepared_xid=pg_current_xact_id()
 WHERE a.id=chosen.id AND a.state='active' AND a.deadline_at<=clock_timestamp();
 IF NOT FOUND THEN RETURN; END IF;
 RETURN QUERY SELECT chosen.id,examination.grading_snapshot(chosen.id);
END $f$;

CREATE FUNCTION examination.finish_expired_attempt(requested_attempt uuid,graded_result jsonb)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE chosen examination.attempt%ROWTYPE;
BEGIN
 SELECT a.* INTO chosen FROM examination.attempt a WHERE a.id=requested_attempt AND a.state='active'
  AND a.prepared_xid=pg_current_xact_id_if_assigned() FOR UPDATE;
 IF NOT FOUND OR chosen.deadline_at>clock_timestamp() THEN RETURN 'not_claimed'; END IF;
 IF NOT examination.valid_submission_result(chosen.id,graded_result) THEN RETURN 'invalid'; END IF;
 UPDATE examination.attempt a SET state='submitted',result=graded_result,submitted_at=clock_timestamp(),
  completion_source='deadline',prepared_xid=NULL,deadline_finalization_status='completed',deadline_finalization_error=NULL
 WHERE a.id=chosen.id AND a.state='active' AND a.deadline_at<=clock_timestamp()
  AND a.prepared_xid=pg_current_xact_id();
 IF NOT FOUND THEN RETURN 'not_claimed'; END IF;
 RETURN 'submitted';
END $f$;

CREATE FUNCTION examination.defer_expired_attempt(requested_attempt uuid,reason text)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE chosen examination.attempt%ROWTYPE; retries smallint;
BEGIN
 IF reason IS NULL OR reason NOT IN ('invalid_snapshot','invalid_result') THEN RETURN 'invalid'; END IF;
 SELECT a.* INTO chosen FROM examination.attempt a WHERE a.id=requested_attempt AND a.state='active'
  AND a.prepared_xid=pg_current_xact_id_if_assigned() FOR UPDATE;
 IF NOT FOUND OR chosen.deadline_at>clock_timestamp() THEN RETURN 'not_claimed'; END IF;
 retries:=least(5,chosen.deadline_finalization_retries+1);
 UPDATE examination.attempt a SET prepared_xid=NULL,deadline_finalization_retries=retries,
  deadline_finalization_error=reason,
  deadline_finalization_status=CASE WHEN retries=5 THEN 'quarantined' ELSE 'deferred' END,
  deadline_finalization_next_try=CASE WHEN retries=5 THEN 'infinity'::timestamptz
   ELSE clock_timestamp()+make_interval(secs=>(1 << retries)) END
 WHERE a.id=chosen.id AND a.state='active' AND a.deadline_at<=clock_timestamp()
  AND a.prepared_xid=pg_current_xact_id();
 IF NOT FOUND THEN RETURN 'not_claimed'; END IF;
 RETURN CASE WHEN retries=5 THEN 'quarantined' ELSE 'deferred' END;
END $f$;

CREATE FUNCTION examination.read_attempt_with_completion(session_token text,requested_attempt uuid)
RETURNS TABLE(title text,locale text,remaining_seconds integer,state text,items jsonb,result jsonb,
 access_profile text,completion_source text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE viewed record; source text;
BEGIN
 SELECT * INTO viewed FROM examination.read_attempt_with_profile(session_token,requested_attempt);
 IF NOT FOUND THEN RETURN; END IF;
 IF viewed.state='submitted' THEN
  SELECT a.completion_source INTO source FROM examination.attempt a WHERE a.id=requested_attempt;
 END IF;
 RETURN QUERY SELECT viewed.title,viewed.locale,viewed.remaining_seconds,viewed.state,
  viewed.items,viewed.result,viewed.access_profile,source;
END $f$;

REVOKE ALL ON FUNCTION examination.set_completion_provenance(),examination.grading_snapshot(uuid),
 examination.claim_expired_attempt(),
 examination.finish_expired_attempt(uuid,jsonb),examination.defer_expired_attempt(uuid,text),
 examination.read_attempt_with_completion(text,uuid) FROM PUBLIC;

COMMIT;
