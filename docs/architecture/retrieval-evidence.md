# Retrieval evidence sets

An authenticated learner can explicitly save the provenance of a search result. Retrieval owns the saved set and validates its references against the current content, workspace and curriculum authorities. Ordinary search reads without writing. Retrieval can assemble a bounded context from a saved set while keeping source bodies in their owning domains.

## HTTP contract

Create a set with a fresh UUID and a JSON request.

```http
POST /api/retrieval/evidence-sets
Content-Type: application/json
```

```json
{
  "request_id": "bd705dc9-221c-4097-837b-e217fe4ebdca",
  "search": {
    "query": "review the prerequisites for this objective",
    "locale": "en-US",
    "limit": 10
  }
}
```

`search` requires `query` and `locale` and accepts optional `program`, `curriculum` and `limit`. Filters use the program code and exact curriculum version. Locales are `en-US` and `pt-BR`. The trimmed query must contain 1–2,000 characters. The result limit is 1–20 and defaults to 20. Validation rejects unknown JSON fields. The POST body is limited to 16 KiB.

| Operation | Successful response |
| --- | --- |
| `POST /api/retrieval/evidence-sets` | `201 Created` for a new set or `200 OK` for an owned retry |
| `GET /api/retrieval/evidence-sets/{id}` | `200 OK` with the owned, currently valid record |
| `GET /api/retrieval/evidence-sets/{id}/context` | `200 OK` with bounded source excerpts from the owned, currently valid record |
| `POST /api/retrieval/evidence-sets/{id}/passages` | `200 OK` with matching quoted passages or an explicit insufficient-evidence outcome |
| `DELETE /api/retrieval/evidence-sets/{id}` | `204 No Content` after purging the owned set |

Successful capture and manifest reads contain the record directly as JSON. It includes `id`, `locale`, nullable `program` and `curriculum`, `channels`, nullable `embedding_model`, `ranking_policy`, `created_at` and ordered `items`.

The request UUID identifies one immutable set within the exact tenant and learner membership. A retry returns the original valid record. Use a new UUID to capture a new search. Any authorized session for that exact membership can recover the set.

An owned set whose sources no longer validate returns only `409 Conflict`. An owned deleted ID returns `410 Gone` on retrieval or a create retry. Foreign and missing IDs return `404 Not Found`. A strict examination restriction returns `423 Locked`. An invalid or expired session returns `401 Unauthorized`.

## Captured provenance

A set records up to twenty distinct sources. Each item holds its source kind and UUID, exact revision, content hash, final rank, contributing channel ranks and optional validated graph path. The hash covers the exact title and body read from the authorized SQL source. Fusion records the reciprocal-rank policy with constant 60, so channel positions and final ordering remain inspectable.

The stored locale and optional program and curriculum filters constrain source validation. Private notes require an explicit match to the exact tenant and author. Capture validates the complete set against a coherent database snapshot before accepting it.

