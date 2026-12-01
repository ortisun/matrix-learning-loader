# ADR 0010 — Qualify scenario revisions with the runtime provider

Accepted for browser-authored, package-imported and explicitly adopted artifact-integrity scenarios.

Simulation owns the publication decision and its evidence. The container provider owns the exercise, capture and scoring rules. The same parser consumes the exact PostgreSQL document in the learner worker and in qualification. Keeping both launch and review on the existing approved flag gives lesson readers, direct launch requests and practical examinations one publication state.

The trusted qualification login claims eligible documents and acknowledges success or failure through scoped PostgreSQL functions. The author transaction queues the exact revision. A claim issues a time-limited token and consumes one attempt. That token authorizes the final update and the canonical qualification record in one transaction. Docker work runs outside the database transaction. PostgreSQL checks the scope digest, provider document fingerprint, versioned contract and evidence shape before accepting a receipt. A separate editor approves the exact revision. The terminal allowlist remains an operator decision.

Previously approved browser revisions go on hold until qualification. Their review records and existing learner attempts survive the transition. The worker can restore that prior approval from an active hold with exact passing evidence. An operator withdrawal cancels the hold and prevents an in-flight result from restoring it. Previously withdrawn revisions stay withdrawn. File packages use the session-authorized authoring function in one transaction and enter the same qualification queue. Explicit adoption moves a raw legacy row into that queue under its existing UUID while recording its prior availability. A fresh independent decision is required to restore admission for an adopted revision. Legacy rows outside the adoption path retain their existing admission rules.

The qualification worker polls from the execution host with one local Docker run at a time. PostgreSQL orders available work and fences claims from other workers. The runner uses fixed learner-side operations and constrained containers. The worker bounds the process deadline and the host reaper cleans expired runtimes. Published runtime evidence lands in PostgreSQL with the rest of the revision. Fleet-level execution qualification remains separate work.

[Scenario studio](../architecture/scenario-studio.md) · [Container isolation](../architecture/lab-terminal.md)
