# 0032 Keep a graded Kubernetes mock exam's clusters for a review window

Status: accepted (2026-12-12)

## Context

After a Kubernetes mock exam is graded (ADR 0019), the result page shows the correction per task, the solutions and the lessons (ADR 0023). The design's "Resultado do simulado" also offers "Revisar no ambiente · 33h restantes": the learner goes back into the same clusters to see why a check failed and to try the commented solution where the mistake happened.

ADR 0023 deferred this because it keeps kind clusters running for hours per learner and needs its own capacity rules. This record proposes those rules.

Today the attempt's environment ends at grading:

- The worker cleans up a `kubernetes-exam` attempt as soon as it is `completed`. It removes the kubectl terminal container and the attempt's kind clusters.
- The kubectl terminal container is created with `sleep <ttl>` and an `expires_unix` label set to the exam deadline. The reaper removes it at that time.
- `issue_terminal_ticket`, `consume_terminal_ticket` and `renew_terminal_lease` grant terminal access only while the attempt is `ready` and before `expires_at`. The broker bounds every connection by the deadline they return.

## Decision

A graded mock exam can be reviewed in its own environment for a bounded window. The window is a lower-priority claim on capacity.

- **Window.** When the worker records a `kubernetes-exam` grade, it sets `simulation.attempt.review_until` to the grading time plus `MATRIX_KIND_REVIEW_MINUTES`. The default is 60, and 0 turns the window off. Single tasks and container labs get no window.
- **Terminal authority.** `simulation.terminal_deadline(attempt)` returns:
  - `expires_at` for a `ready` attempt;
  - `review_until` for a `completed` attempt still inside its window;
  - otherwise nothing.

  The three ticket and lease functions use it in place of the `ready` and `expires_at` checks. The broker therefore needs no change. Submission and capture stay limited to `ready`, so a review can never change a grade.
- **Runtime.** At grading, the worker replaces the kubectl terminal container with one whose `sleep`, label and registered runtime generation end at `review_until`. Tickets issued for the old generation stop working, and the reaper keeps working from the label.
- **Cleanup.** The worker skips cleanup of a `completed` attempt while `review_until` is in the future. When the window ends, cleanup runs exactly as today.
- **Capacity.**
  - Clusters under review count toward `MATRIX_KIND_CLUSTER_LIMIT`.
  - When a queued attempt cannot get clusters, the worker ends the oldest review: it sets `review_until` to now, so that review's cleanup frees capacity.
  - A review never blocks an exam or a task from starting.
- **Ending early.** `simulation.end_review(session, attempt)` lets the owner close the window. The result page shows the time left, the terminal and "Encerrar revisão".

## Alternatives

- **A fresh environment rebuilt from the exam's setup.** Rejected: the point of the review is to see the learner's own final state.
- **A fixed 36-hour window as in the design mock.** Rejected for the local deployment, where a laptop holds two kind clusters at most. The minutes are a setting.
- **Keep the old runtime and only extend the SQL deadline.** Rejected: the container would still stop at the exam deadline, and the reaper would remove it.

## Consequences

- A learner who leaves the result page keeps the clusters until the window ends or another attempt needs them.
- The terminal functions and the worker gain a second state that allows terminal access. Their tests must cover the window and its end, eviction, and the rule that a review never reaches capture.
- Deployment: one migration (the column, `terminal_deadline`, the three terminal functions and `end_review`), the worker setting, and a grant of `simulation.end_review` to the web login.
