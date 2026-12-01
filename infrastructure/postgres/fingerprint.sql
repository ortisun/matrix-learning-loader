LOAD 'age';
SET search_path = ag_catalog, public;
SELECT extname || '=' || extversion FROM pg_extension ORDER BY extname;
PREPARE prerequisites(agtype) AS
    SELECT required FROM cypher('knowledge', $$
        MATCH (c:Concept)-[:REQUIRES]->(r:Concept)
        WHERE c.id = $concept RETURN r.id
    $$, $1) AS (required agtype);
EXECUTE prerequisites('{"concept":1}');
SELECT string_agg(id::text, ',' ORDER BY embedding <-> '[1,0,0]', id)
FROM concept WHERE tenant = 10;
SELECT id, encode(digest(artifact, 'sha256'), 'hex') FROM concept ORDER BY id;
SELECT id, lease_token FROM job ORDER BY id;
