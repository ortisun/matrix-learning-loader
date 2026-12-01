BEGIN;

CREATE FUNCTION study_planner.valid_calendar_availability(candidate integer[])
RETURNS boolean LANGUAGE sql IMMUTABLE PARALLEL SAFE
SET search_path=pg_catalog,pg_temp AS $f$
 SELECT CASE
  WHEN candidate IS NULL OR array_ndims(candidate) IS DISTINCT FROM 1
   OR array_lower(candidate,1) IS DISTINCT FROM 1 OR array_upper(candidate,1) IS DISTINCT FROM 7
  THEN false
  ELSE NOT EXISTS(SELECT FROM unnest(candidate) slot(minutes)
   WHERE minutes IS NULL OR (minutes<>0 AND minutes NOT BETWEEN 10 AND 180))
 END
$f$;

-- Exact database-listed IANA paths and aliases only: no raw offsets,
-- abbreviations, alternate database trees, origins, or case folding.
CREATE FUNCTION study_planner.valid_calendar_zone(candidate text)
RETURNS boolean LANGUAGE sql STABLE SECURITY INVOKER
SET search_path=pg_catalog,pg_temp AS $f$
 SELECT CASE
  WHEN candidate IS NULL OR octet_length(candidate) NOT BETWEEN 1 AND 128 THEN false
  WHEN candidate='UTC' THEN true
  WHEN candidate !~ '^[A-Za-z][A-Za-z0-9_+-]*(/[A-Za-z][A-Za-z0-9_+-]*)+$'
   OR candidate ~* '^(posix|right)/'
  THEN false
  ELSE EXISTS(SELECT FROM pg_catalog.pg_timezone_names zone
   WHERE zone.name COLLATE "C"=candidate COLLATE "C")
 END
$f$;

CREATE TABLE study_planner.calendar_settings (
 tenant_id uuid NOT NULL,
 learner_id uuid NOT NULL,
 revision integer NOT NULL CHECK(revision>0),
 time_zone text NOT NULL CHECK(study_planner.valid_calendar_zone(time_zone)),
 availability integer[] NOT NULL CHECK(study_planner.valid_calendar_availability(availability)),
 PRIMARY KEY(tenant_id,learner_id),
 FOREIGN KEY(tenant_id,learner_id)
  REFERENCES identity.membership(tenant_id,user_id) ON DELETE CASCADE
);

ALTER TABLE study_planner.calendar_settings ENABLE ROW LEVEL SECURITY;
ALTER TABLE study_planner.calendar_settings FORCE ROW LEVEL SECURITY;
CREATE POLICY own_study_calendar ON study_planner.calendar_settings
USING (
 tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid
 AND learner_id=nullif(current_setting('learning.user',true),'')::uuid
)
WITH CHECK (
 tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid
 AND learner_id=nullif(current_setting('learning.user',true),'')::uuid
);

-- Existing immutable plans were created under the UTC policy and no calendar.
ALTER TABLE study_planner.day_plan
 ADD COLUMN calendar_revision integer NOT NULL DEFAULT 0 CHECK(calendar_revision>=0),
 ADD COLUMN time_zone text NOT NULL DEFAULT 'UTC'
  CHECK(study_planner.valid_calendar_zone(time_zone));

CREATE FUNCTION study_planner.calendar_snapshot(
 owner_tenant uuid,owner_learner uuid,as_of timestamptz
)
RETURNS TABLE(revision integer,time_zone text,availability integer[],local_date date,
 available_minutes integer,starts_at timestamptz,ends_at timestamptz)
LANGUAGE sql STABLE SECURITY INVOKER SET search_path=pg_catalog,pg_temp AS $f$
 WITH settings AS (
  SELECT coalesce(calendar.revision,0) revision,coalesce(calendar.time_zone,'UTC') time_zone,
   calendar.availability
  FROM (VALUES(owner_tenant,owner_learner)) principal(tenant_id,learner_id)
  LEFT JOIN study_planner.calendar_settings calendar
   ON calendar.tenant_id=principal.tenant_id AND calendar.learner_id=principal.learner_id
  WHERE principal.tenant_id IS NOT NULL AND principal.learner_id IS NOT NULL AND as_of IS NOT NULL
 ),dated AS (
  SELECT settings.*,(as_of AT TIME ZONE settings.time_zone)::date local_date FROM settings
 )
 SELECT dated.revision,dated.time_zone,dated.availability,dated.local_date,
  dated.availability[extract(isodow FROM dated.local_date)::integer],
  dated.local_date::timestamp AT TIME ZONE dated.time_zone,
  (dated.local_date+1)::timestamp AT TIME ZONE dated.time_zone
 FROM dated
$f$;

