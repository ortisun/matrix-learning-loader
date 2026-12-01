# Laboratory drafts from a model

A catalog manager can ask a separately approved model, local through Ollama or hosted by OpenAI, to propose an artifact-integrity exercise from one approved lesson edition. The proposal becomes an ordinary scenario studio draft only after Rust composes and validates it. Runtime qualification and independent review then apply unchanged. [Scenario studio](scenario-studio.md)

## What the model controls

The model returns a title, a short context and two to four candidate text files, naming the approved one. The schema forbids other fields. Rust rejects duplicate or unsafe names, the reserved reference file name, empty or oversized files and candidates with identical bytes, so exactly one candidate matches the approved digest.

The server composes everything that affects grading and identity:

| Field | Source |
|---|---|
| Scenario code | `generated-` and the request UUID |
| Version, objective, source | Version 1, the cited lesson's objective and its first HTTPS reference |
| Instructions | The model's context followed by a fixed task sentence in the lesson language, with the `/input`, `/work/release` and `/work/checksum` paths |
| Reference file and criteria | `reference.sha256`, 70 points for matching bytes and 30 for the recorded digest |

The composed text must pass the studio's `Document::load`. An ignored test runs real container qualification on a composed draft. [Contract](../../providers/container/src/generated.rs)

## Model approval and queue

An approval covers one prompt policy. Laboratory drafts use `laboratory-draft/1` and their own registry, `simulation.scenario_generation_model`. A trigger prevents either registry from referencing the other's approval, and a laboratory model pin is immutable.

`simulation.author_request_scenario_generation` requires an authorized catalog manager, explicit consent, an approved lesson edition in English or Brazilian Portuguese with an HTTPS reference, and an enabled laboratory model. A manager can have one pending request. An exact retry replays, and a changed request under the same ID conflicts. Pending requests expire after ten minutes.

`laboratory-draft-worker` claims one job with a two-minute lease. The claim rechecks the lesson approval, the model pin and the requester's catalog manager role and authorizes the registered `learning.read_approved_lesson` tool for that attempt. The worker then invokes the tool, which releases the lesson title and up to 6,000 characters of its body and records the execution. The lesson is sent as data in a separate message. [Agent tool registry](agent-tools.md#laboratory-lesson-tool) The worker verifies the provider pin before and after inference, composes the document and records it. PostgreSQL accepts the result only for the current lease and only when its code, version, objective and source match the server scope. A provider failure retries once. Invalid output fails without a document.

## Providers

Each registry entry names its provider. `ollama` entries use a pinned local tag and manifest digest. `openai` entries pin a dated snapshot, such as `gpt-5.5-2026-04-23`, with the digest of `openai-model:` and the snapshot ID. Undated aliases are refused. The job copies the provider at request time and the worker routes it to the matching adapter. The OpenAI adapter sends a strict JSON-schema request with `store` disabled, checks the snapshot before and after inference and rejects a refusal, an unfinished answer or a different reported model. It has a 90-second deadline inside the two-minute lease. The request page names the provider and snapshot in the consent text. [ADR 0012](../adr/0012-hosted-model-provider.md)

## Studio intake

When the web process has `LABORATORY_GENERATION_MODEL`, **New draft** in Lab scenarios links to **Generate a lab draft**. The manager selects an approved lesson in the chosen curriculum, confirms that it may be sent to the local model, and submits. The receipt page shows the request state. A completed draft shows the title, the context with the fixed task sentence, the candidate file names and which one carries the approved digest. The composed document is editable in a text area.

**Save as scenario draft** posts to the existing studio save with the generation request ID as the studio request ID. The saved scenario therefore has the same ID as its generation request, and the studio parser, objective check, qualification queue and independent review apply as for a hand-written draft. A failed or expired request offers no save.

## Deployment

Apply migrations 0086 and 0087. Grant the web login `author_request_scenario_generation`, `author_scenario_generation` and `author_scenario_generation_sources`, and set `LABORATORY_GENERATION_MODEL` to the enabled registry ID. Give a dedicated worker login usage on `simulation` and execute on `claim_scenario_generation()`, `read_scenario_generation_source(uuid,uuid)` and `finish_scenario_generation(uuid,uuid,text,jsonb)`. Migration 0090 adds the tool. Run `laboratory-draft-worker` with that login's `DATABASE_URL` and at least one provider: `LABORATORY_GENERATION_OLLAMA_ORIGIN`, an explicit loopback origin, or `MATRIX_AI_API_KEY` for OpenAI. Migration 0091 adds the provider. Register the model only after recording a `laboratory-draft/1` approval.

## Verification

`VERIFY_GENERATED_LABS=1 infrastructure/web/verify.sh` starts a deterministic loopback stand-in that serves a model pin and one fixed proposal. Chromium requests a draft, checks consent and learner denial, runs the real worker, reviews the receipt, saves the draft through the studio and runs the real container qualification to a passing report. The drill also checks that the lesson reached the model only in the user message. `VERIFY_GENERATED_LABS_OPENAI=1` runs the same drill against a pinned OpenAI snapshot (default `gpt-5.5-2026-04-23`, override with `LABORATORY_OPENAI_SNAPSHOT`) using `MATRIX_AI_API_KEY`. On 2026-12-01 it produced a four-candidate draft that passed container qualification. A model still needs its own `laboratory-draft/1` evaluation and human approval before production use. [SQL fixture](../../tests/sql/generated-laboratory-drafts.sql) · [Browser drill](../../tests/browser/generated-laboratory.mjs)

Additional laboratory types, Kubernetes scenarios and an evaluation dataset for laboratory proposals remain open.
