\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.topic_owner', :'owner_token', true) AS owner_token,
       set_config('test.topic_peer', :'peer_token', true) AS peer_token,
       set_config('test.topic_other_tenant', :'other_tenant_token', true) AS tenant_token \gset

DO $test$
DECLARE
    session_key text:=current_setting('test.topic_owner');
    principal record;
    stranger record;
    goal_id uuid:=gen_random_uuid();
    own_note uuid:=gen_random_uuid();
    foreign_note uuid:=gen_random_uuid();
    saved_card uuid:=gen_random_uuid();
    deck_map jsonb;
BEGIN
    SELECT * INTO STRICT principal FROM identity.resolve_session(session_key);
    SET LOCAL ROLE web_test;
    PERFORM set_config('learning.tenant',principal.tenant_id::text,true),
            set_config('learning.user',principal.user_id::text,true);
    INSERT INTO workspace.personal_topic(topic_id,title,goal)
        VALUES(goal_id,'Geologia','Explicar a formação de rochas');
    INSERT INTO workspace.note(note_id,tenant_id,author_id,body)
        VALUES(own_note,principal.tenant_id,principal.user_id,'Basalto');
    INSERT INTO workspace.topic_source(topic_id,note_id) VALUES(goal_id,own_note);
    INSERT INTO memory.card(id,topic_id,note_id,note_revision,passage_start,question,answer,target)
        VALUES(saved_card,goal_id,own_note,1,0,'Dê um exemplo.','Basalto',0.90);
    deck_map:=memory.card_decks(session_key,'pt-BR');
    ASSERT deck_map->'cards'->>saved_card::text='topic:'||goal_id::text;
    ASSERT EXISTS(SELECT FROM memory.schedule WHERE id=saved_card AND reviews=0);
    FOR stranger IN
        SELECT * FROM identity.resolve_session(current_setting('test.topic_peer'))
        UNION ALL SELECT * FROM identity.resolve_session(current_setting('test.topic_other_tenant'))
    LOOP
        PERFORM set_config('learning.tenant',stranger.tenant_id::text,true),
                set_config('learning.user',stranger.user_id::text,true);
        ASSERT NOT EXISTS(SELECT FROM workspace.personal_topic WHERE topic_id=goal_id);
        ASSERT NOT EXISTS(SELECT FROM workspace.topic_source WHERE topic_id=goal_id);
        ASSERT NOT EXISTS(SELECT FROM memory.schedule WHERE id=saved_card);
        UPDATE workspace.personal_topic SET archived_at=now() WHERE topic_id=goal_id;
        ASSERT NOT FOUND;
    END LOOP;
    INSERT INTO workspace.note(note_id,tenant_id,author_id,body)
        VALUES(foreign_note,current_setting('learning.tenant')::uuid,current_setting('learning.user')::uuid,'Private');
    PERFORM set_config('learning.tenant',principal.tenant_id::text,true),
            set_config('learning.user',principal.user_id::text,true);
    BEGIN
        INSERT INTO workspace.topic_source(topic_id,note_id) VALUES(goal_id,foreign_note);
        RAISE EXCEPTION 'linked a note from another membership';
    EXCEPTION WHEN foreign_key_violation THEN NULL;
    END;
    UPDATE workspace.personal_topic SET archived_at=now() WHERE topic_id=goal_id;
    ASSERT FOUND AND EXISTS(SELECT FROM memory.schedule WHERE id=saved_card);
    RESET ROLE;
END
$test$;
ROLLBACK;
