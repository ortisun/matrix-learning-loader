# Grounded generation

The optional local generation adapter drafts short explanations from current reviewed public lessons in an owned evidence set. A user explicitly consents to submit a question and those excerpts to the configured local provider. The worker obtains the excerpts through the registered, workflow-scoped `learning.read_approved_passages` tool and returns an answer only after verifying the cited text. The Library's deterministic passage search remains available through its existing UI and API. [Retrieval evidence](retrieval-evidence.md) · [Agent tool registry](agent-tools.md)

## Learner API

```http
POST /api/retrieval/evidence-sets/{evidence}/generations
Content-Type: application/json
```

```json
{
  "request_id": "66c7decb-81f5-4638-8d61-474d37e553a4",
  "question": "Which controls limit workload communication?",
  "consent": true
}
```

`request_id` is a caller-generated UUID scoped to the exact tenant and learner. Scope covers the evidence set and original question. The trimmed question contains 1–512 Unicode characters. HTTP `202 Accepted` returns the job receipt for a new request or matching retry. A changed request under the same ID or a second pending request for the learner returns `409 Conflict`. Missing consent returns `403 Forbidden` when explicitly false and an invalid JSON body returns `422 Unprocessable Entity`. With no configured generation model, enqueue returns `503 Service Unavailable`.

```http
GET /api/retrieval/evidence-sets/{evidence}/generations/{request_id}
```

An owned receipt shows `queued`, `running`, `completed` or `failed`. Completed results carry `answer` with a policy, a status of `answered` or `insufficient_evidence`, and up to two claims. A claim includes generated text and a citation with the exact quote, source edition ID, revision, source hash and half-open Unicode character offsets into the excerpt sent to the model. Failed jobs report a bounded failure classification. HTTP `404 Not Found` conceals foreign IDs, `409 Conflict` suppresses stale evidence, `410 Gone` identifies the owner's deleted evidence or expired pending receipt, and `423 Locked` enforces strict examination. All responses are private and non-cacheable.

The question is stored while a job can run and is cleared when it reaches a terminal state. A ten-minute window governs pending jobs. The result and provenance remain with the evidence set. Deleting the set also removes its jobs and results. Pending jobs require independent expiry maintenance to clear data when the worker is stopped.

## Library workflow

From a Library result with eligible public lessons, open **Draft with AI**. Write a question and explicitly grant consent to send it and the relevant approved excerpts to the configured local model. The native form posts to `/{locale}/library/evidence/{evidence}/generate`. Its seal binds the session, locale, evidence ID and request ID. The checked option applies to that request. The form is available when the operator configures a generation model and the evidence has eligible public lesson material.

After submission the learner opens a receipt at `/{locale}/library/evidence/{evidence}/generations/{request_id}`. Refresh the receipt while the job is pending. A completed receipt shows the generated draft, exact verified quotes and links to their reviewed lesson editions. A failed or insufficient-evidence result describes the outcome. The compose page also shows up to ten recent requests for the authorized set, with creation time and current state. History rows contain receipt metadata. Opening an individual receipt revalidates the saved source set and its citations before showing the draft. Expired pending requests drop out of history. The draft links and form require a configured registry ID with a live approval. Completed drafts remain available after retirement while the evidence and reader grants remain valid.

Each cited claim can seed an editable flashcard. The learner confirms it explicitly before it joins the daily FSRS queue. [Flashcards from cited drafts](generated-flashcards.md)

A cited claim and its verified excerpt can also seed an editable evidence map in Excalidraw or Draw.io. The learner reviews the pair before choosing an editor. [Evidence maps from cited drafts](generated-diagrams.md)

A catalog manager can submit an edited lesson draft from a cited claim to Content Studio. The review queue shows the edited manuscript beside the original source snapshot, and publication requires independent approval of that exact revision. [Lesson drafts from cited generation](generated-lessons.md)

A learner can keep a cited claim in private agent memory for 7, 30 or 90 days. Selecting an episode shows its quotation and suggests a new, editable question from the public source title. Submitting the new question requires fresh consent. [Agent memory](agent-memory.md)

The English and Brazilian Portuguese screens render on the server. Question text stays in the form body and the authorized pending job. Receipt URLs use opaque IDs, responses use `Cache-Control: private, no-store`, and Library generation pages use `Referrer-Policy: no-referrer`. The existing strict-examination policy covers history, composition, submission and receipt reads.

## Authorization and validation

Claiming a job checks the originating session, tenant membership and learner-wide strict-examination state. The claim reserves a 45-second study permit and returns typed job and lease UUIDs with the question, locale and pinned model metadata. Its output omits source excerpts. In the transaction that installs the lease and increments the attempt, the claim creates a metadata-only authorization row for `learning.read_approved_passages` version 1. Existing strict-examination admission waits for the permit to finish or expire.

