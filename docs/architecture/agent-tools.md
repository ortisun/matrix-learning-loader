# Agent tool registry

The initial Agent Tool Registry slice exposes one bounded read operation to the grounded-generation workflow. Retrieval owns the rule that selects current approved public lesson excerpts. The Agents capability owns the Rust descriptor, workflow dispatch, authorization record, and execution receipt. The generation worker consumes the result before it invokes the configured provider. [Foundation design](foundation.md) · [Grounded generation](grounded-generation.md)

This slice addresses criterion 30 with two tool contracts. General agent planning, external tool discovery and additional tool families remain later work.

## Registered contract

The Rust registry contains a static descriptor with the following values.

| Descriptor field | Version 1 value |
| --- | --- |
| Identifier | `learning.read_approved_passages` |
| Version | `1` |
| Description | Read the bounded current public lesson evidence authorized for one consented grounded-generation lease |
| Input schema | `ApprovedPassagesRequest` with exact canonical v4 UUIDs for `job_id` and `lease_id` |
| Output schema | `Vec<generation::Source>` with zero to four entries |
| Required permission | `ConsentedGroundedDraftLease` and `StudyAccess` for the current workflow lease |
| Side-effect class | Read-only domain operation with authorization and execution metadata |
| Database limit | A four-second PostgreSQL statement timeout |
| Database call limit | Five seconds including pool acquisition and the statement |
| Dispatch budget | A 35-second Rust monotonic deadline started before the tool call |
| Resource limit | One bounded source projection with at most four approved public lesson excerpts |
| Cost estimate | Zero incremental model charge and zero provider calls |
| Approval requirement | Explicit consent recorded for the originating generation request and valid for its current authorization window |
| Idempotency | Exact replay for the same job, lease, and attempt |
| Refusal result | SQL `NULL`, mapped to a denied tool outcome |

Each `generation::Source` carries the existing bounded fields `citation`, `source_id`, `revision`, `content_hash`, `title`, and `excerpt`. Rust rejects unknown fields, oversized values, unknown tool identifiers, and unsupported versions. Registry dispatch belongs to the grounded-generation worker after a successful claim. The database enforces the permissions declared by the registry. Provider output and retrieved text have no path to request another tool invocation.

The registry provides fixed error classifications for invalid input, invalid output, resource limits and unavailable authority. The worker reports a bounded failure stage for storage failures and timeouts. Authority failures share the denied outcome across tenant, learner, lease, consent, examination and source-policy causes.

## Laboratory lesson tool

`learning.read_approved_lesson` version 1 serves the laboratory draft workflow. It takes exact v4 UUIDs for `request_id` and `lease_id` and returns `LessonSource`, a title of up to 512 characters and an excerpt of up to 6,000 characters. It requires `ConsentedLaboratoryDraftLease` and `CatalogAuthoring`, is read-only, has zero model cost, a five-second limit and per-lease idempotency, and is neither model-callable nor advertised.

`simulation.claim_scenario_generation()` releases no lesson text. In the claim transaction it records an authorization row in `agent_tools.laboratory_execution` for the current attempt. `simulation.read_scenario_generation_source(uuid,uuid)` returns the lesson only for the current lease, when that authorization comes from an earlier transaction, the lesson approval, model pin and catalog manager role still hold, and the request has not expired. It records the first execution time and returns SQL `NULL` otherwise. `finish_scenario_generation` accepts a document only after that execution, and a refused read ends the attempt as `unavailable` without a provider call. The ledger follows its generation request on deletion. [Laboratory drafts](generated-laboratories.md)

## Invocation and authorization

`retrieval.claim_generation()` reserves the job and returns job and lease UUIDs with the question, locale and pinned model identifiers. Its result omits excerpts. In the transaction that installs the lease and increments the attempt, the claim records authorization and the size of the pinned projection for `learning.read_approved_passages` version 1. The execution time remains empty until the first read.

The worker calls the registered tool with the exact job and lease before building a prompt. The adapter invokes `retrieval.read_generation_sources(uuid,uuid)`. Its transaction requires the committed authorization row to predate the source read. The source function cannot create its own authorization. This ordering leaves a durable audit record when the worker aborts or loses the source-read transaction.

The database function rechecks all of the following conditions within its bounded statement.

- The job exists, belongs to the consented grounded-generation purpose, and is in the leased state.

- The supplied lease is the current lease for that job and maps to the authorized current attempt number.

- The committed authorization row identifies this job, attempt, tool, and version.

- The original session is live and belongs to a live membership for the same tenant and learner.

- The exact study permit exists for the job, lease, session, tenant, and learner.

- Learner-wide strict examination policy allows study assistance.

- The pinned model identifier, provider model, digest, and approval still match a live model binding.

- The bound lease, session, generation job, and study permit each have more than 35 seconds remaining when source text is released.

