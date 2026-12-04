BEGIN;

-- ADR 0022: the AI agents page and the teaching coach. The coach reads only
-- the learner's own evidence, can be switched off, and keeps the learner's
-- decisions about its suggestions and the profile facts they hide.
CREATE TABLE workspace.coach_setting (
 tenant_id uuid NOT NULL,
 learner_id uuid NOT NULL,
 enabled boolean NOT NULL,
 updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 PRIMARY KEY(tenant_id,learner_id),
 FOREIGN KEY(tenant_id,learner_id) REFERENCES identity.membership(tenant_id,user_id) ON DELETE CASCADE
);

CREATE TABLE workspace.coach_decision (
 tenant_id uuid NOT NULL,
 learner_id uuid NOT NULL,
 insight_key text NOT NULL CHECK(insight_key ~ '^repeated-mistakes:[0-9a-f-]{36}:[^:]{1,64}:[^:]{1,128}$'),
 decision text NOT NULL CHECK(decision IN ('applied','dismissed')),
 decided_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 PRIMARY KEY(tenant_id,learner_id,insight_key),
 FOREIGN KEY(tenant_id,learner_id) REFERENCES identity.membership(tenant_id,user_id) ON DELETE CASCADE
);

CREATE TABLE workspace.coach_hidden_fact (
 tenant_id uuid NOT NULL,
 learner_id uuid NOT NULL,
 fact_key text NOT NULL CHECK(fact_key IN ('session-length','best-hours','images')),
 hidden_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 PRIMARY KEY(tenant_id,learner_id,fact_key),
 FOREIGN KEY(tenant_id,learner_id) REFERENCES identity.membership(tenant_id,user_id) ON DELETE CASCADE
);
REVOKE ALL ON workspace.coach_setting,workspace.coach_decision,workspace.coach_hidden_fact FROM PUBLIC;

