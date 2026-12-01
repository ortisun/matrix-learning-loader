BEGIN;

CREATE UNIQUE INDEX mistake_entry_owner_reference
ON workspace.mistake_entry(entry_id,tenant_id,learner_id);

ALTER TABLE memory.card
 ALTER COLUMN edition_id DROP NOT NULL,
 ADD COLUMN mistake_entry_id uuid,
 ADD CONSTRAINT card_exact_source CHECK((edition_id IS NOT NULL)::integer+(mistake_entry_id IS NOT NULL)::integer=1),
 ADD CONSTRAINT card_mistake_owner FOREIGN KEY(mistake_entry_id,tenant_id,learner_id)
  REFERENCES workspace.mistake_entry(entry_id,tenant_id,learner_id) ON DELETE CASCADE;

CREATE INDEX card_mistake_cascade
ON memory.card(mistake_entry_id,tenant_id,learner_id)
WHERE mistake_entry_id IS NOT NULL;

CREATE FUNCTION memory.create_mistake_card(
 session_token text,requested_entry uuid,requested_card uuid,
 card_question text,card_answer text,desired_retention smallint
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE auth record;existing memory.card%ROWTYPE;owned_entry uuid;inserted_card uuid;target_retention real;
BEGIN
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,true);
 IF auth.status='unauthenticated' THEN RETURN 'unauthenticated';
 ELSIF auth.status='restricted' THEN RETURN 'restricted';END IF;
 IF requested_entry IS NULL OR requested_card IS NULL OR card_question IS NULL OR card_answer IS NULL
  OR desired_retention IS NULL OR desired_retention NOT BETWEEN 70 AND 99
  OR length(btrim(card_question)) NOT BETWEEN 1 AND 8000
  OR length(btrim(card_answer)) NOT BETWEEN 1 AND 32000 THEN RETURN 'invalid';END IF;
 target_retention:=desired_retention::real/100::real;
 PERFORM pg_advisory_xact_lock(hashtextextended(requested_card::text,34));
 IF auth.expires_at<=clock_timestamp() THEN RETURN 'unauthenticated';END IF;

 SELECT e.entry_id INTO owned_entry FROM workspace.mistake_entry e
 WHERE e.entry_id=requested_entry AND e.tenant_id=auth.tenant_id AND e.learner_id=auth.learner_id
 FOR KEY SHARE;
 IF auth.expires_at<=clock_timestamp() THEN RETURN 'unauthenticated';END IF;
 IF NOT FOUND THEN RETURN 'not_found';END IF;

 SELECT c.* INTO existing FROM memory.card c WHERE c.id=requested_card
  AND c.tenant_id=auth.tenant_id AND c.learner_id=auth.learner_id FOR UPDATE;
 IF auth.expires_at<=clock_timestamp() THEN RETURN 'unauthenticated';END IF;
 IF FOUND THEN
  IF existing.mistake_entry_id=requested_entry AND existing.edition_id IS NULL
   AND existing.question=card_question AND existing.answer=card_answer
   AND existing.target=target_retention THEN RETURN 'replayed';
  ELSE RETURN 'conflict';END IF;
 END IF;
 BEGIN
  INSERT INTO memory.card(id,tenant_id,learner_id,edition_id,mistake_entry_id,question,answer,target)
  VALUES(requested_card,auth.tenant_id,auth.learner_id,NULL,owned_entry,card_question,card_answer,target_retention)
  ON CONFLICT(id) DO NOTHING RETURNING id INTO inserted_card;
  IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session s
   WHERE s.token_hash=public.digest(session_token,'sha256') AND s.tenant_id=auth.tenant_id
    AND s.user_id=auth.learner_id AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL)
  THEN RAISE EXCEPTION 'expired' USING ERRCODE='P0034';END IF;
  IF inserted_card IS NULL THEN RETURN 'conflict';END IF;
 EXCEPTION WHEN SQLSTATE 'P0034' THEN RETURN 'unauthenticated';END;
 RETURN 'created';
END $f$;

REVOKE ALL ON FUNCTION memory.create_mistake_card(text,uuid,uuid,text,text,smallint) FROM PUBLIC;

COMMIT;
