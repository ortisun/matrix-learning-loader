# Laboratory drafts from a local model

A catalog manager can ask a separately approved local model to propose an artifact-integrity exercise from one approved lesson edition. The proposal becomes an ordinary scenario studio draft only after Rust composes and validates it. Runtime qualification and independent review then apply unchanged. [Scenario studio](scenario-studio.md)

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

`laboratory-draft-worker` claims one job with a two-minute lease. The claim rechecks the lesson approval, the model pin and the requester's catalog manager role before releasing the lesson title and up to 6,000 characters of its body. The lesson is sent as data in a separate message. The worker verifies the provider pin before and after inference, composes the document and records it. PostgreSQL accepts the result only for the current lease and only when its code, version, objective and source match the server scope. A provider failure retries once. Invalid output fails without a document.

## Deployment

Apply migration 0086. Grant the web login `author_request_scenario_generation` and `author_scenario_generation`. Give a dedicated worker login usage on `simulation` and execute on `claim_scenario_generation()` and `finish_scenario_generation(uuid,uuid,text,jsonb)`. Run `laboratory-draft-worker` with that login's `DATABASE_URL` and `LABORATORY_GENERATION_OLLAMA_ORIGIN`, an explicit loopback origin. Register the model only after recording a `laboratory-draft/1` approval.

The studio intake that shows a completed draft and saves it as a scenario draft is the next step. [SQL fixture](../../tests/sql/generated-laboratory-drafts.sql)