-- Everything the agents page shows. The coach's evidence is gathered only
-- while the coach is enabled; the rules that read it live in
-- learning_domain::coach.
CREATE FUNCTION workspace.agents_overview(session_token text,requested_locale text)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; enabled boolean; zone text; evidence jsonb:='{}'::jsonb; answer jsonb;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,false);
 IF authority.status='restricted' THEN RETURN jsonb_build_object('status','restricted'); END IF;
 IF authority.status<>'authorized' OR requested_locale IS NULL
  OR requested_locale NOT IN ('en-US','pt-BR') THEN
  RETURN jsonb_build_object('status','unauthenticated');
 END IF;
 PERFORM set_config('learning.tenant',authority.tenant_id::text,true),
  set_config('learning.user',authority.learner_id::text,true);
 SELECT setting.enabled INTO enabled FROM workspace.coach_setting AS setting
 WHERE (setting.tenant_id,setting.learner_id)=(authority.tenant_id,authority.learner_id);
 enabled:=coalesce(enabled,true);
 SELECT calendar.time_zone INTO zone FROM study_planner.calendar_settings AS calendar
 WHERE (calendar.tenant_id,calendar.learner_id)=(authority.tenant_id,authority.learner_id);
 zone:=coalesce(zone,'UTC');

 IF enabled THEN
  WITH wrong AS (
   SELECT item.program_id,item.curriculum_version,item.objective_id
   FROM assessment.question_notebook_item AS item
   JOIN assessment.question_notebook AS owner USING(notebook_id)
   WHERE (owner.tenant_id,owner.learner_id)=(authority.tenant_id,authority.learner_id)
    AND item.outcome='wrong' AND item.answered_at>clock_timestamp()-interval '14 days'
   UNION ALL
   SELECT attempt.program_id,attempt.curriculum_version,attempt.objective_id
   FROM assessment.attempt AS attempt
   JOIN assessment.response AS response ON response.attempt_id=attempt.id
   WHERE (attempt.tenant_id,attempt.learner_id)=(authority.tenant_id,authority.learner_id)
    AND response.result->>'score'='0' AND response.responded_at>clock_timestamp()-interval '14 days'
  ),topics AS (
   SELECT wrong.program_id,wrong.curriculum_version,wrong.objective_id,count(*) AS wrong
   FROM wrong GROUP BY 1,2,3
  ),reviews AS (
   SELECT review.reviewed_at,review.rating>1 AS recalled,
    EXISTS(SELECT FROM memory.visual_card AS visual WHERE visual.card_id=card.id) AS image,
    review.reviewed_at-lag(review.reviewed_at) OVER (ORDER BY review.reviewed_at) AS gap
   FROM memory.review AS review JOIN memory.card AS card ON card.id=review.card_id
   WHERE (card.tenant_id,card.learner_id)=(authority.tenant_id,authority.learner_id)
    AND review.reviewed_at>clock_timestamp()-interval '90 days'
  ),sessions AS (
   SELECT reviews.*,count(*) FILTER (WHERE gap IS NULL OR gap>interval '30 minutes')
     OVER (ORDER BY reviewed_at) AS session
   FROM reviews
  ),timed AS (
   SELECT sessions.*,reviewed_at-min(reviewed_at) OVER (PARTITION BY session) AS into_session,
    (extract(hour FROM reviewed_at AT TIME ZONE zone)::integer/2)*2 AS window_start
   FROM sessions
  )
  SELECT jsonb_build_object(
   'mistakes',(SELECT coalesce(jsonb_agg(jsonb_build_object(
     'program',listed.public_id,'version',topics.curriculum_version,'objective',topics.objective_id,
     'title',coalesce(objective.competency,topics.objective_id),'wrong',topics.wrong,
     'items',(SELECT count(*) FROM assessment.approved_prompt AS prompt
      WHERE (prompt.program_id,prompt.curriculum_version,prompt.objective_id)
       =(topics.program_id,topics.curriculum_version,topics.objective_id)
       AND prompt.locale=requested_locale),
     'lesson',(SELECT lesson.edition_id FROM content.published_lesson AS lesson
      WHERE (lesson.program_id,lesson.curriculum_version,lesson.objective_id)
       =(topics.program_id,topics.curriculum_version,topics.objective_id)
       AND lesson.locale=requested_locale ORDER BY lesson.lesson_id LIMIT 1))
     ORDER BY topics.wrong DESC),'[]'::jsonb)
    FROM topics JOIN catalog.program AS listed ON listed.program_id=topics.program_id
    LEFT JOIN curriculum.objective AS objective
     ON (objective.program_id,objective.version,objective.objective_id)
      =(topics.program_id,topics.curriculum_version,topics.objective_id)),
   'early',(SELECT jsonb_build_object('reviews',count(*),'recalled',count(*) FILTER (WHERE recalled))
    FROM timed WHERE into_session<interval '40 minutes'),
   'late',(SELECT jsonb_build_object('reviews',count(*),'recalled',count(*) FILTER (WHERE recalled))
    FROM timed WHERE into_session>=interval '40 minutes'),
   'hours',(SELECT coalesce(jsonb_agg(jsonb_build_object('from',window_start,'reviews',reviews,'recalled',recalled)
     ORDER BY window_start),'[]'::jsonb)
    FROM (SELECT window_start,count(*) AS reviews,count(*) FILTER (WHERE recalled) AS recalled
     FROM timed GROUP BY window_start) AS windows),
   'image',(SELECT jsonb_build_object('reviews',count(*),'recalled',count(*) FILTER (WHERE recalled))
    FROM timed WHERE image),
   'text',(SELECT jsonb_build_object('reviews',count(*),'recalled',count(*) FILTER (WHERE recalled))
    FROM timed WHERE NOT image))
  INTO evidence;
 END IF;

 SELECT jsonb_build_object('status','ok','coach_enabled',enabled,'time_zone',zone,
  'evidence',evidence,
  'decisions',(SELECT coalesce(jsonb_agg(jsonb_build_object('key',decision.insight_key,
    'decision',decision.decision,'decided_at',decision.decided_at)),'[]'::jsonb)
   FROM workspace.coach_decision AS decision
   WHERE (decision.tenant_id,decision.learner_id)=(authority.tenant_id,authority.learner_id)
    AND (decision.decision='applied' OR decision.decided_at>clock_timestamp()-interval '14 days')),
  'hidden_facts',(SELECT coalesce(jsonb_agg(hidden.fact_key ORDER BY hidden.fact_key),'[]'::jsonb)
   FROM workspace.coach_hidden_fact AS hidden
   WHERE (hidden.tenant_id,hidden.learner_id)=(authority.tenant_id,authority.learner_id)),
  'drafts',(SELECT jsonb_build_object(
    'completed',count(*) FILTER (WHERE job.state='completed'),
    'running',count(*) FILTER (WHERE job.state IN ('queued','leased')))
   FROM retrieval.generation_job AS job
   WHERE (job.tenant_id,job.learner_id)=(authority.tenant_id,authority.learner_id)),
  'plan',(SELECT jsonb_build_object('program',listed.name,'version',plan.curriculum_version)
   FROM study_planner.preference AS plan JOIN catalog.program AS listed ON listed.program_id=plan.program_id
   WHERE (plan.tenant_id,plan.learner_id)=(authority.tenant_id,authority.learner_id)),
  'weekly_hours',(SELECT sum(track.weekly_hours) FROM workspace.learner_track AS track
   WHERE (track.tenant_id,track.learner_id)=(authority.tenant_id,authority.learner_id)
    AND track.archived_at IS NULL),
  'activity',(SELECT coalesce(jsonb_agg(event ORDER BY (event->>'at')::timestamptz DESC),'[]'::jsonb)
   FROM (SELECT event FROM (
     SELECT jsonb_build_object('at',job.finished_at,'kind','draft','state',job.state) AS event
     FROM retrieval.generation_job AS job
     WHERE (job.tenant_id,job.learner_id)=(authority.tenant_id,authority.learner_id)
      AND job.finished_at IS NOT NULL
     UNION ALL
     SELECT jsonb_build_object('at',decision.decided_at,'kind','coach','state',decision.decision,
      'subject',coalesce(objective.competency,split_part(decision.insight_key,':',4)))
     FROM workspace.coach_decision AS decision
     LEFT JOIN catalog.program AS listed
      ON listed.public_id::text=split_part(decision.insight_key,':',2)
     LEFT JOIN curriculum.objective AS objective
      ON objective.program_id=listed.program_id
       AND objective.version=split_part(decision.insight_key,':',3)
       AND objective.objective_id=split_part(decision.insight_key,':',4)
     WHERE (decision.tenant_id,decision.learner_id)=(authority.tenant_id,authority.learner_id)
     UNION ALL
     SELECT jsonb_build_object('at',notebook.created_at,'kind','notebook','subject',notebook.title)
     FROM assessment.question_notebook AS notebook
     WHERE (notebook.tenant_id,notebook.learner_id)=(authority.tenant_id,authority.learner_id)
    ) AS events ORDER BY (event->>'at')::timestamptz DESC LIMIT 8) AS recent))
 INTO answer;
 RETURN answer;
