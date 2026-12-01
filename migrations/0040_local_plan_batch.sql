BEGIN;

-- Use the current calendar and the plan's saved calendar revision for batch access.
CREATE OR REPLACE FUNCTION study_planner.read_daily_batch(session_token text,requested_plan uuid)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $f$
DECLARE auth record;calendar record;as_of timestamptz;answer jsonb;
BEGIN
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,false);
 IF auth.status<>'authorized' THEN
  RAISE EXCEPTION 'daily review access is not authorized' USING ERRCODE='42501';
 END IF;
 -- Keep settings changes and plan generation outside this read. The order is
 -- policy lock, exact session lock, then the same owner lock used by 0036.
 PERFORM pg_advisory_xact_lock_shared(hashtextextended(auth.tenant_id::text||':'||auth.learner_id::text,36));
 IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(
  SELECT FROM identity.session s WHERE s.token_hash=public.digest(session_token,'sha256')
   AND s.tenant_id=auth.tenant_id AND s.user_id=auth.learner_id
   AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL
 ) THEN
  RAISE EXCEPTION 'daily review access is not authorized' USING ERRCODE='42501';
 END IF;
 as_of:=clock_timestamp();
 SELECT * INTO STRICT calendar FROM study_planner.calendar_snapshot(auth.tenant_id,auth.learner_id,as_of);

 WITH owned_plan AS MATERIALIZED (
  SELECT p.id FROM study_planner.day_plan p
  JOIN study_planner.preference preference
   ON preference.tenant_id=p.tenant_id AND preference.learner_id=p.learner_id
   AND preference.revision=p.revision
  WHERE p.id=requested_plan AND p.tenant_id=auth.tenant_id AND p.learner_id=auth.learner_id
   AND p.study_date=calendar.local_date AND p.calendar_revision=calendar.revision
 ),assigned AS MATERIALIZED (
  SELECT target.card_id,target.sequence,target.ordinal
  FROM study_planner.day_review target JOIN owned_plan p ON p.id=target.plan_id
  JOIN memory.card card ON card.id=target.card_id
   AND card.tenant_id=auth.tenant_id AND card.learner_id=auth.learner_id
 ),totals AS (
  SELECT count(*) FILTER(WHERE review.card_id IS NULL) remaining,
         count(*) FILTER(WHERE review.card_id IS NOT NULL) completed
  FROM assigned target LEFT JOIN memory.review review
   ON review.card_id=target.card_id AND review.sequence=target.sequence
 ),next_card AS (
  SELECT card.id,card.question,card.answer,target.sequence,card.mistake_entry_id
  FROM assigned target JOIN memory.schedule schedule ON schedule.id=target.card_id
  JOIN memory.card card ON card.id=target.card_id
  WHERE schedule.due_at<=as_of AND schedule.reviews::bigint+1=target.sequence::bigint
  ORDER BY target.ordinal,target.card_id LIMIT 1
 )
 SELECT jsonb_build_object('remaining',totals.remaining,'completed',totals.completed,
  'card',(SELECT jsonb_build_object('id',card.id,'question',card.question,'answer',card.answer,
   'sequence',card.sequence,'mistake_entry',card.mistake_entry_id) FROM next_card card))
 INTO answer FROM owned_plan CROSS JOIN totals;

 IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(
  SELECT FROM identity.session s WHERE s.token_hash=public.digest(session_token,'sha256')
   AND s.tenant_id=auth.tenant_id AND s.user_id=auth.learner_id
   AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL
 ) THEN
  RAISE EXCEPTION 'daily review access is not authorized' USING ERRCODE='42501';
 END IF;
 IF calendar.local_date<>(clock_timestamp() AT TIME ZONE calendar.time_zone)::date THEN RETURN NULL;END IF;
 RETURN answer;
END $f$;

-- The caller holds this transaction through FSRS grading and its final check.
-- Existing review events remain authorized so the canonical grader can decide
-- whether a repeated rating is identical or conflicts with the stored event.
CREATE OR REPLACE FUNCTION study_planner.authorize_daily_review(
 session_token text,requested_plan uuid,requested_card uuid,requested_sequence integer
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $f$
DECLARE auth record;calendar record;assigned boolean;
BEGIN
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,true);
 IF auth.status='restricted' THEN RETURN 'restricted';
 ELSIF auth.status<>'authorized' THEN RETURN 'unauthenticated';END IF;
 PERFORM pg_advisory_xact_lock(hashtextextended(auth.tenant_id::text||':'||auth.learner_id::text,36));
 IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(
  SELECT FROM identity.session s WHERE s.token_hash=public.digest(session_token,'sha256')
   AND s.tenant_id=auth.tenant_id AND s.user_id=auth.learner_id
   AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL
 ) THEN RETURN 'unauthenticated';END IF;
 IF requested_plan IS NULL OR requested_card IS NULL OR requested_sequence IS NULL
  OR requested_sequence<1 THEN RETURN 'not_found';END IF;
 SELECT * INTO STRICT calendar FROM study_planner.calendar_snapshot(auth.tenant_id,auth.learner_id,clock_timestamp());
 SELECT EXISTS(
  SELECT FROM study_planner.day_plan p
  JOIN study_planner.preference preference
   ON preference.tenant_id=p.tenant_id AND preference.learner_id=p.learner_id
   AND preference.revision=p.revision
  JOIN study_planner.day_review target ON target.plan_id=p.id
  JOIN memory.card card ON card.id=target.card_id
   AND card.tenant_id=auth.tenant_id AND card.learner_id=auth.learner_id
  WHERE p.id=requested_plan AND p.tenant_id=auth.tenant_id AND p.learner_id=auth.learner_id
   AND p.study_date=calendar.local_date AND p.calendar_revision=calendar.revision AND target.card_id=requested_card AND target.sequence=requested_sequence
 ) INTO assigned;
 IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(
  SELECT FROM identity.session s WHERE s.token_hash=public.digest(session_token,'sha256')
   AND s.tenant_id=auth.tenant_id AND s.user_id=auth.learner_id
   AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL
 ) THEN RETURN 'unauthenticated';END IF;
 IF calendar.local_date<>(clock_timestamp() AT TIME ZONE calendar.time_zone)::date OR NOT assigned THEN RETURN 'not_found';END IF;
 RETURN 'authorized';
END $f$;

REVOKE ALL ON FUNCTION study_planner.read_daily_batch(text,uuid),
 study_planner.authorize_daily_review(text,uuid,uuid,integer) FROM PUBLIC;

COMMIT;
