\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.evidence_owner', :'owner_token', true) AS owner_context \gset
SELECT set_config('test.evidence_other', :'other_token', true) AS other_context \gset
SELECT set_config('test.evidence_other_tenant', :'other_tenant_token', true) AS other_tenant_context \gset

-- The temporary sequence records hook execution across the command's rollback.
CREATE TEMP SEQUENCE evidence_expiry_hook;
CREATE FUNCTION pg_temp.delay_evidence_expiry_fixture()
RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF current_setting('test.evidence_delay',true)='on' THEN
        PERFORM nextval('pg_temp.evidence_expiry_hook');
        PERFORM pg_sleep(0.65);
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER delay_evidence_expiry_fixture AFTER INSERT ON retrieval.evidence_item
FOR EACH ROW EXECUTE FUNCTION pg_temp.delay_evidence_expiry_fixture();

INSERT INTO retrieval.embedding_model(
    id,provider,provider_model,provider_digest,dimensions,modality,distance,
    normalization,preprocessing_version
)
VALUES ('qa-evidence-model','fixture','synthetic-metadata-only',repeat('c',64),
        3,'text','cosine','unit','fixture-v1');

INSERT INTO catalog.program(program_id,name,listed)
VALUES ('qa-retrieval-evidence','Synthetic retrieval evidence fixture',true);
INSERT INTO curriculum.inventory(program_id,version,document)
VALUES ('qa-retrieval-evidence','1.0','{
  "program":"qa-retrieval-evidence","version":"1.0",
  "domains":[{"id":"evidence","objectives":[
    {"id":"inspect","competency":"Inspect a synthetic source"}
  ]}]
}'::jsonb);
INSERT INTO content.lesson(
    program_id,curriculum_version,lesson_id,objective_id,revision,locale,
    title,body,source_urls
)
VALUES ('qa-retrieval-evidence','1.0','source','inspect',1,'pt-BR',
        'Fonte de evidência sintética','Texto publicado da primeira revisão.',
        ARRAY['https://example.test/retrieval-evidence']);
INSERT INTO content.approval(
    program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale
)
VALUES ('qa-retrieval-evidence','1.0','source','pt-BR',1,
        'retrieval-evidence-fixture','Synthetic source for rollback-only evidence tests');

DO $test$
DECLARE
    owner_token text:=current_setting('test.evidence_owner');
    other_token text:=current_setting('test.evidence_other');
    other_tenant_token text:=current_setting('test.evidence_other_tenant');
    owner_scope record;
    other_scope record;
    other_tenant_scope record;
    source record;
    owner_note uuid:=gen_random_uuid();
    other_note uuid:=gen_random_uuid();
    other_tenant_note uuid:=gen_random_uuid();
    first_set uuid:=gen_random_uuid();
    note_set uuid:=gen_random_uuid();
    updated_note_set uuid:=gen_random_uuid();
    replacement_set uuid:=gen_random_uuid();
    foreign_set uuid:=gen_random_uuid();
    rejected_set uuid:=gen_random_uuid();
    semantic_set uuid:=gen_random_uuid();
    expired_set uuid:=gen_random_uuid();
    expiring_token text:=encode(public.gen_random_bytes(32),'hex');
    strict_attempt uuid;
    protected_table regclass;
    lesson_item jsonb;
    note_item jsonb;
    proposal jsonb;
    note_proposal jsonb;
    semantic_proposal jsonb;
    changed jsonb;
    captured jsonb;
    result jsonb;
    current_note_hash text;
