\set ON_ERROR_STOP on
BEGIN;

CREATE ROLE embedding_registry_operator_test NOLOGIN;
CREATE ROLE embedding_worker_test NOLOGIN;
CREATE ROLE embedding_reader_test NOLOGIN;
GRANT USAGE ON SCHEMA retrieval TO embedding_registry_operator_test,embedding_worker_test,embedding_reader_test;
GRANT INSERT ON retrieval.embedding_model TO embedding_registry_operator_test;
GRANT EXECUTE ON FUNCTION retrieval.embedding_configuration(text),
    retrieval.embedding_pending(text,integer),
    retrieval.store_lesson_embedding(text,uuid,integer,text,public.vector),
    retrieval.defer_lesson_embedding(text,uuid,integer,text)
TO embedding_worker_test;
GRANT EXECUTE ON FUNCTION retrieval.vector_candidates(
    text,public.vector,text,text,text,integer
) TO embedding_reader_test;

INSERT INTO catalog.program(program_id,name,listed) VALUES
    ('vector-fixture','Vector fixture',true),
    ('vector-other','Vector filter fixture',true),
    ('vector-hidden','Unlisted vector fixture',false);
INSERT INTO curriculum.inventory(program_id,version,document)
SELECT program_id,'1',jsonb_build_object(
    'program',program_id,
    'version','1',
    'domains',jsonb_build_array(jsonb_build_object(
        'id','domain',
        'objectives',jsonb_build_array(jsonb_build_object(
            'id','objective',
            'competency','Semantic retrieval'
        ))
    ))
)
FROM unnest(ARRAY['vector-fixture','vector-other','vector-hidden']) AS program(program_id);

INSERT INTO content.lesson(
    program_id,curriculum_version,objective_id,lesson_id,revision,locale,
    title,body,source_urls,edition_id
) VALUES
    ('vector-fixture','1','objective','alpha',1,'en-US','Alpha','Alpha body',ARRAY['https://example.test/alpha'],
        '30000000-0000-0000-0000-000000000001'),
    ('vector-fixture','1','objective','beta',1,'en-US','Beta old','Beta old body',ARRAY['https://example.test/beta'],
        '30000000-0000-0000-0000-000000000002'),
    ('vector-fixture','1','objective','beta',2,'en-US','Beta current','Beta current body',ARRAY['https://example.test/beta'],
        '30000000-0000-0000-0000-000000000003'),
    ('vector-fixture','1','objective','gamma',1,'pt-BR','Gama','Corpo gama',ARRAY['https://example.test/gamma'],
        '30000000-0000-0000-0000-000000000004'),
    ('vector-fixture','1','objective','draft',1,'en-US','Draft','Draft body',ARRAY['https://example.test/draft'],
        '30000000-0000-0000-0000-000000000005'),
    ('vector-other','1','objective','other',1,'en-US','Other','Other body',ARRAY['https://example.test/other'],
        '30000000-0000-0000-0000-000000000006'),
    ('vector-hidden','1','objective','hidden',1,'en-US','Hidden','Hidden body',ARRAY['https://example.test/hidden'],
        '30000000-0000-0000-0000-000000000007');

INSERT INTO content.approval(
    program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale
)
SELECT program_id,curriculum_version,lesson_id,locale,revision,
       'vector-reviewer','Vector integration fixture'
FROM content.lesson WHERE lesson_id<>'draft';

SET LOCAL ROLE embedding_registry_operator_test;
INSERT INTO retrieval.embedding_model(
    id,provider,provider_model,provider_digest,dimensions,modality,distance,
    normalization,preprocessing_version
) VALUES (
    'fixture-text-v1','fixture-provider','fixture-model',repeat('a',64),3,
    'text','cosine','unit','lesson-mean-v1'
);
RESET ROLE;