CREATE FUNCTION study_planner.read_calendar(session_token text)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE authority record;calendar record;answer jsonb;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,false);
 IF authority.status<>'authorized' THEN
  RAISE EXCEPTION 'study calendar access is not authorized' USING ERRCODE='42501';
 END IF;
 PERFORM pg_advisory_xact_lock_shared(hashtextextended(
  authority.tenant_id::text||':'||authority.learner_id::text,36));
 IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
  SELECT FROM identity.session s WHERE s.token_hash=public.digest(session_token,'sha256')
   AND s.tenant_id=authority.tenant_id AND s.user_id=authority.learner_id
   AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL
 ) THEN
  RAISE EXCEPTION 'study calendar access is not authorized' USING ERRCODE='42501';
 END IF;
 SELECT * INTO STRICT calendar FROM study_planner.calendar_snapshot(
  authority.tenant_id,authority.learner_id,clock_timestamp());
 answer:=jsonb_build_object('revision',calendar.revision,'time_zone',calendar.time_zone,
  'availability',coalesce(calendar.availability,ARRAY[30,30,30,30,30,30,30]),
  'today',to_char(calendar.local_date,'YYYY-MM-DD'));
 IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
  SELECT FROM identity.session s WHERE s.token_hash=public.digest(session_token,'sha256')
   AND s.tenant_id=authority.tenant_id AND s.user_id=authority.learner_id
   AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL
 ) THEN
  RAISE EXCEPTION 'study calendar access is not authorized' USING ERRCODE='42501';
 END IF;
 RETURN answer;
END $f$;

CREATE FUNCTION study_planner.save_calendar(
 session_token text,requested_zone text,requested_availability integer[],expected_revision integer
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE authority record;stored study_planner.calendar_settings%ROWTYPE;normalized_zone text;
 next_revision integer;has_calendar boolean;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,true);
 IF authority.status='restricted' THEN RETURN 'restricted';
 ELSIF authority.status<>'authorized' THEN RETURN 'unauthenticated';END IF;
 normalized_zone:=btrim(requested_zone);
 IF expected_revision IS NULL OR expected_revision<0
  OR NOT study_planner.valid_calendar_zone(normalized_zone)
  OR NOT study_planner.valid_calendar_availability(requested_availability) THEN
  RETURN 'invalid';
 END IF;
 PERFORM pg_advisory_xact_lock(hashtextextended(
  authority.tenant_id::text||':'||authority.learner_id::text,36));
 SELECT calendar.* INTO stored FROM study_planner.calendar_settings calendar
 WHERE calendar.tenant_id=authority.tenant_id AND calendar.learner_id=authority.learner_id
 FOR UPDATE;
 has_calendar:=FOUND;
 IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
  SELECT FROM identity.session s WHERE s.token_hash=public.digest(session_token,'sha256')
   AND s.tenant_id=authority.tenant_id AND s.user_id=authority.learner_id
   AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL
 ) THEN RETURN 'unauthenticated';END IF;
 IF has_calendar THEN
  IF stored.time_zone=normalized_zone AND stored.availability=requested_availability THEN RETURN 'replayed';END IF;
  IF stored.revision<>expected_revision THEN RETURN 'conflict';END IF;
  IF stored.revision=2147483647 THEN RETURN 'invalid';END IF;
  next_revision:=stored.revision+1;
 ELSE
  IF expected_revision<>0 THEN RETURN 'conflict';END IF;
  next_revision:=1;
 END IF;

 BEGIN
  IF has_calendar THEN
   UPDATE study_planner.calendar_settings calendar SET revision=next_revision,
    time_zone=normalized_zone,availability=requested_availability
   WHERE calendar.tenant_id=authority.tenant_id AND calendar.learner_id=authority.learner_id;
  ELSE
   INSERT INTO study_planner.calendar_settings(tenant_id,learner_id,revision,time_zone,availability)
   VALUES(authority.tenant_id,authority.learner_id,next_revision,normalized_zone,requested_availability);
  END IF;
  IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
   SELECT FROM identity.session s WHERE s.token_hash=public.digest(session_token,'sha256')
    AND s.tenant_id=authority.tenant_id AND s.user_id=authority.learner_id
    AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL
  ) THEN RAISE EXCEPTION 'expired session' USING ERRCODE='P0038';END IF;
 EXCEPTION WHEN SQLSTATE 'P0038' THEN RETURN 'unauthenticated';END;
 RETURN 'saved';
END $f$;

REVOKE ALL ON study_planner.calendar_settings FROM PUBLIC;
REVOKE ALL ON FUNCTION study_planner.valid_calendar_availability(integer[]),
 study_planner.valid_calendar_zone(text),study_planner.calendar_snapshot(uuid,uuid,timestamptz),
 study_planner.read_calendar(text),study_planner.save_calendar(text,text,integer[],integer) FROM PUBLIC;

COMMIT;
