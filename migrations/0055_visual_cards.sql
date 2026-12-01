BEGIN;

CREATE TABLE memory.visual_card(
 card_id uuid PRIMARY KEY REFERENCES memory.card(id) ON DELETE CASCADE,
 width integer NOT NULL CHECK(width BETWEEN 1 AND 1600),
 height integer NOT NULL CHECK(height BETWEEN 1 AND 1600),
 description text NOT NULL CHECK(description=btrim(description) AND length(description) BETWEEN 1 AND 320),
 x integer NOT NULL,
 y integer NOT NULL,
 mask_width integer NOT NULL,
 mask_height integer NOT NULL,
 original_png bytea NOT NULL,
 masked_png bytea NOT NULL,
 CHECK(width::bigint*height::bigint<=1000000),
 CHECK(x>=0 AND mask_width BETWEEN 1 AND width
       AND x::bigint<=width::bigint-mask_width::bigint),
 CHECK(y>=0 AND mask_height BETWEEN 1 AND height
       AND y::bigint<=height::bigint-mask_height::bigint),
 CHECK(mask_width::bigint*mask_height::bigint<width::bigint*height::bigint),
 CHECK(octet_length(original_png)<=2097152),
 CHECK(octet_length(masked_png)<=2097152),
 CHECK(substring(original_png FROM 1 FOR 8)=decode('89504e470d0a1a0a','hex')),
 CHECK(substring(masked_png FROM 1 FOR 8)=decode('89504e470d0a1a0a','hex'))
);

ALTER TABLE memory.visual_card ENABLE ROW LEVEL SECURITY;
ALTER TABLE memory.visual_card FORCE ROW LEVEL SECURITY;
CREATE POLICY own_visual_cards ON memory.visual_card USING(
 EXISTS(SELECT FROM memory.card card WHERE card.id=visual_card.card_id)
);