BEGIN
    SELECT * INTO STRICT owner_scope FROM identity.resolve_session(owner_token);
    SELECT * INTO STRICT other_scope FROM identity.resolve_session(other_token);
    SELECT * INTO STRICT other_tenant_scope FROM identity.resolve_session(other_tenant_token);
    ASSERT owner_scope.user_id<>other_scope.user_id,
        'foreign-reader fixture must use another stable user';
    ASSERT owner_scope.user_id=other_tenant_scope.user_id
        AND owner_scope.tenant_id<>other_tenant_scope.tenant_id,
        'alternate fixture must be the same user in another tenant';
    FOREACH protected_table IN ARRAY ARRAY[
        'retrieval.evidence_set'::regclass,'retrieval.evidence_item'::regclass,
        'retrieval.evidence_tombstone'::regclass
    ] LOOP
        ASSERT NOT has_table_privilege('web_test',protected_table,
            'SELECT,INSERT,UPDATE,DELETE,TRUNCATE,REFERENCES,TRIGGER'),
            'runtime role must not access private evidence tables';
    END LOOP;
    ASSERT NOT has_function_privilege('web_test',
        'retrieval.current_evidence_set(uuid,uuid,uuid)','EXECUTE');
    ASSERT NOT has_function_privilege('web_test',
        'retrieval.evidence_graph_path_valid(jsonb,text,text,text,uuid)','EXECUTE');
    SELECT edition_id,revision,title,body INTO STRICT source
    FROM content.published_lesson
    WHERE program_id='qa-retrieval-evidence' AND curriculum_version='1.0'
      AND lesson_id='source' AND locale='pt-BR';

    INSERT INTO workspace.note(note_id,tenant_id,author_id,edition_id,body)
    VALUES (owner_note,owner_scope.tenant_id,owner_scope.user_id,source.edition_id,
            'Anotação privada original do proprietário.'),
           (other_note,other_scope.tenant_id,other_scope.user_id,source.edition_id,
            'Anotação privada de outra pessoa.'),
           (other_tenant_note,other_tenant_scope.tenant_id,other_tenant_scope.user_id,source.edition_id,
            'Anotação privada de outra associação.');

    lesson_item:=jsonb_build_object(
        'kind','lesson','source_id',source.edition_id,'revision',source.revision,
        'content_hash',retrieval.lesson_embedding_input_hash(source.title,source.body),
        'channel_ranks',jsonb_build_array(jsonb_build_object('channel','lexical','rank',1)),
        'graph_path',NULL
    );
    note_item:=jsonb_build_object(
        'kind','note','source_id',owner_note,'revision',1,
        'content_hash',retrieval.lesson_embedding_input_hash(
            source.title,'Anotação privada original do proprietário.'),
        'channel_ranks',jsonb_build_array(jsonb_build_object('channel','lexical','rank',2)),
        'graph_path',NULL
    );
    proposal:=jsonb_build_object(
        'locale','pt-BR','program','qa-retrieval-evidence','curriculum','1.0',
        'channels',jsonb_build_object('lexical',true,'graph',false,'semantic',false),
        'embedding_model_id',NULL,'embedding_model_digest',NULL,
        'items',jsonb_build_array(lesson_item)
    );
    note_proposal:=jsonb_set(proposal,'{items}',jsonb_build_array(lesson_item,note_item));

    SET LOCAL ROLE web_test;
    FOREACH protected_table IN ARRAY ARRAY[
        'retrieval.evidence_set'::regclass,'retrieval.evidence_item'::regclass,
        'retrieval.evidence_tombstone'::regclass
    ] LOOP
        BEGIN
            EXECUTE format('SELECT 1 FROM %s LIMIT 1',protected_table);
            RAISE EXCEPTION 'runtime role read a private evidence table';
        EXCEPTION WHEN insufficient_privilege THEN NULL;
        END;
    END LOOP;
    ASSERT retrieval.save_evidence_set('missing-evidence-session',gen_random_uuid(),proposal)
        ='{"status":"unauthenticated"}'::jsonb;
    ASSERT retrieval.read_evidence_set('missing-evidence-session',first_set)
        ='{"status":"unauthenticated"}'::jsonb;
    ASSERT retrieval.delete_evidence_set('missing-evidence-session',first_set)='unauthenticated';
    ASSERT retrieval.read_evidence_set(owner_token,first_set)='{"status":"not_found"}'::jsonb;
    ASSERT retrieval.save_evidence_set(owner_token,gen_random_uuid(),
        jsonb_set(proposal,'{items,0,channel_ranks,0,rank}','0'::jsonb))->>'status'='invalid';

    result:=retrieval.save_evidence_set(owner_token,first_set,proposal);
    ASSERT result->>'status'='created';
    captured:=result->'evidence';
    ASSERT captured IS NOT NULL AND captured->>'id'=first_set::text;
    ASSERT captured->>'locale'='pt-BR' AND captured->>'program'='qa-retrieval-evidence'
        AND captured->>'curriculum'='1.0';
    ASSERT captured->'channels'=proposal->'channels'
        AND captured->'embedding_model'='null'::jsonb
        AND captured->>'ranking_policy' IS NOT NULL;
    ASSERT jsonb_array_length(captured->'items')=1;
    ASSERT captured->'items' @> jsonb_build_array(jsonb_build_object(
        'source_id',source.edition_id,'revision',1,
        'content_hash',lesson_item->>'content_hash'
    )), 'saved evidence must pin the exact source revision and body hash';
    result:=retrieval.read_evidence_set(owner_token,first_set);
    ASSERT result->>'status'='found' AND result->'evidence'=captured;
    result:=retrieval.save_evidence_set(owner_token,first_set,proposal);
    ASSERT result->>'status'='replayed' AND result->'evidence'=captured;
    changed:=jsonb_set(proposal,'{items,0,channel_ranks,0,rank}','2'::jsonb);
    result:=retrieval.save_evidence_set(owner_token,first_set,changed);
    ASSERT result->>'status'='replayed' AND result->'evidence'=captured,
        'a valid changed payload cannot replace an existing request ID';

    ASSERT retrieval.read_evidence_set(other_token,first_set)='{"status":"not_found"}'::jsonb;
    ASSERT retrieval.read_evidence_set(other_tenant_token,first_set)='{"status":"not_found"}'::jsonb;
    ASSERT retrieval.delete_evidence_set(other_token,first_set)='not_found';
    ASSERT retrieval.delete_evidence_set(other_tenant_token,first_set)='not_found';
    ASSERT retrieval.read_evidence_set(owner_token,first_set)->'evidence'=captured;
    ASSERT retrieval.save_evidence_set(other_token,foreign_set,proposal)->>'status'='created';
    ASSERT retrieval.read_evidence_set(owner_token,foreign_set)='{"status":"not_found"}'::jsonb;

    changed:=jsonb_set(proposal,'{items,0,revision}','2'::jsonb);
    ASSERT retrieval.save_evidence_set(owner_token,rejected_set,changed)
        ='{"status":"stale"}'::jsonb, 'wrong revision must not create evidence';
    changed:=jsonb_set(proposal,'{items,0,content_hash}',to_jsonb(repeat('0',64)));
    ASSERT retrieval.save_evidence_set(owner_token,rejected_set,changed)
        ='{"status":"stale"}'::jsonb, 'wrong content hash must not create evidence';

    -- A valid private-note tuple is still unauthorized for another exact owner.
    ASSERT retrieval.save_evidence_set(other_token,rejected_set,note_proposal)
        ='{"status":"stale"}'::jsonb;
    ASSERT retrieval.save_evidence_set(other_tenant_token,rejected_set,note_proposal)
        ='{"status":"stale"}'::jsonb;
    RESET ROLE;
    changed:=jsonb_set(note_proposal,'{items,1,source_id}',to_jsonb(other_note));
    changed:=jsonb_set(changed,'{items,1,content_hash}',to_jsonb(
        retrieval.lesson_embedding_input_hash(source.title,'Anotação privada de outra pessoa.')));
    SET LOCAL ROLE web_test;
    ASSERT retrieval.save_evidence_set(owner_token,rejected_set,changed)
        ='{"status":"stale"}'::jsonb;
    RESET ROLE;
    changed:=jsonb_set(note_proposal,'{items,1,source_id}',to_jsonb(other_tenant_note));
    changed:=jsonb_set(changed,'{items,1,content_hash}',to_jsonb(
        retrieval.lesson_embedding_input_hash(source.title,'Anotação privada de outra associação.')));
    SET LOCAL ROLE web_test;
    ASSERT retrieval.save_evidence_set(owner_token,rejected_set,changed)
        ='{"status":"stale"}'::jsonb;
    result:=retrieval.save_evidence_set(owner_token,note_set,note_proposal);
    ASSERT result->>'status'='created' AND jsonb_array_length(result->'evidence'->'items')=2;
    RESET ROLE;
    ASSERT NOT EXISTS(SELECT FROM retrieval.evidence_set WHERE evidence_id=rejected_set);
    ASSERT NOT EXISTS(SELECT FROM retrieval.evidence_item WHERE evidence_id=rejected_set);
    ASSERT NOT EXISTS(SELECT FROM retrieval.evidence_tombstone WHERE evidence_id=rejected_set),
        'rejected captures must not leave artifacts or reserve a request ID';

    -- Enabling semantic retrieval records the configured model even with no semantic hit.
    semantic_proposal:=jsonb_set(proposal,'{channels,semantic}','true'::jsonb);
    semantic_proposal:=semantic_proposal||jsonb_build_object(
        'embedding_model_id','qa-evidence-model','embedding_model_digest',repeat('c',64));
    SET LOCAL ROLE web_test;
    result:=retrieval.save_evidence_set(owner_token,semantic_set,semantic_proposal);
    ASSERT result->>'status'='created';
    ASSERT result->'evidence'->'embedding_model'=jsonb_build_object(
        'id','qa-evidence-model','provider','fixture','provider_model','synthetic-metadata-only',
        'provider_digest',repeat('c',64),'dimensions',3,'modality','text','distance','cosine',
        'normalization','unit','preprocessing_version','fixture-v1');
    ASSERT result->'evidence'->'items'->0->'channel_ranks'=lesson_item->'channel_ranks';
    changed:=jsonb_set(semantic_proposal,'{embedding_model_digest}',to_jsonb(repeat('d',64)));
    ASSERT retrieval.save_evidence_set(owner_token,rejected_set,changed)='{"status":"stale"}'::jsonb;
    ASSERT retrieval.read_evidence_set(owner_token,rejected_set)='{"status":"not_found"}'::jsonb;
    RESET ROLE;
    ASSERT NOT EXISTS(SELECT FROM retrieval.evidence_set WHERE evidence_id=rejected_set);

    -- Expiry after an item insert must undo the complete capture transaction.
    INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at)
    VALUES (digest(expiring_token,'sha256'),owner_scope.tenant_id,owner_scope.user_id,
            clock_timestamp()+interval '400 milliseconds');
    PERFORM set_config('test.evidence_delay','on',true);
    SET LOCAL ROLE web_test;
    ASSERT retrieval.save_evidence_set(expiring_token,expired_set,proposal)
        ='{"status":"unauthenticated"}'::jsonb;
    RESET ROLE;
    PERFORM set_config('test.evidence_delay','off',true);
    ASSERT (SELECT is_called FROM pg_temp.evidence_expiry_hook),
        'expiry fixture must reach the item insertion before denying the response';
    ASSERT NOT EXISTS(SELECT FROM retrieval.evidence_set WHERE evidence_id=expired_set);
    ASSERT NOT EXISTS(SELECT FROM retrieval.evidence_item WHERE evidence_id=expired_set);
    ASSERT NOT EXISTS(SELECT FROM retrieval.evidence_tombstone WHERE evidence_id=expired_set);

    UPDATE workspace.note SET body='Anotação privada atualizada do proprietário.'
    WHERE note_id=owner_note;
    SELECT retrieval.lesson_embedding_input_hash(source.title,note.body)
    INTO STRICT current_note_hash FROM workspace.note note WHERE note.note_id=owner_note;
    SET LOCAL ROLE web_test;
    ASSERT retrieval.read_evidence_set(owner_token,note_set)='{"status":"stale"}'::jsonb,
        'changed private content must never return an obsolete snapshot';
    ASSERT retrieval.save_evidence_set(owner_token,note_set,note_proposal)='{"status":"stale"}'::jsonb,
        'replaying a stale set must not rerun or recreate it';
    changed:=jsonb_set(note_proposal,'{items,1,revision}','2'::jsonb);
    changed:=jsonb_set(changed,'{items,1,content_hash}',to_jsonb(current_note_hash));
    ASSERT retrieval.save_evidence_set(owner_token,updated_note_set,changed)->>'status'='created';
    RESET ROLE;

    ASSERT (SELECT count(*) FROM retrieval.evidence_item WHERE note_id=owner_note)=2;
    DELETE FROM workspace.note WHERE note_id=owner_note;
    ASSERT NOT EXISTS(SELECT FROM retrieval.evidence_item WHERE note_id=owner_note OR source_id=owner_note),
        'note deletion must physically remove all derived private items';
    ASSERT (SELECT captured_count FROM retrieval.evidence_set
        WHERE tenant_id=owner_scope.tenant_id AND learner_id=owner_scope.user_id
          AND evidence_id=updated_note_set)=2;
    ASSERT (SELECT count(*) FROM retrieval.evidence_item
        WHERE tenant_id=owner_scope.tenant_id AND learner_id=owner_scope.user_id
          AND evidence_id=updated_note_set)=1;
    SET LOCAL ROLE web_test;
    ASSERT retrieval.read_evidence_set(owner_token,updated_note_set)='{"status":"stale"}'::jsonb,
        'deleting one derived item invalidates the complete set';
    ASSERT retrieval.save_evidence_set(owner_token,updated_note_set,proposal)='{"status":"stale"}'::jsonb,
        'a surviving public item cannot repair the original set on replay';
    ASSERT retrieval.delete_evidence_set(owner_token,note_set)='deleted';
    ASSERT retrieval.delete_evidence_set(owner_token,updated_note_set)='deleted';
    ASSERT retrieval.delete_evidence_set(owner_token,updated_note_set)='deleted';
    ASSERT retrieval.read_evidence_set(owner_token,updated_note_set)='{"status":"gone"}'::jsonb;
    ASSERT retrieval.save_evidence_set(owner_token,updated_note_set,proposal)='{"status":"gone"}'::jsonb,
        'a delayed retry cannot recreate an explicitly deleted evidence set';
    ASSERT retrieval.read_evidence_set(other_token,updated_note_set)='{"status":"not_found"}'::jsonb;
    ASSERT retrieval.delete_evidence_set(other_token,updated_note_set)='not_found';
    RESET ROLE;
    ASSERT NOT EXISTS(SELECT FROM retrieval.evidence_set WHERE evidence_id=updated_note_set);
    ASSERT NOT EXISTS(SELECT FROM retrieval.evidence_item WHERE evidence_id=updated_note_set);
    ASSERT EXISTS(SELECT FROM retrieval.evidence_tombstone
        WHERE tenant_id=owner_scope.tenant_id AND learner_id=owner_scope.user_id
          AND evidence_id=updated_note_set);

    -- Publication of a newer edition makes the pinned public result stale.
    INSERT INTO content.lesson(
        program_id,curriculum_version,lesson_id,objective_id,revision,locale,title,body,source_urls
    ) VALUES ('qa-retrieval-evidence','1.0','source','inspect',2,'pt-BR',
        source.title,'Texto publicado da segunda revisão.',ARRAY['https://example.test/retrieval-evidence']);
    INSERT INTO content.approval(program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale)
    VALUES ('qa-retrieval-evidence','1.0','source','pt-BR',2,
        'retrieval-evidence-fixture','Synthetic replacement edition');
    SET LOCAL ROLE web_test;
    ASSERT retrieval.read_evidence_set(owner_token,first_set)='{"status":"stale"}'::jsonb;
    ASSERT retrieval.save_evidence_set(owner_token,first_set,proposal)='{"status":"stale"}'::jsonb;
    ASSERT retrieval.delete_evidence_set(owner_token,first_set)='deleted';
    ASSERT retrieval.read_evidence_set(owner_token,first_set)='{"status":"gone"}'::jsonb;
    ASSERT retrieval.save_evidence_set(owner_token,first_set,proposal)='{"status":"gone"}'::jsonb;
    RESET ROLE;

    SELECT edition_id,revision,title,body INTO STRICT source FROM content.published_lesson
    WHERE program_id='qa-retrieval-evidence' AND curriculum_version='1.0'
      AND lesson_id='source' AND locale='pt-BR';
    proposal:=jsonb_set(proposal,'{items,0,source_id}',to_jsonb(source.edition_id));
    proposal:=jsonb_set(proposal,'{items,0,revision}',to_jsonb(source.revision));
    proposal:=jsonb_set(proposal,'{items,0,content_hash}',to_jsonb(
        retrieval.lesson_embedding_input_hash(source.title,source.body)));
    SET LOCAL ROLE web_test;
    ASSERT retrieval.save_evidence_set(owner_token,replacement_set,proposal)->>'status'='created';
    SELECT attempt_id INTO STRICT strict_attempt FROM examination.start_attempt(
        owner_token,'90000000-0000-4000-8000-000000000029') WHERE status='created';
    ASSERT strict_attempt IS NOT NULL;
    ASSERT retrieval.save_evidence_set(owner_token,gen_random_uuid(),proposal)
        ='{"status":"restricted"}'::jsonb;
    ASSERT retrieval.read_evidence_set(owner_token,replacement_set)='{"status":"restricted"}'::jsonb;
    ASSERT retrieval.delete_evidence_set(owner_token,replacement_set)='restricted';
    ASSERT retrieval.save_evidence_set(other_tenant_token,gen_random_uuid(),proposal)
        ='{"status":"restricted"}'::jsonb;
    ASSERT retrieval.read_evidence_set(other_tenant_token,replacement_set)='{"status":"restricted"}'::jsonb;
    ASSERT retrieval.delete_evidence_set(other_tenant_token,replacement_set)='restricted';
    ASSERT retrieval.save_evidence_set(other_token,gen_random_uuid(),proposal)->>'status'='created',
        'strict mode must not restrict another learner';
    RESET ROLE;
END
$test$;

ROLLBACK;