END
$function$;

CREATE FUNCTION workspace.decide_coach_insight(session_token text,requested_key text,requested_decision text)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,true);
 IF authority.status='restricted' THEN RETURN 'restricted'; END IF;
 IF authority.status<>'authorized' THEN RETURN 'unauthenticated'; END IF;
 IF requested_decision IS NULL OR requested_decision NOT IN ('applied','dismissed')
  OR requested_key IS NULL
  OR requested_key !~ '^repeated-mistakes:[0-9a-f-]{36}:[^:]{1,64}:[^:]{1,128}$' THEN
  RETURN 'invalid';
 END IF;
 INSERT INTO workspace.coach_decision(tenant_id,learner_id,insight_key,decision)
 VALUES(authority.tenant_id,authority.learner_id,requested_key,requested_decision)
 ON CONFLICT(tenant_id,learner_id,insight_key) DO UPDATE
  SET decision=excluded.decision,decided_at=clock_timestamp();
 RETURN 'recorded';
END
$function$;

CREATE FUNCTION workspace.set_coach_fact_hidden(session_token text,requested_fact text,hidden boolean)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,true);
 IF authority.status='restricted' THEN RETURN 'restricted'; END IF;
 IF authority.status<>'authorized' THEN RETURN 'unauthenticated'; END IF;
 IF hidden IS NULL OR requested_fact IS NULL
  OR requested_fact NOT IN ('session-length','best-hours','images') THEN
  RETURN 'invalid';
 END IF;
 IF hidden THEN
  INSERT INTO workspace.coach_hidden_fact(tenant_id,learner_id,fact_key)
  VALUES(authority.tenant_id,authority.learner_id,requested_fact) ON CONFLICT DO NOTHING;
 ELSE
  DELETE FROM workspace.coach_hidden_fact
  WHERE (tenant_id,learner_id,fact_key)=(authority.tenant_id,authority.learner_id,requested_fact);
 END IF;
 RETURN 'recorded';
END
$function$;

-- Switching the coach off stops it reading the learner's evidence and
-- forgets its decisions and hidden facts.
CREATE FUNCTION workspace.set_coach_enabled(session_token text,requested_enabled boolean)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,true);
 IF authority.status='restricted' THEN RETURN 'restricted'; END IF;
 IF authority.status<>'authorized' THEN RETURN 'unauthenticated'; END IF;
 IF requested_enabled IS NULL THEN RETURN 'invalid'; END IF;
 INSERT INTO workspace.coach_setting(tenant_id,learner_id,enabled)
 VALUES(authority.tenant_id,authority.learner_id,requested_enabled)
 ON CONFLICT(tenant_id,learner_id) DO UPDATE SET enabled=excluded.enabled,updated_at=clock_timestamp();
 IF NOT requested_enabled THEN
  DELETE FROM workspace.coach_decision
  WHERE (tenant_id,learner_id)=(authority.tenant_id,authority.learner_id);
  DELETE FROM workspace.coach_hidden_fact
  WHERE (tenant_id,learner_id)=(authority.tenant_id,authority.learner_id);
 END IF;
 RETURN 'recorded';
END
$function$;

REVOKE ALL ON FUNCTION
 workspace.agents_overview(text,text),
 workspace.decide_coach_insight(text,text,text),
 workspace.set_coach_fact_hidden(text,text,boolean),
 workspace.set_coach_enabled(text,boolean)
FROM PUBLIC;

COMMIT;