DO $test$
DECLARE configuration record;
BEGIN
    SELECT * INTO STRICT configuration
    FROM retrieval.embedding_configuration('fixture-text-v1');
    ASSERT (configuration.provider,configuration.provider_model,
            configuration.provider_digest,configuration.dimensions,
            configuration.preprocessing)=
           ('fixture-provider','fixture-model',repeat('a',64),3,'lesson-mean-v1');
    ASSERT NOT EXISTS(SELECT FROM retrieval.embedding_configuration('missing'));
    ASSERT (SELECT count(*) FROM retrieval.embedding_pending('fixture-text-v1',100))=4;
    ASSERT (SELECT array_agg(edition_id ORDER BY edition_id)
            FROM retrieval.embedding_pending('fixture-text-v1',100))=ARRAY[
        '30000000-0000-0000-0000-000000000001'::uuid,
        '30000000-0000-0000-0000-000000000003'::uuid,
        '30000000-0000-0000-0000-000000000004'::uuid,
        '30000000-0000-0000-0000-000000000006'::uuid
    ];
    ASSERT NOT EXISTS(SELECT FROM retrieval.embedding_pending('missing',10));
    ASSERT NOT EXISTS(SELECT FROM retrieval.embedding_pending('fixture-text-v1',0));
    ASSERT NOT EXISTS(SELECT FROM retrieval.embedding_pending('fixture-text-v1',101));
    ASSERT NOT EXISTS(SELECT FROM retrieval.embedding_pending('fixture-text-v1',NULL));
    ASSERT NOT EXISTS(
        SELECT FROM retrieval.embedding_pending('fixture-text-v1',100)
        WHERE input_hash !~ '^[0-9a-f]{64}$'
    );
END
$test$;

DO $test$
DECLARE
    alpha_hash text;
    beta_hash text;
    gamma_hash text;
    other_hash text;
    delay interval;
    violated_constraint text;
