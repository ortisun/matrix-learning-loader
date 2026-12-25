# Timed practical examinations

A practical exam blueprint pins one approved scenario to an approved lesson edition. The program must be listed and the scenario fingerprint must be on the terminal allowlist before new attempts can start. Withdrawal stops new attempts. The owner can reopen an existing attempt and its result.

Examination owns the published blueprint and the association to a simulation attempt. Simulation owns provisioning, terminal admission, the deadline, sealed evidence, deterministic grading and cleanup. The attempt stores the scope, deadline and exact scenario copy. Existing source identities continue to connect the grade to practical learning evidence.

## Practical blueprint studio

A catalog manager opens **Practical exams** in course authoring, selects a curriculum and content language, then chooses one approved lesson revision and terminal-allowlisted scenario. The form submits the exact edition, scenario and fingerprint shown on the selection. The manager sets a title, a duration within the scenario limit and the access profile: timed practice or closed book. A draft can be created while the course is unlisted. PostgreSQL stores the language and curriculum through the pinned edition, the exact scenario specification and its digest. A different task, title, duration or access profile uses a new blueprint identity. The author event records the profile, so an exact retry with another profile is a conflict.

Publication and withdrawal are separate authenticated actions with a required reason. Publication rechecks the course listing and exact source eligibility. Withdrawal still works if the source becomes ineligible. PostgreSQL advances a visibility version on every availability change. Browser requests compare the current version and retain immutable attribution, reasons and request identity. An exact retry returns the recorded decision. The studio uses stored summaries and exposes no grading criteria or runtime specification. Existing operator entries can be managed from the same screen. [Web runbook](../../infrastructure/web/README.md#timed-practical-exams)

When migrating older blueprints, an available blueprint or a recorded attempt provides evidence of prior release. A withdrawn legacy blueprint with neither marker appears as a draft until the next release. A later operator change advances the visibility version even when it has no browser rationale for that version.

## Learner flow

The **Practical exams** section of the exam catalog shows available titles and each learner's existing attempts. The practical exam page shows the fixed task, timer, runtime state and native submission control. The interface supports English and Brazilian Portuguese. Task text comes from the pinned scenario and remains the same when the interface language changes.

Time starts when PostgreSQL queues the attempt, so runtime preparation consumes part of the configured duration. The countdown displays remaining server time and continues locally as an advisory clock. Each refresh recomputes remaining time against the same stored deadline. A learner can connect after the worker has registered the verified runtime. Submission requests capture and closes terminal input. During preparation of the submission, the page shows whether capture or grading is pending. Criterion scores appear only after the existing evaluator commits the result.

The exact PostgreSQL deadline bounds terminal tickets, writer leases, the last admitted operation and sealing. The worker must confirm the freeze before that deadline. A learner can submit while time remains and still see an unscored expiration if capture misses the cutoff. Assessment from committed on-time evidence can finish after the deadline and after runtime cleanup. The host reaper schedules destruction using the same deadline rounded up to a whole second. Actual destruction also depends on the reaper interval and engine availability. Automatic submission at the deadline requires a host mechanism that can freeze guest changes independently of the application clock.

### Retaking a practical exam

**Retake practical exam** is available for eligible timed practices after grading, failure or expiry. Submission capture and assessment must finish first. The simulation worker records the terminal state, so the page can briefly show an elapsed clock before a new run becomes available. Every retry gets a fresh queue entry, workspace and deadline. The earlier submission, grade and review window belong to the original attempt. Existing quotas, terminal eligibility and admission checks apply to the new request. Closed-book blueprints keep one attempt.

The [catalog retake protocol](timed-examination.md#retaking-a-timed-practice) also applies to laboratories, under the simulation membership lock. Apply migration 0131 and grant the web login `EXECUTE` on `examination.start_practical_attempt(text,uuid,uuid)` and `examination.my_exam_history(text,text)`.

## Authority and failure cases

| Boundary | Enforcement |
|---|---|
| Attempt discovery and ownership | The session resolves to an exact tenant and learner. Only one attempt per blueprint and membership can be in progress. Replaying a start returns the latest attempt and its original deadline. |
| Theoretical closed-book mode | The practical routes remain subject to the study gate. PostgreSQL also denies direct learner operations during a closed-book theoretical attempt in any membership. The theoretical start gate still checks uncleaned simulation attempts. |
| Practical closed-book mode | See [Closed-book practical profile](#closed-book-practical-profile). PostgreSQL admits only the active attempt's page, submission and terminal authority. |
| Preparation and terminal | The existing allowlist, registered runtime, verified host, single writer lease, and exact session and attempt checks apply. A practical runtime reaches readiness only with terminal authority registered. |
| Submission and expiry | A scoped PostgreSQL transition serializes with terminal admission. The provider pauses the runtime before the worker records the seal. Practical submissions require a seal before the cutoff and after the submission request and admitted terminal writes. |
| Assessment material | The scoped page receives public task instructions, state, permitted actions and completed criterion scores. The worker retains the scenario validation requirements and captured material. The browser receives neither grading inputs nor provider identifiers. |
| Recovery | A browser reload reopens the same attempt. The worker can grade committed evidence after runtime removal. A lost runtime without sealed evidence yields failure or expiration. |

## Closed-book practical profile

A catalog manager selects **Strict practical · closed book** in the studio, or an operator sets `access_profile` to `strict-practical-closed-book/1` in a direct insert. Existing blueprints and the original studio entry point use `timed-practice/1`. The profile is part of the immutable blueprint identity, and attempts read it through their pinned blueprint. The exam listing and the attempt page explain the restriction in both locales.

The restriction applies from queue admission while the attempt is queued, provisioning or ready and its deadline has not passed. It ends at submission, expiry or a failed preparation. During that time, the learner can use only the exam catalog, this attempt's page and submission, and this attempt's terminal tickets, writer lease, I/O admission and retained terminal. Lessons, notes, search, other laboratories, generation, MCP access and other exams are refused in every membership. Another membership of the same learner cannot discover the attempt.

Start takes the learner policy lock exclusively, like a closed-book theoretical start. It returns `busy` and starts no clock while the learner has an admitted web request, an uncleaned laboratory or a live terminal lease. Each restricted operation rechecks the policy after taking the shared lock, so neither kind of closed-book attempt can overlap the other.

| Operation during the attempt | Result |
|---|---|
| Study route or another attempt's route | `423 Locked` notice that links back to the active attempt |
| Practical start for another blueprint, theoretical start or ordinary laboratory request | `restricted` |
| Terminal ticket, lease renewal, I/O admission or retention for this attempt | Existing terminal checks only |
| The same operations for another laboratory | Denied |

A Chromium drill starts a closed-book attempt for a dedicated learner with two memberships. It checks the lock notice and its return link, the hidden attempt in the other membership, the denied ticket for another laboratory, a working terminal, and release of the restriction at submission before grading reaches 100/100. [SQL fixture](../../tests/sql/strict-practical-examination.sql) · [Studio fixture](../../tests/sql/practical-blueprint-studio.sql) · [Browser drill](../../tests/browser/strict-practical-examination.mjs)

The current mode supports one task. Multi-task or mixed exams and Kubernetes or VM execution remain separate work.

## Review window after grading

A graded Kubernetes mock exam keeps its clusters for a review window ([ADR 0032](../adr/0032-mock-exam-review-window.md)). The window lasts `MATRIX_KIND_REVIEW_MINUTES`, 60 minutes by default (0 turns it off, 120 at most).

- **Opening.** When the worker records the grade, it sets `review_until`. On its next pass it reopens the attempt: it adopts the clusters as they were sealed, issues fresh learner tokens, starts a kubectl terminal that ends with the window, and registers that terminal as a new runtime generation (`simulation.register_review_runtime`).
- **Terminal access.** `simulation.terminal_deadline` lets the terminal ticket and lease functions serve a ready attempt until its deadline, and an open review until `review_until`. Capture and submission still require a ready attempt, so a review never changes the grade.
- **Result page.** The page shows "Revisar no ambiente · N min restantes" with the terminal above the correction. "Encerrar revisão" calls `simulation.end_review`, which ends the window and revokes the terminal at once.
- **Capacity.** Clusters under review count toward `MATRIX_KIND_CLUSTER_LIMIT`. When a new attempt needs clusters, the worker ends the oldest review first, so a review never blocks a start. When the window ends, the usual cleanup removes the terminal and the clusters.

Deployment: apply migration 0126. Grant the web login `EXECUTE` on `simulation.my_review_window(text,uuid)` and `simulation.end_review(text,uuid)`. Grant the lab worker login `EXECUTE` on `simulation.register_review_runtime(uuid,uuid,text,bytea)` and `UPDATE` on the `review_until` column of `simulation.attempt`.

## Mock exam workspace

An open Kubernetes mock exam follows the design's "Exame prático em VM". A thin bar holds the exit to the exam list, the title, one chip per task, the environment state, the server-deadline clock and "Finish and grade". Each chip links to `?task=N`, carries the task's title and weight in its accessible name, and shows a dot when the task is flagged. Below the bar, the open task sits on the left, with its cluster switch, instructions, flag and draft form, and the previous and next links. The terminal fills the right side. The forms, the countdown and the terminal keep their ids, so the page script and the server routes are unchanged.

## Review after grading

A graded Kubernetes mock exam shows each task's solution and lesson, the learner's attempts at the same exam, and a button that turns missed checks into `command` review cards ([ADR 0023](../adr/0023-practical-exam-review.md)).

The report follows the design's "Resultado do simulado". It takes the full width of the page, and the exam's general instructions fold into a disclosure.

- **Score.** A ring shows the score, with the verdict against the program's pass mark (from `examination.my_exam_history`) and the change from the previous attempt.
- **Counts.** Complete, partial and no-points tasks, and the time spent on tasks.
- **Correction per task.** Each task opens to show its checks, its lesson and its solution.
- **Side panel.** It shows three things:
  - the points per domain, with a bar;
  - "What to do now";
  - the attempts.
- **What to do now.** `learning_domain::kubernetes_exam::advice` builds this list:
  - Tasks that earned nothing and were never opened count as lost time, with the points they were worth.
  - The domain with the lowest share of its points is the one to train, with the lesson of one of its missed tasks.
  - The flashcards action follows.
- The rules for the solution script and for missed checks live in `learning_domain::kubernetes_task::solution_script` and `kubernetes_exam::failed_checks`.
- The data comes from `examination.practical_exam_review` and `examination.create_practical_review_cards`.
- `POST /{locale}/exams/practical/{attempt}/cards` creates the cards.
- Deployment: apply migration 0111 and grant the web login `EXECUTE` on both functions.