A graph contribution retains the approved anchor edition, exact program and curriculum, ordered objective path and prerequisite release revision and digest. Every hop must still match the active reviewed declaration when the set is saved or read. The existing graph path bound is three prerequisite edges. [Prerequisite provenance](curriculum-prerequisites.md) · [Graph retrieval contract](../../infrastructure/retrieval/README.md#prerequisite-projection-and-search)

When semantic retrieval runs, capture checks the runtime provider digest against the model registry and stores the matching configuration. That snapshot documents the model used for the original search.

## Context assembly

The context route returns `evidence_id`, `locale`, `policy`, `characters`, `omitted` and an ordered `sources` array. Each source contains `citation`, `rank`, `kind`, `source_id`, `revision`, `content_hash`, `graph_path`, `title`, `excerpt` and `truncated`. A citation such as `S2` identifies the second-ranked source within that evidence set. A null graph path denotes a source returned without a graph contribution.

The `ranked-prefix/1` policy uses the saved order and clips titles to 256 characters and excerpts to 4,096 characters. It emits up to eight sources and stops before exceeding 16,000 combined title and excerpt characters. A source with body text needs room for its bounded title and at least one body character. Lengths use Unicode characters. `truncated` indicates clipping within a returned source, while `omitted` counts complete sources beyond the budget. A valid empty set returns an empty array and zero counts.

PostgreSQL validates the complete manifest and reads the exact source revisions in one snapshot. A committed source change visible to that snapshot invalidates the entire context, including when the changed source falls outside the returned prefix. Under concurrent edits a successful read reflects the authorized snapshot. PostgreSQL caps candidate count and per-source text before data crosses the SQL boundary. Rust applies the combined budget, builds citation labels and produces the JSON response. Excerpts are untrusted data. The read uses no model calls or additional storage. [Context migration](../../migrations/0049_retrieval_context.sql) · [Rust assembly](../../apps/server/src/retrieval_evidence.rs)

## Extractive passages and the learner library

Send `{"question":"Which controls limit workload communication?"}` to the passage endpoint for an owned evidence set. The trimmed question must contain 1–512 Unicode characters. Unknown JSON fields and invalid question lengths return `422 Unprocessable Entity`. The request body limit is 8 KiB.

The `extractive-passages/1` policy finds up to three bounded spans containing informative question terms. More distinct matching terms rank higher, with saved source order and position breaking ties. The Rust validator resolves each citation inside the exact authorized context, rejects invalid or overlapping spans and obtains the quote directly from its source. The response fields are `evidence_id`, `context_policy`, `policy`, `status` and `passages`. The status is `found` when quotes are returned or `insufficient_evidence` with an empty list. Each quote includes `citation`, `kind`, `source_id`, `revision`, `content_hash`, `title`, `text`, `start` and `end`. Offsets are zero-based and half-open in Unicode characters relative to the context excerpt. Each quote contains at most 500 characters. The result measures term matches and source fidelity. Semantic entailment and generated prose are outside this policy.

The learner opens `/{locale}/library` from the program catalog and submits a native form. The page explains that the search saves private source references. The server signs each request ID for the exact session and locale. Replaying that ID redirects to the original saved sources at `/{locale}/library/evidence/{id}`. The request URL, evidence set and saved-source page omit the question. A saved source page revalidates the same membership and source versions before showing excerpts. Lesson links point to the original reviewed edition. Both locales render without scripts.

The passage endpoint uses the existing context authority and performs no additional writes or model calls. Library search uses the existing configured channels, including the local embedding provider when enabled. Passages are selected in Rust after search. All pages and endpoints remain under strict examination admission. [Passage domain rules](../../crates/learning/src/retrieval.rs) · [Library adapter](../../apps/server/src/library.rs)

## Freshness, privacy and deletion

Reading a set revalidates source ownership, publication, revision, content hash and graph provenance. Withdrawing a lesson, changing a referenced note or replacing the applicable prerequisite release can make the set stale. The API returns no partial manifest on that path. A stale owned set can still be deleted.

Deleting a note cascades to its evidence items. The parent retains the expected source count, so a subsequent read detects the incomplete set and returns stale. Explicit deletion purges the set and all its children, retaining only an opaque tombstone keyed by tenant, learner and request UUID. That tombstone prevents an interrupted or delayed create retry from recreating a purged record. Membership deletion cascades to the sets, items and tombstones.

Stored evidence contains private learner metadata. Responses use `Cache-Control: private, no-store`. Browser mutations use the session cookie and either a JSON POST or an HTTP DELETE. The adapter rejects cross-origin browser mutations.

Strict examination admission applies to the HTTP routes. The SQL operations also derive exact membership scope through `workspace.mistake_authority`, enforce the stable user's strict restriction and recheck session validity after waits. A capture that loses authority cannot commit a record or return a manifest.

## Runtime permissions and deployment

Apply migration 0049 and its prerequisites before deploying the server binary. Grant the runtime role `USAGE` on `retrieval` and execute access to the functions below. [Evidence migration](../../migrations/0048_retrieval_evidence_sets.sql)

```sql
GRANT EXECUTE ON FUNCTION
    retrieval.save_evidence_set(text, uuid, jsonb),
    retrieval.read_evidence_set(text, uuid),
    retrieval.read_evidence_context(text, uuid),
    retrieval.delete_evidence_set(text, uuid),
    retrieval.lesson_embedding_input_hash(text, text)
TO learning_web;
```

Replace `learning_web` with the deployment's restricted web login. The evidence endpoint uses these functions for capture, retrieval and deletion. The existing lexical, graph and semantic grants support both search and capture. [HTTP adapter](../../apps/server/src/retrieval_evidence.rs) · [Search adapter](../../apps/server/src/search.rs)

## Remaining work

The optional grounded generation API uses a consented local model job and validates quotes against the public lesson projection of the evidence set. Semantic evaluation of generated claims and automatic evidence-set expiry remain pending. [Grounded generation](grounded-generation.md)
