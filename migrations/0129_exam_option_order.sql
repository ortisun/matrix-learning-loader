BEGIN;

-- Editorial opt-in for original, independent options only. The catalog
-- may be imported after migrations. External papers and ordered choices
-- retain their authored order, as do all attempts already in progress.
CREATE TABLE examination.independent_options (
    blueprint_id uuid PRIMARY KEY,
    program_id text NOT NULL
);
REVOKE ALL ON examination.independent_options FROM PUBLIC;

INSERT INTO examination.independent_options (blueprint_id, program_id) VALUES
    ('4035f10d-eeaf-44b6-a12f-9a2d670efc85', 'cca'),
    ('f3f9d776-27cb-49b6-a8a6-303ae10b8709', 'cca'),
    ('ce5ca7ae-9d5d-43dd-a726-c3e09a9c6d47', 'ckne'),
    ('f3795954-a027-4555-9e13-a3bdfe01b97c', 'ckne'),
    ('8d2519bd-d7c7-5b7a-b1d6-05f7530ebc3c', 'cks'),
    ('c1239610-5ff0-5de5-8888-6d3a7ce04a5b', 'cks'),
    ('d49ad52a-b677-4f88-ac81-dec76fab4211', 'ica'),
    ('d500ad2d-b79e-4846-a276-33dc69be0913', 'ica'),
    ('8b5747d5-04cb-468e-a230-d7711a1f16a0', 'kca'),
    ('97b26dc1-dc1e-413a-a6a1-75384a525f31', 'kca'),
    ('08e4914d-229a-4446-aaf6-b995c267dff5', 'kcna'),
    ('948005e4-e626-4465-a82f-1fd7337ff640', 'kcna'),
    ('3da91090-03f5-46f8-a0f8-41e6c73589d0', 'kcsa'),
    ('240972ff-9920-4779-af6a-ce9c837d1653', 'kcsa'),
    ('7b35e4b7-9987-4e8c-a058-e88efc345ef6', 'otca'),
    ('d99cf62f-48aa-4400-b106-3caee79674fe', 'otca'),
    ('6a6cda3c-27ba-4e99-bec5-838c75db0bb1', 'pca'),
    ('ab4bdf74-38cb-4f46-a61b-e762e3bc31d0', 'pca'),
    ('a7ec8f17-6902-4637-a803-cd14b91edb06', 'lfcs'),
    ('3e2200cc-2607-48da-ac88-d7b972fc6fea', 'lfcs');

-- start_attempt snapshots items in ordinal order. Pick a random least-used
-- slot for the key among questions with the same number of choices. Shuffle
-- the distractors separately. IDs, feedback and grading stay unchanged.
CREATE FUNCTION examination.arrange_options() RETURNS trigger
LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $f$
DECLARE
    width integer := jsonb_array_length(NEW.options);
    slot integer;
    answer jsonb;
    others jsonb;
BEGIN
    IF width < 3 OR NOT EXISTS (
        SELECT FROM examination.attempt a
        JOIN examination.blueprint b ON b.id=a.blueprint_id
        JOIN examination.independent_options p
          ON p.blueprint_id=b.id AND p.program_id=b.program_id
        WHERE a.id=NEW.attempt_id
    ) THEN RETURN NEW; END IF;

    SELECT position INTO slot
    FROM generate_series(0,width-1) AS positions(position)
    LEFT JOIN examination.attempt_item i
      ON i.attempt_id=NEW.attempt_id AND jsonb_array_length(i.options)=width
     AND i.options->position->>'id'=i.correct_option_id
    GROUP BY position ORDER BY count(i.ordinal),random() LIMIT 1;

    SELECT value INTO STRICT answer FROM jsonb_array_elements(NEW.options)
    WHERE value->>'id'=NEW.correct_option_id;
    SELECT jsonb_agg(value ORDER BY random()) INTO others
    FROM jsonb_array_elements(NEW.options) WHERE value->>'id'<>NEW.correct_option_id;
    NEW.options := jsonb_insert(others,ARRAY[slot::text],answer);
    RETURN NEW;
END
$f$;
REVOKE ALL ON FUNCTION examination.arrange_options() FROM PUBLIC;
CREATE TRIGGER arrange_exam_options BEFORE INSERT ON examination.attempt_item
FOR EACH ROW EXECUTE FUNCTION examination.arrange_options();

COMMIT;