- The worker holds the registered workflow permission and the precise database execute grant.

- The current evidence projection is owned by the same tenant and learner.

- Every returned item is a current approved public lesson excerpt and the bounded projection matches the evidence context digest recorded for this lease.

A successful authorized read returns a JSON array with zero to four `generation::Source` values. The database checks the original source count and records the first successful execution time in the read transaction. Exact replay preserves it. An empty array is an authorized execution and completes through Rust as `insufficient_evidence` without a provider request.

Rust starts a 35-second monotonic dispatch budget before invoking the tool. The database and decoding work consume that same budget. Provider inference is capped by the remaining dispatch budget and the existing 30-second provider maximum. A late claim, a late source read, or an exhausted dispatch budget ends without starting inference.

Any authorization refusal returns SQL `NULL`. The worker treats `NULL`, timeout, and invalid output as absent source authority and does not call the provider. An expired lease cannot replay a prior attempt. A replacement lease increments the job attempt and creates its own authorization row after a fresh claim check. Repeating the exact current job and lease returns the same deterministic projection while its context digest remains current. A changed or withdrawn source makes the authorization fail closed.

## Authorization record, receipt, and retention

Migration 0059 adds `agent_tools.execution`. One row begins as the tool authorization for a job attempt and becomes the execution receipt after the first successful source read.

| Column | Stored value |
| --- | --- |
| `job_id` | The owning generation job UUID |
| `attempt_no` | The authorized generation attempt |
| `tool_id` | `learning.read_approved_passages` |
| `tool_version` | `1` |
| `authorization_xid` | The top-level transaction ID recorded on claim |
| `authorized_at` | The database time at claim |
| `executed_at` | Null until the first authorized source read, then its database time |
| `source_count` | The pinned count from zero through four |

The key is the job, attempt number, tool identifier, and tool version. Exact replay keeps the first execution time and pinned source count. The row contains no question, excerpt, title, source identifier, citation, session material, credential, lease token, provider payload, or secret.

The execution row references the generation job with `ON DELETE CASCADE`. Evidence-set deletion and learner membership deletion already remove the generation job, so the same cascade removes its tool records. The raw ledger has no grants for the web role or worker role. The claim and source-read security-definer functions own authorization insertion and receipt promotion. The worker receives source data through the bounded function result and receives no table access.

Valid generation completion requires an execution timestamp for the current job attempt, tool identifier and version. Completion also rechecks the exact current study permit.

## Database grants

The existing `generation_worker` role receives one additional precise grant.

```sql
GRANT EXECUTE ON FUNCTION retrieval.read_generation_sources(uuid,uuid) TO generation_worker;
```

The role receives no raw grants on retrieval jobs, evidence records, identity records, examination permits, or `agent_tools.execution`. The web role receives no tool-function or execution-ledger grant. Default and `PUBLIC` privileges remain revoked.

## Migration and rollout

Migration 0059 creates the execution ledger, adds the restricted source function, changes the claim projection, and makes current-attempt receipt validation part of completion. Operators stop every old generation worker before applying the migration. The old worker expects sources in the claim result, so mixed worker versions are unsupported.

After the old workers stop, existing leased jobs expire naturally. A job can recover under its next attempt while the original consent window still permits execution. The new worker is deployed after migration 0059 and the precise function grant. Completed history is unchanged because completed answers and their existing provenance stay on the generation job. Learner API request and receipt contracts are unchanged.

## Local validation

The Rust tests cover registered dispatch, schema version and shape, resource bounds, and provider abstention on empty or invalid context and expired authority. The functional drill uses PostgreSQL and a pinned local model with a bilingual learner flow. The upgrade drill checks that an original lease retains its study permit and requires a new attempt before the tool can run. The recovery drill checks that PostgreSQL restores the completed tool receipt and that recovered pending work can execute through a restricted role.

```sh
cargo test --locked -p learning-domain -p generation-worker
infrastructure/retrieval/verify-generation.sh http://127.0.0.1:11434 MODEL:TAG MANIFEST_DIGEST
infrastructure/retrieval/verify-generation-approval.sh
infrastructure/postgres/verify-app.sh
```

The PostgreSQL fixtures cover committed authorization, exact replay, a recovered next attempt, source withdrawal, missing or short study permits, a replaced lease, and strict examination denial. An aborted source-read transaction keeps the committed authorization and leaves the execution timestamp empty. The fixtures check the current-attempt completion gate and enforce the worker's narrow grant. The migration and backup drills preserve completed history. Deployed worker isolation and representative load measurements remain pending.

The local MCP lesson adapter exposes consent-scoped published resources through its own credentials. The generation passage tool continues to require the exact workflow lease and authorization described above. [MCP lesson access](mcp-lessons.md)
