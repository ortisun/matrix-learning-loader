# Retrieval verification

The [grounded generation drill](../../docs/architecture/grounded-generation.md#deployment-and-verification) checks the separate generation queue and worker with an explicitly supplied local model. The [generation evaluation](../../docs/architecture/generation-evaluation.md) runs the same model adapter against a bilingual synthetic dataset and scores saved captures offline. Run `infrastructure/retrieval/verify-generation-approval.sh` to exercise the [model approval](../../docs/architecture/generation-model-approval.md) migration, receipt preservation and lease fencing without a provider.

Build the PostgreSQL image and prepare the Chromium and Rust/WASM dependencies using the [web verification instructions](../web/README.md). Run both optional retrieval channels together from the repository root.

```sh
VERIFY_RETRIEVAL_GRAPH=1 infrastructure/retrieval/verify-semantic.sh
```

The semantic harness starts a disposable Ollama 0.40.19 container, pulls the pinned Apache-2.0 `paraphrase-multilingual:278m` model, and verifies its 768-dimensional embeddings through the real worker and authenticated API. It binds the fixture to loopback and removes its container and volume on exit. To reuse an existing fixture with the same pins, pass `--origin http://127.0.0.1:PORT`. [Model license](https://ollama.com/library/paraphrase-multilingual%3A278m-mpnet-base-v2-fp16/blobs/43070e2d4e53)

The browser fixture covers a Portuguese query that finds a relevant lesson without an exact lexical match, compares an unrelated lesson, applies locale and program filters, and exercises private note isolation. The SQL fixtures cover projection refresh, permission checks, incompatible dimensions, stale revisions, idempotent writes, and outdated results. The pinned model has passed this functional drill. Representative bilingual relevance and throughput qualification remain pending. [Ollama embedding API](https://docs.ollama.com/api/embed) · [Model registry](https://ollama.com/library/paraphrase-multilingual)

## Configure the semantic channel

Register the evaluated model with an administrative connection after applying migrations. Use a new registry ID when changing the model digest or preprocessing. The current preprocessing normalizes the mean of normalized embeddings from bounded UTF-8 lesson chunks. It uses text embeddings and cosine distance.

```sql
INSERT INTO retrieval.embedding_model
    (id, provider, provider_model, provider_digest, dimensions,
     modality, distance, normalization, preprocessing_version)
VALUES ('multilingual-278m-v1', 'ollama', 'paraphrase-multilingual:278m',
        'ba13c2e06707cde2895d11e3c6e7905685edcca25861b93ccf15f692256e4339',
        768, 'text', 'cosine', 'unit', 'lesson-mean-v1');
```

Configure `RETRIEVAL_EMBEDDING_MODEL` with that registry ID and `RETRIEVAL_OLLAMA_ORIGIN` with an explicit loopback origin for both `learning-server` and `embedding-worker`. Configure the worker's `DATABASE_URL` with a restricted login. Grant both logins schema usage and execute access to `retrieval.embedding_configuration(text)`. Grant only the worker the pending, store and defer functions. Grant only the web login `retrieval.vector_candidates(text,public.vector,text,text,text,integer)`. [Test role grants](../web/verify.sh)

Run `embedding-worker` under supervision for continuous projection. `embedding-worker --once` processes one bounded batch. Keep the provider on loopback, disable its cloud features and keep the installed model tag stable during inference. The database retains source versions and retry state. Existing lexical and enabled graph results remain available when inference fails. Semantic retrieval is confined to public lessons.

## Schedule graph refresh

Enable `RETRIEVAL_GRAPH_ENABLED=true` for the server and grant its login `USAGE` on `retrieval` and `EXECUTE` on `retrieval.related_edition_paths(uuid[],text,integer)`, as shown in the web harness. The previous `retrieval.related_editions(uuid[],text,integer)` remains an ABI-compatible wrapper with its edition/revision result shape and existing grants. The new function requires its own execute grant; no additional AGE schema or table grants are needed.

Schedule refresh on the pinned `pg_cron` instance using a dedicated maintenance role granted `USAGE` on `cron` and `retrieval` and `EXECUTE` on `retrieval.refresh_context_if_dirty()`. Its function signature and grants remain unchanged. Use the connected maintenance role to schedule a refresh once per minute.

```sql
SELECT cron.schedule('retrieval-context-graph', '* * * * *',
                     'SELECT retrieval.refresh_context_if_dirty()');
```

A successful dirty refresh rebuilds the public projection and records the processed generation in the same transaction. A clean generation skips the rebuild. Lesson publication changes, program visibility changes, and prerequisite approvals invalidate the projection. The browser harness exercises the scheduled path. Corpus-scale rebuild measurements remain pending. [pg_cron](https://github.com/citusdata/pg_cron)

## Prerequisite projection and search

The projection adds `(dependent:Objective)-[:REQUIRES]->(prerequisite:Objective)` from the highest approved prerequisite release for each listed program and exact curriculum version. Each edge carries `release_revision` and `material_digest`. Objectives retain their program and curriculum scope, including prerequisite objectives awaiting a published lesson. Parameterized Cypher builds and traverses the graph. The graph stores identifiers, locale, and release metadata. [Authoring and review contract](../../docs/architecture/curriculum-prerequisites.md) · [Apache AGE prepared statements](https://age.apache.org/age-manual/master/advanced/prepared_statements.html)

Refresh preserves the `edition_count`, `objective_count`, and `relationship_count` fields. `relationship_count` counts `COVERS` edges. `objective_count` includes objectives linked only through prerequisites. `refresh_context_if_dirty()` retains its generation and refresh-status fields. Existing cron jobs can use the same command after applying the migration. [Projection migration](../../migrations/0045_prerequisite_graph_projection.sql)

Graph search follows the directed `REQUIRES` relation from dependent to prerequisite for up to three hops. Every objective stays in the anchor's exact program and curriculum version, and returned lessons use the requested locale and latest published revision. Valid intermediate objectives can await a published lesson. Within the graph channel, candidates rank by shortest validated distance. Same-objective lessons come first at distance zero. Search fusion then combines the channels. [Validated traversal migration](../../migrations/0047_validated_graph_paths.sql) · [Apache AGE directed matching](https://age.apache.org/age-manual/master/clauses/match.html)

Each path is revalidated against current relational publication and the active prerequisite declarations. Every prerequisite hop must match the active release's exact edge, revision, and material digest. A stale or forged hop makes that path ineligible. A newly approved release makes an old digest ineligible immediately; paths carrying the new digest become available after refresh. The planner reads the current PostgreSQL declarations directly.

The existing search API adds one deterministic `graph_path` per lesson receiving a graph contribution.

| Field | Meaning |
| --- | --- |
| `anchor_edition_id` | Approved lesson edition where expansion began. |
| `program_id` | Exact program code shared by every objective in the path. |
| `curriculum_version` | Exact curriculum version shared by every objective. |
| `objectives` | Ordered objective IDs from the anchor to the returned lesson's objective. |
| `prerequisite_release` | `{ "revision": number, "material_digest": string }` for prerequisite paths; the digest is lowercase SHA-256 hex. |

A same-objective path contains one objective and a null `prerequisite_release`. The API includes `graph_path` when a graph result contributes to the hit. When several paths reach a lesson, deterministic selection returns one shortest validated path. Explicit evidence capture stores retrieval provenance in PostgreSQL. The context route uses that provenance to return bounded, cited excerpts after revalidating every source. Model grounding and editorial validation of production CKS dependencies remain pending. [Graph path checks](../../tests/sql/retrieval-graph-paths.sql) · [Retrieval evidence API](../../docs/architecture/retrieval-evidence.md)
