BEGIN;

-- Connections the learner makes in the connections graph (ADR 0029): two
-- items of the graph, by their stable ids, stored once per pair in id order.
CREATE TABLE workspace.connection (
    tenant_id uuid NOT NULL DEFAULT current_setting('learning.tenant')::uuid,
    author_id uuid NOT NULL DEFAULT current_setting('learning.user')::uuid,
    source text NOT NULL CHECK (source ~ '^(l:[A-Za-z0-9._-]{1,120}/[A-Za-z0-9._-]{1,120}|[nhqd]:[0-9a-f-]{36})$'),
    target text NOT NULL CHECK (target ~ '^(l:[A-Za-z0-9._-]{1,120}/[A-Za-z0-9._-]{1,120}|[nhqd]:[0-9a-f-]{36})$'),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    CHECK (source < target),
    PRIMARY KEY (tenant_id,author_id,source,target),
    FOREIGN KEY (tenant_id,author_id) REFERENCES identity.membership ON DELETE CASCADE
);

ALTER TABLE workspace.connection ENABLE ROW LEVEL SECURITY;
ALTER TABLE workspace.connection FORCE ROW LEVEL SECURITY;
CREATE POLICY personal_connections ON workspace.connection USING (
    tenant_id = nullif(current_setting('learning.tenant',true),'')::uuid AND
    author_id = nullif(current_setting('learning.user',true),'')::uuid
);

-- Everything the connections graph draws for one learner, in one read: the
-- lessons of active tracks and lessons the learner studied or annotated (in
-- the requested language, at their published revision), notes, highlights,
-- missed questions, drawings, links between notes and the learner's own
-- connections. Texts are cut to what similarity needs.
CREATE FUNCTION workspace.connection_sources(session_token text,requested_locale text)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; answer jsonb;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,false);
 IF authority.status<>'authorized' OR requested_locale NOT IN ('en-US','pt-BR') THEN
  RETURN jsonb_build_object('status',CASE WHEN authority.status='restricted'
   THEN 'restricted' ELSE 'unavailable' END);
 END IF;
 WITH mine AS (SELECT authority.tenant_id AS tenant_id,authority.learner_id AS learner_id),
 notes AS (
  SELECT note.note_id,note.title,left(note.body,4000) AS body,note.edition_id,note.updated_at
  FROM workspace.note AS note,mine
  WHERE (note.tenant_id,note.author_id)=(mine.tenant_id,mine.learner_id)
 ),highlights AS (
  SELECT mark.highlight_id,mark.quote,mark.note,mark.program_id,mark.lesson_id
  FROM workspace.highlight AS mark,mine
  WHERE (mark.tenant_id,mark.learner_id)=(mine.tenant_id,mine.learner_id) AND mark.locale=requested_locale
 ),mistakes AS (
  SELECT entry.entry_id,left(entry.question,600) AS question,entry.program_id,entry.objective_id
  FROM workspace.mistake_entry AS entry,mine
  WHERE (entry.tenant_id,entry.learner_id)=(mine.tenant_id,mine.learner_id)
  ORDER BY entry.saved_at DESC LIMIT 60
 ),touched AS (
  SELECT DISTINCT time.program_id,time.lesson_id FROM workspace.study_time AS time,mine
  WHERE (time.tenant_id,time.learner_id)=(mine.tenant_id,mine.learner_id) AND time.seconds>=60
  UNION SELECT lesson.program_id,lesson.lesson_id FROM notes JOIN content.lesson AS lesson USING (edition_id)
  UNION SELECT program_id,lesson_id FROM highlights
 ),tracked AS (
  SELECT track.program_id FROM workspace.learner_track AS track,mine
  WHERE (track.tenant_id,track.learner_id)=(mine.tenant_id,mine.learner_id) AND track.archived_at IS NULL
 ),lessons AS (
  SELECT lesson.program_id,lesson.lesson_id,lesson.objective_id,lesson.edition_id,lesson.title,
   left(lesson.body,12000) AS body,
   EXISTS(SELECT FROM touched WHERE (touched.program_id,touched.lesson_id)=(lesson.program_id,lesson.lesson_id)) AS studied
  FROM content.published_lesson AS lesson
  WHERE lesson.locale=requested_locale
   AND (lesson.program_id IN (SELECT program_id FROM tracked)
    OR (lesson.program_id,lesson.lesson_id) IN (SELECT program_id,lesson_id FROM touched)
    OR (lesson.program_id,lesson.objective_id) IN (SELECT program_id,objective_id FROM mistakes))
 )
 SELECT jsonb_build_object('status','ok',
  'tracks',(SELECT coalesce(jsonb_agg(DISTINCT program.program_id),'[]'::jsonb)
   FROM catalog.program AS program WHERE program.program_id IN (SELECT program_id FROM lessons)),
  'programs',(SELECT coalesce(jsonb_object_agg(program.program_id,program.name),'{}'::jsonb)
   FROM catalog.program AS program WHERE program.program_id IN (SELECT program_id FROM lessons)),
  'lessons',(SELECT coalesce(jsonb_agg(jsonb_build_object('program',program_id,'lesson',lesson_id,
    'objective',objective_id,'edition',edition_id,'title',title,'body',body,'studied',studied)
    ORDER BY program_id,lesson_id),'[]'::jsonb) FROM lessons),
  'notes',(SELECT coalesce(jsonb_agg(jsonb_build_object('id',note.note_id,'title',note.title,'body',note.body,
    'edition',note.edition_id,'program',lesson.program_id,'lesson',lesson.lesson_id,'lesson_title',lesson.title)
    ORDER BY note.updated_at DESC),'[]'::jsonb)
   FROM notes AS note LEFT JOIN content.lesson AS lesson ON lesson.edition_id=note.edition_id),
  'highlights',(SELECT coalesce(jsonb_agg(jsonb_build_object('id',highlight_id,'quote',quote,'note',note,
    'program',program_id,'lesson',lesson_id)),'[]'::jsonb) FROM highlights),
  'mistakes',(SELECT coalesce(jsonb_agg(jsonb_build_object('id',entry_id,'question',question,
    'program',program_id,'lesson',(SELECT min(lesson.lesson_id) FROM lessons AS lesson
     WHERE (lesson.program_id,lesson.objective_id)=(entry.program_id,entry.objective_id)))),'[]'::jsonb)
   FROM mistakes AS entry),
  'drawings',(SELECT coalesce(jsonb_agg(jsonb_build_object('id',drawing.drawing_id,'title',drawing.title,
    'provider',drawing.provider)),'[]'::jsonb)
   FROM workspace.drawing AS drawing,mine WHERE (drawing.tenant_id,drawing.author_id)=(mine.tenant_id,mine.learner_id)),
  'note_links',(SELECT coalesce(jsonb_agg(jsonb_build_array('n:'||link.source_note_id,'n:'||link.target_note_id)),'[]'::jsonb)
   FROM workspace.note_link AS link,mine WHERE (link.tenant_id,link.author_id)=(mine.tenant_id,mine.learner_id)),
  'connections',(SELECT coalesce(jsonb_agg(jsonb_build_array(connection.source,connection.target)),'[]'::jsonb)
   FROM workspace.connection AS connection,mine
   WHERE (connection.tenant_id,connection.author_id)=(mine.tenant_id,mine.learner_id)))
 INTO answer;
 RETURN answer;
END
$function$;
REVOKE ALL ON FUNCTION workspace.connection_sources(text,text) FROM PUBLIC;

COMMIT;
