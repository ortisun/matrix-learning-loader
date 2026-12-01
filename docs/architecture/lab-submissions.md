# Recoverable practical submissions

The submit response acknowledges the capture request. The attempt enters assessment after the worker persists sealed evidence in PostgreSQL. The Docker-backed browser drill verifies replay after runtime removal and expiry. Capture can still expire while waiting for a worker. Host assignment, admission readiness and complete fault-injection qualification remain open.

## Execution and storage

1. A scoped submit transaction locks the attempt and records the request time. The state becomes `capturing`. Concurrent or repeated requests return the same submission status.
2. The submit transition revokes terminal capabilities. The worker waits for the deadline of any previously admitted operation before pausing the runtime. Attempts without a recorded operation retain immediate capture eligibility. The worker confirms the pause before reading declared criterion paths and applies individual artifact, total byte and manifest limits. Missing files and rejected file types are recorded explicitly. [Terminal admission](lab-terminal.md#attempt-and-connection-states)
3. Insert the immutable evidence manifest, bounded bytes, checksums, capture format version and seal timestamp in PostgreSQL and enter `assessing` in the same transaction. PostgreSQL rejects a seal timestamp preceding the last admitted terminal operation's deadline. The UI can now acknowledge acceptance. A lost runtime before this transaction produces a capture failure.
4. Grade from the stored evidence and versioned scenario. Persist a single result. Grading can finish after the runtime has been destroyed.

An independent Rust reaper under a host supervisor reads provider identity, runtime generation and an absolute destruction deadline from immutable Docker labels. It removes overdue runtimes and anonymous volumes, including paused runtimes, when PostgreSQL is unavailable. Database cleanup records reconcile after connectivity returns. Docker calls need timeouts. Admissions require recent reaper health, the correct runtime host and a locally available pinned image.

A troubleshooting recipe may declare distinct seeded initial faults. The worker verifies the selected recipe's staged files before advancing the attempt to `ready`. An initialization error leaves the labeled runtime available for reconciliation by the durable attempt. After readiness, the protected marker and guest lock prevent a delayed initializer from replacing the learner's files. The persisted attempt specification and the sealed submission retain their existing ownership and evidence boundaries. [Seeded troubleshooting drill](../../infrastructure/labs/README.md#seeded-integrity-troubleshooting)

## Supervised Kubernetes policy attempts

A supervised admission capability binds a live learner session, an approved lesson edition and a compatible Kubernetes scenario. It takes the same strict examination and learner quota locks as ordinary attempts. PostgreSQL stores the exact scenario and typed policy material for later replay. The registration credential is provisioned separately from the learner web role.

The capture worker claims and commits a bounded lease before launching the disposable Kind cluster. Workers skip attempt rows already locked by another claim. The capture worker applies the assigned policy, samples the effective authorization matrix and verifies runtime removal before returning the evidence. A matching unexpired lease permits one transaction to insert the common `simulation.submission`, set `cleaned_at` and advance the attempt to `assessing`. Both the recipe and policy hashes bind the evidence to that attempt. The scenario hash stays independent of the policy so a later corrected attempt remains comparable in learner analytics. [PostgreSQL row locking](https://www.postgresql.org/docs/17/sql-select.html#SQL-FOR-UPDATE-SHARE)

The grade worker has an independent claim capability. It verifies the stored envelope and replays the deterministic rubric from the attempt's scenario and policy. Grading can finish after expiry or a process restart and needs no live cluster or Docker credential. The completion transaction records one result. Learner reads reuse the owner-scoped practical projections. Access to the raw authorization matrix stays with the grading pipeline.

Capture whose cleanup cannot be verified retains the cleanup obligation and the strict-exam fence. Ordinary container workers skip these attempts. Roll the capture provider and database migration out together on supervised hosts. [Provider decision](../adr/0011-kubernetes-authorization-laboratory.md)

### Browser pilot admission

The pilot exposes a native form from an approved lesson's laboratory list. One enrollment pins the exact tenant membership, edition and supervised scenario fingerprint. The web login calls the listing and submission functions. PostgreSQL locks and rechecks membership, strict examination policy and the enrollment during admission, then uses the same supervised attempt writer as the operator CLI. Withdrawal prevents new and replayed browser submissions. Learners retain access to their completed attempts through the owner-scoped result route.

The route accepts URL-encoded form data with a 32 KiB body limit and an 8 KiB decoded JSON limit. The form token binds locale, edition, scenario and request UUID. An exact accepted replay returns the same attempt. A changed policy under the same request conflicts. Validation feedback preserves the learner's input. The server renders the form without hydration and queues the policy for the separate capture worker. That worker retains the Kind credentials. [Axum form extractor](https://docs.rs/axum/0.8.9/axum/struct.Form.html)

Durable host assignment, isolation qualification, orphan recovery and admission outside the supervised pilot remain open. [Browser verification](../../infrastructure/web/README.md#supervised-kubernetes-policy-pilot)

## Rollout and verification

Drain or migrate active attempts before enabling the new format. Older containers lack absolute expiry labels. Preserve available evidence from paused attempts and reconcile their removal before enabling new admissions.

Qualify capture against the registered host, generation and scenario fingerprint in the target multi-host deployment. [Terminal rollout](../../infrastructure/labs/README.md#browser-terminal-discovery)

Kill the worker after pause, during capture, immediately after evidence commit and after result commit. Verify cleanup, absence of partial manifests, repeatable scoring with no runtime, one result across retries, and owner isolation. Stop PostgreSQL during cleanup. Delay capture across expiry and check that the learner sees the actual outcome. Exercise oversized files, special files and stale runtime generations. Physical cleanup while the engine is unavailable resumes after host recovery.
