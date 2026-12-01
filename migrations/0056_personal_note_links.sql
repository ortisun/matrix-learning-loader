BEGIN;

-- Keep ownership in both foreign keys so a relationship can never cross a
-- tenant or author boundary, even when a caller already knows both note IDs.
ALTER TABLE workspace.note
ADD CONSTRAINT note_owner_identity UNIQUE(tenant_id,author_id,note_id);

CREATE TABLE workspace.note_link(
 id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
 tenant_id uuid NOT NULL,
 author_id uuid NOT NULL,
 source_note_id uuid NOT NULL,
 target_note_id uuid NOT NULL,
 kind text NOT NULL CHECK(kind IN ('related_to','explains','contrasts_with')),
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 FOREIGN KEY(tenant_id,author_id,source_note_id)
  REFERENCES workspace.note(tenant_id,author_id,note_id) ON DELETE CASCADE,
 FOREIGN KEY(tenant_id,author_id,target_note_id)
  REFERENCES workspace.note(tenant_id,author_id,note_id) ON DELETE CASCADE,
 CHECK(source_note_id<>target_note_id),
 UNIQUE(tenant_id,author_id,source_note_id,target_note_id,kind)
);

ALTER TABLE workspace.note_link ENABLE ROW LEVEL SECURITY;
ALTER TABLE workspace.note_link FORCE ROW LEVEL SECURITY;
CREATE POLICY own_note_links ON workspace.note_link
USING(
 tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid
 AND author_id=nullif(current_setting('learning.user',true),'')::uuid
)
WITH CHECK(
 tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid
 AND author_id=nullif(current_setting('learning.user',true),'')::uuid
);

-- Graph consumers need only the approved lesson label and never note bodies.
-- security_invoker preserves workspace.note RLS at the point of use.
CREATE VIEW workspace.personal_graph_note
WITH (security_invoker=true,security_barrier=true) AS
SELECT note.note_id,note.tenant_id,note.author_id,note.edition_id,
       approved.locale,approved.title
FROM workspace.note note
JOIN content.approved_edition approved USING(edition_id);

CREATE FUNCTION workspace.list_personal_notes(
 session_token text,note_query text,after_note uuid,excluded_note uuid,page_limit integer
)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
 authority record;
 notes jsonb;
 next_note uuid;
BEGIN
 SELECT * INTO STRICT authority
 FROM workspace.mistake_authority(session_token,false);
 IF authority.status='unauthenticated' THEN
  RETURN pg_catalog.jsonb_build_object('status','unauthenticated');
 ELSIF authority.status='restricted' THEN
  RETURN pg_catalog.jsonb_build_object('status','restricted');
 END IF;
 IF note_query IS NULL OR length(note_query)>100
  OR page_limit IS NULL OR page_limit NOT BETWEEN 1 AND 50 THEN
  RETURN pg_catalog.jsonb_build_object('status','invalid');
 END IF;

 WITH page AS MATERIALIZED(
  SELECT visible.note_id,visible.title,visible.edition_id,visible.locale
  FROM workspace.personal_graph_note visible
  WHERE visible.tenant_id=authority.tenant_id
   AND visible.author_id=authority.learner_id
   AND (after_note IS NULL OR visible.note_id>after_note)
   AND (excluded_note IS NULL OR visible.note_id<>excluded_note)
   AND pg_catalog.strpos(pg_catalog.lower(visible.title),pg_catalog.lower(note_query))>0
  ORDER BY visible.note_id
  LIMIT page_limit+1
 )
 SELECT coalesce((
          SELECT pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
                   'id',returned.note_id,
                   'title',returned.title,
                   'edition_id',returned.edition_id,
                   'locale',returned.locale
                 ) ORDER BY returned.note_id)
          FROM (
           SELECT candidate.* FROM page candidate
           ORDER BY candidate.note_id LIMIT page_limit
          ) returned
        ),'[]'::jsonb),
        CASE WHEN (SELECT count(*) FROM page)>page_limit THEN (
         SELECT candidate.note_id FROM page candidate
         ORDER BY candidate.note_id OFFSET page_limit-1 LIMIT 1
        ) ELSE NULL::uuid END
 INTO notes,next_note;

 IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
  SELECT FROM identity.session active_session
  WHERE active_session.token_hash=public.digest(session_token,'sha256')
   AND active_session.tenant_id=authority.tenant_id
   AND active_session.user_id=authority.learner_id
   AND active_session.expires_at>clock_timestamp()
   AND active_session.revoked_at IS NULL
 ) THEN
  RETURN pg_catalog.jsonb_build_object('status','unauthenticated');
 END IF;
 RETURN pg_catalog.jsonb_build_object(
  'status','found','notes',notes,'next',next_note
 );
END
$function$;

CREATE FUNCTION workspace.create_personal_note_link(
 session_token text,from_note uuid,to_note uuid,requested_kind text
)
RETURNS text
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
 authority record;
 locked_notes integer;
 inserted_link uuid;
 outcome text;
