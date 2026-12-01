BEGIN;
CREATE TABLE concept (
    id int PRIMARY KEY,
    tenant int NOT NULL,
    embedding vector(3) NOT NULL,
    artifact bytea NOT NULL
);
INSERT INTO concept VALUES
    (1, 10, '[1,0,0]', decode('00ff', 'hex')),
    (2, 10, '[0,1,0]', decode('01', 'hex')),
    (3, 20, '[1,0,0]', decode('02', 'hex'));
CREATE TABLE job (id int PRIMARY KEY, lease_token uuid NOT NULL);
SELECT cron.schedule('enqueue', '1 second',
    $$INSERT INTO job VALUES (7, 'a45f5785-d5a5-4cb1-8c3e-a56dccd8cfca') ON CONFLICT DO NOTHING$$);
LOAD 'age';
SET LOCAL search_path = ag_catalog, public;
SELECT create_graph('knowledge');
SELECT * FROM cypher('knowledge', $$
    CREATE (:Concept {id: 1})-[:REQUIRES]->(:Concept {id: 2})
$$) AS (result agtype);
COMMIT;
