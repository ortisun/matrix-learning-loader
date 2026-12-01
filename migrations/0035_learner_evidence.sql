BEGIN;

CREATE SCHEMA analytics;

CREATE FUNCTION analytics.safe_u32(value jsonb)
RETURNS bigint LANGUAGE sql IMMUTABLE PARALLEL SAFE SET search_path=pg_catalog,pg_temp AS $f$
 SELECT CASE WHEN jsonb_typeof(value)='number' THEN
  CASE WHEN value#>>'{}'~'^(0|[1-9][0-9]{0,9})$' THEN
   CASE WHEN (value#>>'{}')::numeric<=4294967295 THEN (value#>>'{}')::bigint END
  END
 END
$f$;

CREATE FUNCTION analytics.owned_scopes(owner_tenant uuid,owner_learner uuid)
RETURNS TABLE(program_id uuid,version text,title text)
LANGUAGE sql STABLE SECURITY INVOKER SET search_path=pg_catalog,pg_temp AS $f$
 SELECT DISTINCT p.public_id,scope.version,p.name
 FROM (
  SELECT a.program_id,a.curriculum_version AS version
  FROM assessment.attempt a JOIN assessment.response r ON r.attempt_id=a.id
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner
  UNION
  SELECT b.program_id,b.curriculum_version
  FROM examination.attempt a JOIN examination.blueprint b ON b.id=a.blueprint_id
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner AND a.state='submitted'
  UNION
  SELECT l.program_id,l.curriculum_version
  FROM simulation.attempt a JOIN simulation.submission s ON s.attempt_id=a.id
  JOIN content.lesson l ON l.edition_id=a.edition_id
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner AND a.state='completed'
  UNION
  SELECT l.program_id,l.curriculum_version
  FROM memory.card c JOIN content.lesson l ON l.edition_id=c.edition_id
  WHERE c.tenant_id=owner_tenant AND c.learner_id=owner_learner
  UNION
  SELECT e.program_id,e.curriculum_version
  FROM memory.card c JOIN workspace.mistake_entry e ON e.entry_id=c.mistake_entry_id
  WHERE c.tenant_id=owner_tenant AND c.learner_id=owner_learner
 ) scope JOIN catalog.program p ON p.program_id=scope.program_id
 WHERE p.public_id IS NOT NULL
$f$;

CREATE FUNCTION analytics.evidence_projection(
 owner_tenant uuid,owner_learner uuid,filter_program uuid,filter_version text,
 as_of timestamptz,window_days integer
)
RETURNS jsonb LANGUAGE plpgsql STABLE SECURITY INVOKER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE cutoff timestamptz;scopes jsonb;practice jsonb;exam jsonb;practical jsonb;
 recall jsonb;recent jsonb;recurring jsonb;answer jsonb;
BEGIN
 SELECT coalesce(jsonb_agg(jsonb_build_object('program_id',s.program_id,'version',s.version,'title',s.title)
  ORDER BY s.title COLLATE "C",s.version COLLATE "C",s.program_id),'[]'::jsonb)
 INTO scopes FROM analytics.owned_scopes(owner_tenant,owner_learner) s;
 IF filter_program IS NOT NULL AND NOT EXISTS(
  SELECT FROM analytics.owned_scopes(owner_tenant,owner_learner) s
  WHERE s.program_id=filter_program AND s.version=filter_version
 ) THEN
  RETURN NULL;
 END IF;
 cutoff:=as_of-make_interval(days=>window_days);

 SELECT jsonb_build_object('attempts',count(*),'earned',coalesce(sum(score),0),'possible',coalesce(sum(maximum),0))
 INTO practice FROM (
  SELECT analytics.safe_u32(r.result->'score') score,analytics.safe_u32(r.result->'maximum') maximum
  FROM assessment.attempt a JOIN assessment.response r ON r.attempt_id=a.id
  JOIN catalog.program p ON p.program_id=a.program_id
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner
   AND r.responded_at>=cutoff AND r.responded_at<=as_of
   AND (filter_program IS NULL OR (p.public_id=filter_program AND a.curriculum_version=filter_version))
 ) x WHERE score IS NOT NULL AND maximum IS NOT NULL AND maximum>0 AND score<=maximum;

 SELECT jsonb_build_object('attempts',count(*),'earned',coalesce(sum(score),0),'possible',coalesce(sum(maximum),0))
 INTO exam FROM (
  SELECT analytics.safe_u32(a.result->'score') score,analytics.safe_u32(a.result->'maximum') maximum
  FROM examination.attempt a JOIN examination.blueprint b ON b.id=a.blueprint_id
  JOIN catalog.program p ON p.program_id=b.program_id
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner AND a.state='submitted'
   AND a.submitted_at>=cutoff AND a.submitted_at<=as_of
   AND (filter_program IS NULL OR (p.public_id=filter_program AND b.curriculum_version=filter_version))
 ) x WHERE score IS NOT NULL AND maximum IS NOT NULL AND maximum>0 AND score<=maximum;

 SELECT jsonb_build_object('attempts',count(*),'earned',coalesce(sum(score),0),'possible',coalesce(sum(maximum),0))
 INTO practical FROM (
  SELECT analytics.safe_u32(a.result->'score') score,analytics.safe_u32(a.result->'maximum') maximum
  FROM simulation.attempt a JOIN simulation.submission s ON s.attempt_id=a.id
  JOIN content.lesson l ON l.edition_id=a.edition_id JOIN catalog.program p ON p.program_id=l.program_id
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner AND a.state='completed'
   AND s.sealed_at>=cutoff AND s.sealed_at<=as_of
   AND (filter_program IS NULL OR (p.public_id=filter_program AND l.curriculum_version=filter_version))
 ) x WHERE score IS NOT NULL AND maximum IS NOT NULL AND maximum>0 AND score<=maximum;

 WITH scoped_cards AS (
  SELECT c.id,c.created_at,coalesce(l.program_id,e.program_id) program_id,
   coalesce(l.curriculum_version,e.curriculum_version) version
  FROM memory.card c LEFT JOIN content.lesson l ON l.edition_id=c.edition_id
  LEFT JOIN workspace.mistake_entry e ON e.entry_id=c.mistake_entry_id
  WHERE c.tenant_id=owner_tenant AND c.learner_id=owner_learner
 ),chosen AS (
  SELECT c.* FROM scoped_cards c JOIN catalog.program p ON p.program_id=c.program_id
  WHERE filter_program IS NULL OR (p.public_id=filter_program AND c.version=filter_version)
 ),latest AS (
  SELECT c.id,c.created_at,r.due_at FROM chosen c LEFT JOIN LATERAL(
   SELECT review.due_at FROM memory.review review WHERE review.card_id=c.id
   ORDER BY review.sequence DESC LIMIT 1
  ) r ON true
 )
 SELECT jsonb_build_object(
  'reviews',(SELECT count(*) FROM memory.review r JOIN chosen c ON c.id=r.card_id
             WHERE r.reviewed_at>=cutoff AND r.reviewed_at<=as_of),
  'again',(SELECT count(*) FROM memory.review r JOIN chosen c ON c.id=r.card_id
           WHERE r.reviewed_at>=cutoff AND r.reviewed_at<=as_of AND r.rating=1),
  'due',(SELECT count(*) FROM latest WHERE coalesce(due_at,created_at)<=as_of)
 ) INTO recall;

 WITH events AS (
  SELECT 'practice'::text kind,a.id,a.locale,i.stem title,r.responded_at happened,
   analytics.safe_u32(r.result->'score') earned,analytics.safe_u32(r.result->'maximum') possible,
   p.public_id program,a.curriculum_version version
  FROM assessment.attempt a JOIN assessment.response r ON r.attempt_id=a.id
  JOIN assessment.item_version i USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
  JOIN catalog.program p ON p.program_id=a.program_id
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner
  UNION ALL
  SELECT 'exam',a.id,a.locale,a.title,a.submitted_at,analytics.safe_u32(a.result->'score'),
   analytics.safe_u32(a.result->'maximum'),p.public_id,b.curriculum_version
  FROM examination.attempt a JOIN examination.blueprint b ON b.id=a.blueprint_id
  JOIN catalog.program p ON p.program_id=b.program_id
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner AND a.state='submitted'
  UNION ALL
  SELECT 'lab',a.id,l.locale,a.specification->>'title',s.sealed_at,analytics.safe_u32(a.result->'score'),
   analytics.safe_u32(a.result->'maximum'),p.public_id,l.curriculum_version
  FROM simulation.attempt a JOIN simulation.submission s ON s.attempt_id=a.id
  JOIN content.lesson l ON l.edition_id=a.edition_id JOIN catalog.program p ON p.program_id=l.program_id
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner AND a.state='completed'
 ),valid AS (
  SELECT * FROM events WHERE happened>=cutoff AND happened<=as_of
   AND earned IS NOT NULL AND possible IS NOT NULL AND possible>0 AND earned<=possible
   AND (filter_program IS NULL OR (program=filter_program AND version=filter_version))
  ORDER BY happened DESC,kind,id LIMIT 8
 )
 SELECT coalesce(jsonb_agg(jsonb_build_object('kind',kind,'id',id,'locale',locale,'title',title,
  'date',to_char(happened AT TIME ZONE 'UTC','YYYY-MM-DD'),'earned',earned,'possible',possible)
  ORDER BY happened DESC,kind,id),'[]'::jsonb) INTO recent FROM valid;

 WITH events AS (
  SELECT 'practice'::text kind,jsonb_build_array(a.program_id,a.curriculum_version,a.objective_id,a.item_id,a.revision,a.locale,i.policy)::text group_key,
   a.id,r.responded_at happened,a.locale,i.stem title,a.objective_id objective,NULL::text detail,NULL::integer ordinal,
   analytics.safe_u32(r.result->'score')<analytics.safe_u32(r.result->'maximum') missed,
   p.public_id program,a.curriculum_version version
  FROM assessment.attempt a JOIN assessment.response r ON r.attempt_id=a.id
  JOIN assessment.item_version i USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
  JOIN catalog.program p ON p.program_id=a.program_id
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner
   AND analytics.safe_u32(r.result->'score') IS NOT NULL AND analytics.safe_u32(r.result->'maximum') IS NOT NULL
   AND analytics.safe_u32(r.result->'maximum')>0
   AND analytics.safe_u32(r.result->'score')<=analytics.safe_u32(r.result->'maximum')
  UNION ALL
  SELECT 'exam',jsonb_build_array(b.program_id,b.curriculum_version,s.item_uuid,s.prompt_revision,a.locale,a.scoring_policy,a.access_profile)::text,
   a.id,a.submitted_at,a.locale,s.stem,v.objective_id,NULL::text,s.ordinal,
   analytics.safe_u32(item.value->'earned')<1,p.public_id,b.curriculum_version
  FROM examination.attempt a JOIN examination.blueprint b ON b.id=a.blueprint_id
  JOIN catalog.program p ON p.program_id=b.program_id JOIN examination.attempt_item s ON s.attempt_id=a.id
  JOIN assessment.item_version v ON v.item_uuid=s.item_uuid
  CROSS JOIN LATERAL(SELECT value FROM jsonb_array_elements(
   CASE WHEN jsonb_typeof(a.result->'items')='array' THEN a.result->'items' ELSE '[]'::jsonb END
  ) raw(value) WHERE analytics.safe_u32(value->'ordinal')=s.ordinal LIMIT 1) item
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner AND a.state='submitted'
   AND jsonb_typeof(item.value->'selected')='string'
   AND analytics.safe_u32(item.value->'earned') IS NOT NULL AND analytics.safe_u32(item.value->'earned')<=1
  UNION ALL
  SELECT 'lab',jsonb_build_array(l.program_id,l.curriculum_version,l.objective_id,a.scenario_id,
    s.evidence->>'fingerprint',a.result->>'evaluator',criterion.ordinality,
    criterion.value->>'path',analytics.safe_u32(criterion.value->'possible'))::text,
   a.id,s.sealed_at,l.locale,a.specification->>'title',l.objective_id,criterion.value->>'path',criterion.ordinality::integer,
   analytics.safe_u32(criterion.value->'earned')<analytics.safe_u32(criterion.value->'possible'),p.public_id,l.curriculum_version
  FROM simulation.attempt a JOIN simulation.submission s ON s.attempt_id=a.id
  JOIN content.lesson l ON l.edition_id=a.edition_id JOIN catalog.program p ON p.program_id=l.program_id
  CROSS JOIN LATERAL jsonb_array_elements(CASE WHEN jsonb_typeof(a.result->'criteria')='array' THEN a.result->'criteria' ELSE '[]' END)
   WITH ORDINALITY criterion(value,ordinality)
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner AND a.state='completed'
   AND jsonb_typeof(criterion.value->'path')='string'
   AND octet_length(criterion.value->>'path') BETWEEN 1 AND 1024
   AND criterion.value->>'path'=btrim(criterion.value->>'path')
   AND jsonb_typeof(s.evidence->'fingerprint')='string' AND s.evidence->>'fingerprint'~'^[0-9a-f]{64}$'
   AND jsonb_typeof(a.result->'evaluator')='string' AND length(a.result->>'evaluator') BETWEEN 1 AND 128
   AND analytics.safe_u32(criterion.value->'earned') IS NOT NULL
   AND analytics.safe_u32(criterion.value->'possible') IS NOT NULL
   AND analytics.safe_u32(criterion.value->'possible')>0
   AND analytics.safe_u32(criterion.value->'earned')<=analytics.safe_u32(criterion.value->'possible')
 ),filtered AS (
  SELECT * FROM events WHERE missed IS NOT NULL AND happened>=cutoff AND happened<=as_of
   AND (filter_program IS NULL OR (program=filter_program AND version=filter_version))
 ),grouped AS (
  SELECT kind,group_key,count(*) attempts,count(*) FILTER(WHERE missed) misses,
   (array_agg(id ORDER BY happened DESC,id DESC) FILTER(WHERE missed))[1] id,
   (array_agg(locale ORDER BY happened DESC,id DESC) FILTER(WHERE missed))[1] locale,
   (array_agg(title ORDER BY happened DESC,id DESC) FILTER(WHERE missed))[1] title,
   (array_agg(happened ORDER BY happened DESC,id DESC) FILTER(WHERE missed))[1] happened,
   (array_agg(objective ORDER BY happened DESC,id DESC) FILTER(WHERE missed))[1] objective,
   (array_agg(detail ORDER BY happened DESC,id DESC) FILTER(WHERE missed))[1] detail,
   (array_agg(ordinal ORDER BY happened DESC,id DESC) FILTER(WHERE missed))[1] ordinal
  FROM filtered GROUP BY kind,group_key HAVING count(*) FILTER(WHERE missed)>=2
 ),limited AS (
  SELECT * FROM grouped ORDER BY misses DESC,attempts DESC,happened DESC,kind,group_key LIMIT 8
 )
 SELECT coalesce(jsonb_agg(jsonb_build_object('kind',kind,'id',id,'locale',locale,'title',title,
  'date',to_char(happened AT TIME ZONE 'UTC','YYYY-MM-DD'),'objective',objective,'detail',detail,
  'ordinal',ordinal,'misses',misses,'attempts',attempts)
  ORDER BY misses DESC,attempts DESC,happened DESC,kind,group_key),'[]'::jsonb) INTO recurring FROM limited;

 answer:=jsonb_build_object('scopes',scopes,'practice',practice,'exam',exam,'practical',practical,
  'recall',recall,'recent',recent,'recurring',recurring);
 RETURN answer;
END $f$;

CREATE FUNCTION analytics.learner_evidence(
 session_token text,filter_program uuid,filter_version text,window_days integer
)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE auth record;answer jsonb;as_of timestamptz;
BEGIN
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,false);
 IF auth.status<>'authorized' THEN
  RAISE EXCEPTION 'learner evidence access is not authorized' USING ERRCODE='42501';
 END IF;
 IF window_days IS NULL OR window_days NOT IN (7,30,90)
  OR (filter_program IS NULL)<>(filter_version IS NULL)
  OR (filter_version IS NOT NULL AND length(btrim(filter_version))<1) THEN
  RAISE EXCEPTION 'invalid learner evidence filter' USING ERRCODE='22023';
 END IF;
 as_of:=clock_timestamp();
 SELECT analytics.evidence_projection(auth.tenant_id,auth.learner_id,filter_program,
  filter_version,as_of,window_days) INTO answer;
 IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session s
  WHERE s.token_hash=public.digest(session_token,'sha256') AND s.tenant_id=auth.tenant_id
   AND s.user_id=auth.learner_id AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL) THEN
  RAISE EXCEPTION 'learner evidence access is not authorized' USING ERRCODE='42501';
 END IF;
 RETURN answer;
END $f$;

REVOKE ALL ON SCHEMA analytics FROM PUBLIC;
REVOKE ALL ON FUNCTION analytics.safe_u32(jsonb),analytics.owned_scopes(uuid,uuid),
 analytics.evidence_projection(uuid,uuid,uuid,text,timestamptz,integer),
 analytics.learner_evidence(text,uuid,text,integer) FROM PUBLIC;

COMMIT;