BEGIN
 SELECT * INTO STRICT authority
 FROM workspace.mistake_authority(session_token,true);
 IF authority.status='unauthenticated' THEN RETURN 'unauthenticated';
 ELSIF authority.status='restricted' THEN RETURN 'restricted';
 END IF;
 IF from_note IS NULL OR to_note IS NULL OR from_note=to_note
  OR requested_kind IS NULL
  OR requested_kind NOT IN ('related_to','explains','contrasts_with') THEN
  RETURN 'invalid';
 END IF;

 -- Stable endpoint order prevents opposing link requests from deadlocking.
 PERFORM note.note_id
 FROM workspace.note note
 JOIN content.approved_edition approved USING(edition_id)
 WHERE note.tenant_id=authority.tenant_id
  AND note.author_id=authority.learner_id
  AND note.note_id IN (from_note,to_note)
 ORDER BY note.note_id
 FOR KEY SHARE OF note;
 GET DIAGNOSTICS locked_notes=ROW_COUNT;
 IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
  SELECT FROM identity.session active_session
  WHERE active_session.token_hash=public.digest(session_token,'sha256')
   AND active_session.tenant_id=authority.tenant_id
   AND active_session.user_id=authority.learner_id
   AND active_session.expires_at>clock_timestamp()
   AND active_session.revoked_at IS NULL
 ) THEN RETURN 'unauthenticated'; END IF;
 IF locked_notes<>2 THEN RETURN 'not_found'; END IF;

 BEGIN
  INSERT INTO workspace.note_link(
   tenant_id,author_id,source_note_id,target_note_id,kind
  ) VALUES (
   authority.tenant_id,authority.learner_id,from_note,to_note,requested_kind
  )
  ON CONFLICT(tenant_id,author_id,source_note_id,target_note_id,kind)
  DO NOTHING
  RETURNING id INTO inserted_link;
  IF inserted_link IS NULL THEN outcome:='replayed';
  ELSE outcome:='created';
  END IF;

  -- This runs after unique-index and projection-trigger waits. Raising inside
  -- the subtransaction rolls back both the canonical edge and trigger writes.
  IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
   SELECT FROM identity.session active_session
   WHERE active_session.token_hash=public.digest(session_token,'sha256')
    AND active_session.tenant_id=authority.tenant_id
    AND active_session.user_id=authority.learner_id
    AND active_session.expires_at>clock_timestamp()
    AND active_session.revoked_at IS NULL
  ) THEN
   RAISE EXCEPTION 'session expired during personal link creation'
    USING ERRCODE='P0056';
  END IF;
 EXCEPTION WHEN SQLSTATE 'P0056' THEN
  RETURN 'unauthenticated';
 END;
 RETURN outcome;
END
$function$;

CREATE FUNCTION workspace.delete_personal_note_link(
 session_token text,focus_note uuid,requested_link uuid
)
RETURNS text
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp
AS $function$
DECLARE
 authority record;
 stored workspace.note_link%ROWTYPE;
BEGIN
 SELECT * INTO STRICT authority
 FROM workspace.mistake_authority(session_token,true);
 IF authority.status='unauthenticated' THEN RETURN 'unauthenticated';
 ELSIF authority.status='restricted' THEN RETURN 'restricted';
 END IF;
 IF focus_note IS NULL OR requested_link IS NULL THEN RETURN 'invalid'; END IF;

 BEGIN
  SELECT link.* INTO stored
  FROM workspace.note_link link
  WHERE link.id=requested_link
   AND link.tenant_id=authority.tenant_id
   AND link.author_id=authority.learner_id
   AND focus_note IN (link.source_note_id,link.target_note_id)
  FOR UPDATE;
  IF NOT FOUND THEN
   IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
    SELECT FROM identity.session active_session
    WHERE active_session.token_hash=public.digest(session_token,'sha256')
     AND active_session.tenant_id=authority.tenant_id
     AND active_session.user_id=authority.learner_id
     AND active_session.expires_at>clock_timestamp()
     AND active_session.revoked_at IS NULL
   ) THEN
    RAISE EXCEPTION 'session expired during personal link deletion'
     USING ERRCODE='P0056';
   END IF;
   RETURN 'not_found';
  END IF;

  -- Ownership and endpoint existence are guaranteed by the composite FKs.
  -- Do not rejoin approved editions: a withdrawn peer must remain removable.
  DELETE FROM workspace.note_link link
  WHERE link.id=stored.id
   AND link.tenant_id=authority.tenant_id
   AND link.author_id=authority.learner_id;
  IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
   SELECT FROM identity.session active_session
   WHERE active_session.token_hash=public.digest(session_token,'sha256')
    AND active_session.tenant_id=authority.tenant_id
    AND active_session.user_id=authority.learner_id
    AND active_session.expires_at>clock_timestamp()
    AND active_session.revoked_at IS NULL
  ) THEN
   RAISE EXCEPTION 'session expired during personal link deletion'
    USING ERRCODE='P0056';
  END IF;
 EXCEPTION WHEN SQLSTATE 'P0056' THEN
  RETURN 'unauthenticated';
 END;
 RETURN 'removed';
END
$function$;

REVOKE ALL ON workspace.note_link,workspace.personal_graph_note FROM PUBLIC;
REVOKE ALL ON FUNCTION workspace.list_personal_notes(text,text,uuid,uuid,integer),
 workspace.create_personal_note_link(text,uuid,uuid,text),
 workspace.delete_personal_note_link(text,uuid,uuid) FROM PUBLIC;

COMMIT;