Before provider work, the worker starts a 35-second monotonic dispatch budget and invokes the Rust-registered descriptor with the exact job and lease. Its adapter calls `retrieval.read_generation_sources(uuid,uuid)` under a four-second database statement limit and a five-second total tool limit. The function requires the committed authorization row to predate its transaction. It rechecks the consented owning job, current attempt and lease, live session and membership, exact study permit, strict learner policy, current model binding, evidence context digest, deadlines and worker grants. Source text is released only when the bound lease, session, generation job and study permit each have more than 35 seconds remaining. The function returns up to four current approved public lesson excerpts as `generation::Source` values, including an authorized empty array. SQL `NULL` represents refusal. Without source authority the worker does not call the provider. Notes and private excerpts stay out of the model request. An empty authorized projection completes with `insufficient_evidence` through Rust.

The tool has zero incremental model charge. The claim records the job, attempt, tool version and pinned source count in `agent_tools.execution`. The first committed source read records its execution time. Exact replay preserves that time. An aborted source-read transaction leaves the prior authorization record intact. The row stores no question, excerpt, secret or lease token. It follows the generation job when evidence or learner deletion removes that job. The web and worker roles receive no raw ledger access. Completion requires an execution timestamp for the same attempt and a current study permit. Provider work runs outside a PostgreSQL transaction under the remaining monotonic budget and the existing 30-second maximum. A lease can recover once after worker interruption within the original authorization window. [Agent tool registry](agent-tools.md)

The local adapter sends a system message and structured question and excerpt data in separate messages. It requests the response JSON schema and attests the configured manifest around inference. When eligible verbatim snippets are available, the schema enumerates quote choices. The Rust verifier accepts only current citation IDs and unique verbatim quotes within the supplied excerpts. It derives source identity and offsets on the server and rejects malformed or unverified output. Validation establishes quotation fidelity and provenance. A separate pilot measures claim support and abstention on versioned synthetic cases. [Ollama chat API](https://docs.ollama.com/api/chat) · [Structured outputs](https://docs.ollama.com/capabilities/structured-outputs) · [Generation evaluation](generation-evaluation.md)

## Deployment and verification

Apply migrations through 0059 and use the [model approval workflow](generation-model-approval.md). Set `RETRIEVAL_GENERATION_MODEL` to an enabled and reviewed registry ID for the web process. Run `generation-worker` with its own `DATABASE_URL` and `RETRIEVAL_GENERATION_OLLAMA_ORIGIN`, an explicit loopback origin. Configure the local Ollama service without cloud execution and protect the installed model configuration.

```sql
GRANT USAGE ON SCHEMA retrieval TO learning_web, generation_worker;
GRANT EXECUTE ON FUNCTION retrieval.enqueue_generation(text, uuid, uuid, text, text, boolean),
    retrieval.read_generation(text, uuid, uuid), retrieval.generation_model_available(text),
    retrieval.library_generations(text, uuid) TO learning_web;
GRANT EXECUTE ON FUNCTION retrieval.claim_generation(),
    retrieval.read_generation_sources(uuid, uuid),
    retrieval.finish_generation(uuid, uuid, text, jsonb) TO generation_worker;
GRANT USAGE ON SCHEMA retrieval TO learning_maintenance;
GRANT EXECUTE ON FUNCTION retrieval.expire_generation_jobs() TO learning_maintenance;
```

Use the existing web examination and retrieval context grants. Run bounded cleanup under the dedicated maintenance role on a recurring schedule through PostgreSQL `pg_cron`. Keep the raw tables and context helpers private. The worker processes one job at a time and uses `--once` for a single poll.

Migration 0059 intentionally changes the internal claim output by removing its source array. Stop old generation workers before applying the migration, then deploy the new worker and precise function grant. Existing leased jobs expire naturally or recover under the next attempt while the original consent window permits execution. Completed history and learner API contracts are unaffected.

With `USAGE` on `cron`, the maintenance role can install the expiry schedule.

```sql
SELECT cron.schedule('grounded-generation-expiry', '* * * * *',
    'SELECT retrieval.expire_generation_jobs()');
```

```sh
cargo build --locked -p learning-server -p generation-worker
cargo test --locked -p learning-domain -p generation-worker
npm ci --prefix tests/browser
(cd tests/browser && npx playwright install chromium)
infrastructure/retrieval/verify-generation.sh http://127.0.0.1:11434 MODEL:TAG MANIFEST_DIGEST
infrastructure/retrieval/verify-generation-approval.sh
infrastructure/postgres/verify-app.sh
```

On 2026-11-30 the functional drill passed through migration 0059 with Ollama `0.40.19` and `qwen2.5:0.5b` manifest `a8b0c51577010a279d933d14c2a8ab4b268079d44c5c8830c0a93900f1827c67`. Chromium submitted a consented draft and opened the verified citation. PostgreSQL verified claim-time authorization, strict examination denial, exact tool replay, the 35-second authority floor and restricted grants. The upgrade drill exercised an in-flight legacy job and preserved completed history. The backup drill restored the execution record and processed a restored job under the worker role. Release qualification still needs a deployed model selection policy, an independently annotated educational corpus, and representative load and recovery measurements. [Generation evaluation](generation-evaluation.md) · [Model details and license](https://ollama.com/library/qwen2.5:0.5b)