BEGIN
    SELECT input_hash INTO STRICT alpha_hash
    FROM retrieval.embedding_pending('fixture-text-v1',100)
    WHERE edition_id='30000000-0000-0000-0000-000000000001';
    SELECT input_hash INTO STRICT beta_hash
    FROM retrieval.embedding_pending('fixture-text-v1',100)
    WHERE edition_id='30000000-0000-0000-0000-000000000003';
    SELECT input_hash INTO STRICT gamma_hash
    FROM retrieval.embedding_pending('fixture-text-v1',100)
    WHERE edition_id='30000000-0000-0000-0000-000000000004';
    SELECT input_hash INTO STRICT other_hash
    FROM retrieval.embedding_pending('fixture-text-v1',100)
    WHERE edition_id='30000000-0000-0000-0000-000000000006';

    ASSERT retrieval.defer_lesson_embedding(
        'fixture-text-v1','30000000-0000-0000-0000-000000000001',1,alpha_hash
    );
    ASSERT NOT EXISTS(
        SELECT FROM retrieval.embedding_pending('fixture-text-v1',100)
        WHERE edition_id='30000000-0000-0000-0000-000000000001'
    );
    SELECT next_attempt_at-clock_timestamp() INTO STRICT delay
    FROM retrieval.lesson_embedding_retry
    WHERE model_id='fixture-text-v1'
      AND edition_id='30000000-0000-0000-0000-000000000001';
    ASSERT delay BETWEEN interval '50 seconds' AND interval '61 seconds';

    FOR ignored IN 1..8 LOOP
        ASSERT retrieval.defer_lesson_embedding(
            'fixture-text-v1','30000000-0000-0000-0000-000000000001',1,alpha_hash
        );
    END LOOP;
    SELECT next_attempt_at-clock_timestamp() INTO STRICT delay
    FROM retrieval.lesson_embedding_retry
    WHERE model_id='fixture-text-v1'
      AND edition_id='30000000-0000-0000-0000-000000000001'
      AND failure_count=8;
    ASSERT delay BETWEEN interval '59 minutes' AND interval '61 minutes';
    UPDATE retrieval.lesson_embedding_retry
    SET deferred_at=clock_timestamp()-interval '2 seconds',
        next_attempt_at=clock_timestamp()-interval '1 second'
    WHERE model_id='fixture-text-v1'
      AND edition_id='30000000-0000-0000-0000-000000000001';
    ASSERT EXISTS(
        SELECT FROM retrieval.embedding_pending('fixture-text-v1',100)
        WHERE edition_id='30000000-0000-0000-0000-000000000001'
    );

    ASSERT NOT retrieval.defer_lesson_embedding(
        'fixture-text-v1','30000000-0000-0000-0000-000000000002',1,
        retrieval.lesson_embedding_input_hash('Beta old','Beta old body')
    );
    ASSERT NOT retrieval.defer_lesson_embedding(
        'fixture-text-v1','30000000-0000-0000-0000-000000000005',1,
        retrieval.lesson_embedding_input_hash('Draft','Draft body')
    );
    ASSERT NOT retrieval.defer_lesson_embedding(
        'missing','30000000-0000-0000-0000-000000000001',1,alpha_hash
    );
    ASSERT NOT retrieval.store_lesson_embedding(
        'fixture-text-v1','30000000-0000-0000-0000-000000000001',2,
        alpha_hash,'[1,0,0]'
    );
    ASSERT NOT retrieval.store_lesson_embedding(
        'fixture-text-v1','30000000-0000-0000-0000-000000000001',1,
        repeat('0',64),'[1,0,0]'
    );
    ASSERT NOT retrieval.store_lesson_embedding(
        'fixture-text-v1','30000000-0000-0000-0000-000000000001',1,
        alpha_hash,'[1,0]'
    );
    ASSERT NOT retrieval.store_lesson_embedding(
        'fixture-text-v1','30000000-0000-0000-0000-000000000001',1,
        alpha_hash,'[1,1,0]'
    );
    ASSERT retrieval.store_lesson_embedding(
        'fixture-text-v1','30000000-0000-0000-0000-000000000001',1,
        alpha_hash,'[1,0,0]'
    );
    ASSERT retrieval.store_lesson_embedding(
        'fixture-text-v1','30000000-0000-0000-0000-000000000001',1,
        alpha_hash,'[1,0,0]'
    );
    ASSERT NOT retrieval.store_lesson_embedding(
        'fixture-text-v1','30000000-0000-0000-0000-000000000001',1,
        alpha_hash,'[0,0,1]'
    );
    ASSERT NOT retrieval.defer_lesson_embedding(
        'fixture-text-v1','30000000-0000-0000-0000-000000000001',1,alpha_hash
    );
    ASSERT NOT EXISTS(
        SELECT FROM retrieval.lesson_embedding_retry
        WHERE model_id='fixture-text-v1'
          AND edition_id='30000000-0000-0000-0000-000000000001'
    );
    ASSERT retrieval.store_lesson_embedding(
        'fixture-text-v1','30000000-0000-0000-0000-000000000003',2,
        beta_hash,'[0.8,0.6,0]'
    );
    ASSERT retrieval.store_lesson_embedding(
        'fixture-text-v1','30000000-0000-0000-0000-000000000004',1,
        gamma_hash,'[0,1,0]'
    );
    ASSERT retrieval.store_lesson_embedding(
        'fixture-text-v1','30000000-0000-0000-0000-000000000006',1,
        other_hash,'[0,0,1]'
    );
    ASSERT NOT retrieval.store_lesson_embedding(
        'fixture-text-v1','30000000-0000-0000-0000-000000000007',1,
        retrieval.lesson_embedding_input_hash('Hidden','Hidden body'),'[1,0,0]'
    );
    ASSERT NOT EXISTS(SELECT FROM retrieval.embedding_pending('fixture-text-v1',100));

    BEGIN
        INSERT INTO retrieval.lesson_embedding(model_id,edition_id,revision,input_hash,embedding)
        VALUES('fixture-text-v1','30000000-0000-0000-0000-000000000005',1,
               retrieval.lesson_embedding_input_hash('Draft','Draft body'),'[1,0]');
        RAISE EXCEPTION 'wrong-dimension embedding inserted directly';
    EXCEPTION WHEN check_violation THEN
        GET STACKED DIAGNOSTICS violated_constraint=CONSTRAINT_NAME;
        ASSERT violated_constraint='lesson_embedding_vector';
    END;
    BEGIN
        INSERT INTO retrieval.lesson_embedding(model_id,edition_id,revision,input_hash,embedding)
        VALUES('fixture-text-v1','30000000-0000-0000-0000-000000000005',1,
               retrieval.lesson_embedding_input_hash('Draft','Draft body'),'[1,0,0]');
        RAISE EXCEPTION 'draft embedding inserted directly';
    EXCEPTION WHEN check_violation THEN
        GET STACKED DIAGNOSTICS violated_constraint=CONSTRAINT_NAME;
        ASSERT violated_constraint='lesson_embedding_content';
    END;
END
$test$;

DO $test$
DECLARE candidates uuid[];
BEGIN
    SELECT array_agg(source_id ORDER BY distance,source_id) INTO candidates
    FROM retrieval.vector_candidates('fixture-text-v1','[1,0,0]','en-US',NULL,NULL,10);
    ASSERT candidates=ARRAY[
        '30000000-0000-0000-0000-000000000001'::uuid,
        '30000000-0000-0000-0000-000000000003'::uuid,
        '30000000-0000-0000-0000-000000000006'::uuid
    ];
    ASSERT (SELECT distance FROM retrieval.vector_candidates(
        'fixture-text-v1','[1,0,0]','en-US',NULL,NULL,1
    ))=0.0;
    ASSERT (SELECT source_id FROM retrieval.vector_candidates(
        'fixture-text-v1','[1,0,0]','en-US','vector-other',NULL,1
    ))='30000000-0000-0000-0000-000000000006';
    ASSERT (SELECT source_id FROM retrieval.vector_candidates(
        'fixture-text-v1','[0,1,0]','pt-BR',NULL,NULL,1
    ))='30000000-0000-0000-0000-000000000004';
    ASSERT NOT EXISTS(SELECT FROM retrieval.vector_candidates(
        'fixture-text-v1','[1,0]','en-US',NULL,NULL,10));
    ASSERT NOT EXISTS(SELECT FROM retrieval.vector_candidates(
        'fixture-text-v1','[1,1,0]','en-US',NULL,NULL,10));
    ASSERT NOT EXISTS(SELECT FROM retrieval.vector_candidates(
        'fixture-text-v1','[1,0,0]','invalid',NULL,NULL,10));
    ASSERT NOT EXISTS(SELECT FROM retrieval.vector_candidates(
        'fixture-text-v1','[1,0,0]','en-US',NULL,NULL,0));
    ASSERT NOT EXISTS(SELECT FROM retrieval.vector_candidates(
        'fixture-text-v1','[1,0,0]','en-US','missing',NULL,10));