CREATE FUNCTION memory.create_visual_card(
 session_token text,requested_edition uuid,requested_card uuid,requested_locale text,
 card_question text,card_answer text,desired_retention smallint,visual_description text,
 image_width integer,image_height integer,mask_x integer,mask_y integer,
 requested_mask_width integer,requested_mask_height integer,
 requested_original_png bytea,requested_masked_png bytea
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE
 auth record;existing memory.card%ROWTYPE;visual memory.visual_card%ROWTYPE;
 target_retention real;eligible_edition uuid;inserted_card uuid;
 used_bytes bigint;requested_bytes bigint;outcome text;
BEGIN
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,true);
 IF auth.status='unauthenticated' THEN RETURN 'unauthenticated';
 ELSIF auth.status='restricted' THEN RETURN 'restricted';END IF;

 IF requested_edition IS NULL OR requested_card IS NULL OR requested_locale IS NULL
  OR card_question IS NULL OR card_answer IS NULL OR desired_retention IS NULL
  OR desired_retention NOT BETWEEN 70 AND 99
  OR length(btrim(card_question)) NOT BETWEEN 1 AND 8000
  OR length(btrim(card_answer)) NOT BETWEEN 1 AND 32000
  OR visual_description IS NULL OR visual_description<>btrim(visual_description)
  OR length(visual_description) NOT BETWEEN 1 AND 320
  OR image_width IS NULL OR image_width NOT BETWEEN 1 AND 1600
  OR image_height IS NULL OR image_height NOT BETWEEN 1 AND 1600
  OR image_width::bigint*image_height::bigint>1000000
  OR mask_x IS NULL OR mask_y IS NULL OR requested_mask_width IS NULL OR requested_mask_height IS NULL
  OR mask_x<0 OR mask_y<0
  OR requested_mask_width NOT BETWEEN 1 AND image_width
  OR requested_mask_height NOT BETWEEN 1 AND image_height
  OR mask_x::bigint>image_width::bigint-requested_mask_width::bigint
  OR mask_y::bigint>image_height::bigint-requested_mask_height::bigint
  OR requested_mask_width::bigint*requested_mask_height::bigint
     >=image_width::bigint*image_height::bigint
  OR requested_original_png IS NULL OR requested_masked_png IS NULL
  OR octet_length(requested_original_png)>2097152 OR octet_length(requested_masked_png)>2097152
  OR substring(requested_original_png FROM 1 FOR 8)<>decode('89504e470d0a1a0a','hex')
  OR substring(requested_masked_png FROM 1 FOR 8)<>decode('89504e470d0a1a0a','hex')
 THEN RETURN 'invalid';END IF;
 target_retention:=desired_retention::real/100::real;
 requested_bytes:=octet_length(requested_original_png)::bigint+octet_length(requested_masked_png)::bigint;

 -- Serialize each owner's byte budget before taking the globally shared card-id lock.
 PERFORM pg_advisory_xact_lock(hashtextextended(auth.tenant_id::text||':'||auth.learner_id::text,55));
 IF auth.expires_at<=clock_timestamp() THEN RETURN 'unauthenticated';END IF;
 PERFORM pg_advisory_xact_lock(hashtextextended(requested_card::text,34));
 IF auth.expires_at<=clock_timestamp() THEN RETURN 'unauthenticated';END IF;

 SELECT card.* INTO existing FROM memory.card card
 WHERE card.id=requested_card AND card.tenant_id=auth.tenant_id AND card.learner_id=auth.learner_id
 FOR UPDATE;
 IF auth.expires_at<=clock_timestamp() THEN RETURN 'unauthenticated';END IF;
 IF FOUND THEN
  SELECT stored.* INTO visual FROM memory.visual_card stored WHERE stored.card_id=existing.id FOR UPDATE;
  IF auth.expires_at<=clock_timestamp() THEN RETURN 'unauthenticated';END IF;
  IF FOUND AND existing.edition_id=requested_edition AND existing.mistake_entry_id IS NULL
   AND existing.question=card_question AND existing.answer=card_answer
   AND existing.target=target_retention
   AND EXISTS(SELECT FROM content.lesson edition
              WHERE edition.edition_id=requested_edition AND edition.locale=requested_locale)
   AND visual.width=image_width AND visual.height=image_height
   AND visual.description=visual_description AND visual.x=mask_x AND visual.y=mask_y
   AND visual.mask_width=requested_mask_width AND visual.mask_height=requested_mask_height
   AND visual.original_png=requested_original_png AND visual.masked_png=requested_masked_png
  THEN RETURN 'replayed';ELSE RETURN 'conflict';END IF;
 END IF;

 SELECT edition.edition_id INTO eligible_edition FROM content.approved_edition edition
 WHERE edition.edition_id=requested_edition AND edition.locale=requested_locale;
 IF auth.expires_at<=clock_timestamp() THEN RETURN 'unauthenticated';END IF;
 IF NOT FOUND THEN RETURN 'not_found';END IF;

 SELECT coalesce(sum(octet_length(stored.original_png)::bigint
                     +octet_length(stored.masked_png)::bigint),0)
 INTO used_bytes
 FROM memory.visual_card stored JOIN memory.card card ON card.id=stored.card_id
 WHERE card.tenant_id=auth.tenant_id AND card.learner_id=auth.learner_id;
 IF auth.expires_at<=clock_timestamp() THEN RETURN 'unauthenticated';END IF;
 IF used_bytes+requested_bytes>33554432 THEN RETURN 'quota';END IF;

 BEGIN
  INSERT INTO memory.card(id,tenant_id,learner_id,edition_id,mistake_entry_id,question,answer,target)
  VALUES(requested_card,auth.tenant_id,auth.learner_id,eligible_edition,NULL,
         card_question,card_answer,target_retention)
  ON CONFLICT(id) DO NOTHING RETURNING id INTO inserted_card;
  IF inserted_card IS NULL THEN
   outcome:='conflict';
  ELSE
   INSERT INTO memory.visual_card(card_id,width,height,description,x,y,mask_width,mask_height,
                                  original_png,masked_png)
   VALUES(inserted_card,image_width,image_height,visual_description,mask_x,mask_y,
          requested_mask_width,requested_mask_height,requested_original_png,requested_masked_png);
   outcome:='created';
  END IF;
  IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session session
   WHERE session.token_hash=public.digest(session_token,'sha256')
    AND session.tenant_id=auth.tenant_id AND session.user_id=auth.learner_id
    AND session.expires_at>clock_timestamp() AND session.revoked_at IS NULL)
  THEN RAISE EXCEPTION 'expired' USING ERRCODE='P0055';END IF;
 EXCEPTION WHEN SQLSTATE 'P0055' THEN RETURN 'unauthenticated';END;
 RETURN outcome;
END $f$;

CREATE FUNCTION memory.read_visual_face(session_token text,requested_card uuid,reveal_answer boolean)
RETURNS bytea LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE auth record;face bytea;
BEGIN
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,false);
 IF auth.status<>'authorized' OR requested_card IS NULL OR reveal_answer IS NULL THEN RETURN NULL;END IF;
 SELECT CASE WHEN reveal_answer THEN visual.original_png ELSE visual.masked_png END
 INTO face
 FROM memory.card card JOIN memory.visual_card visual ON visual.card_id=card.id
 WHERE card.id=requested_card AND card.tenant_id=auth.tenant_id AND card.learner_id=auth.learner_id;
 IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session session
  WHERE session.token_hash=public.digest(session_token,'sha256')
   AND session.tenant_id=auth.tenant_id AND session.user_id=auth.learner_id
   AND session.expires_at>clock_timestamp() AND session.revoked_at IS NULL)
 THEN RETURN NULL;END IF;
 RETURN face;
END $f$;

REVOKE ALL ON memory.visual_card FROM PUBLIC;
REVOKE ALL ON FUNCTION memory.create_visual_card(
 text,uuid,uuid,text,text,text,smallint,text,integer,integer,integer,integer,integer,integer,bytea,bytea
),memory.read_visual_face(text,uuid,boolean) FROM PUBLIC;

COMMIT;