END
$test$;

-- Publishing a newer revision makes the historical vector ineligible immediately.
INSERT INTO content.lesson(
    program_id,curriculum_version,objective_id,lesson_id,revision,locale,
    title,body,source_urls,edition_id
) VALUES (
    'vector-fixture','1','objective','alpha',2,'en-US','Alpha new','Alpha new body',
    ARRAY['https://example.test/alpha'],'30000000-0000-0000-0000-000000000008'
);
INSERT INTO content.approval(
    program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale
) VALUES ('vector-fixture','1','alpha','en-US',2,'vector-reviewer','New vector fixture revision');

DO $test$
DECLARE old_hash text;
BEGIN
    old_hash := retrieval.lesson_embedding_input_hash('Alpha','Alpha body');
    ASSERT NOT retrieval.store_lesson_embedding(
        'fixture-text-v1','30000000-0000-0000-0000-000000000001',1,
        old_hash,'[1,0,0]'
    );
    ASSERT (SELECT count(*) FROM retrieval.vector_candidates(
        'fixture-text-v1','[1,0,0]','en-US','vector-fixture',NULL,10
    ))=1;
    ASSERT EXISTS(
        SELECT FROM retrieval.embedding_pending('fixture-text-v1',100)
        WHERE edition_id='30000000-0000-0000-0000-000000000008' AND revision=2
    );
END
$test$;

DO $test$
BEGIN
    ASSERT NOT has_table_privilege('embedding_worker_test','retrieval.embedding_model','SELECT');
    ASSERT NOT has_table_privilege('embedding_worker_test','retrieval.lesson_embedding','SELECT');
    ASSERT NOT has_table_privilege('embedding_reader_test','retrieval.lesson_embedding','SELECT');
    ASSERT has_table_privilege('embedding_registry_operator_test','retrieval.embedding_model','INSERT');
    ASSERT NOT has_table_privilege('embedding_registry_operator_test','retrieval.embedding_model','SELECT');
    ASSERT NOT has_table_privilege('embedding_registry_operator_test','retrieval.embedding_model','UPDATE');
    ASSERT NOT has_table_privilege('embedding_registry_operator_test','retrieval.embedding_model','DELETE');
    ASSERT NOT has_function_privilege('public','retrieval.embedding_configuration(text)','EXECUTE');
    ASSERT NOT has_function_privilege('public','retrieval.embedding_pending(text,integer)','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'retrieval.store_lesson_embedding(text,uuid,integer,text,vector)','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'retrieval.defer_lesson_embedding(text,uuid,integer,text)','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'retrieval.vector_candidates(text,vector,text,text,text,integer)','EXECUTE');
END
$test$;

SET LOCAL ROLE embedding_worker_test;
DO $test$
BEGIN
    ASSERT (SELECT preprocessing FROM retrieval.embedding_configuration('fixture-text-v1'))
        ='lesson-mean-v1';
    ASSERT EXISTS(SELECT FROM retrieval.embedding_pending('fixture-text-v1',10));
    BEGIN
        PERFORM count(*) FROM retrieval.embedding_model;
        RAISE EXCEPTION 'worker read raw model registry';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
END
$test$;
RESET ROLE;

SET LOCAL ROLE embedding_reader_test;
DO $test$
BEGIN
    ASSERT (SELECT count(*) FROM retrieval.vector_candidates(
        'fixture-text-v1','[1,0,0]','en-US',NULL,NULL,10
    ))=2;
    BEGIN
        PERFORM count(*) FROM retrieval.lesson_embedding;
        RAISE EXCEPTION 'reader read raw embedding rows';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
END
$test$;
RESET ROLE;

ROLLBACK;
