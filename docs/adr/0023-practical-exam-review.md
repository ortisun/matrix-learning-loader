# 0023 Review a graded Kubernetes mock exam with solutions, lessons and cards from mistakes

## Context

After a Kubernetes mock exam is graded (ADR 0019), the results page shows points, time and checks per task and the totals per domain. The design adds a review:
- each task's commented solution;
- the lesson on the task;
- the learner's earlier attempts at the same exam;
- a way to turn mistakes into flashcards.

The exam document already holds every task's solution, and the grade says which checks earned their points.

## Decision

- **Solutions and lessons.** After grading, each task shows:
  - its solution, rendered as a readable script by `kubernetes_task::solution_script`;
  - a link to the published lesson on the task's objective, in the page's language.

  Solutions stay hidden until the attempt is completed with a legal grade. `examination.practical_exam_review` reuses the access rules of `read_practical_attempt`.
- **Attempt history.** The review lists up to ten of the learner's graded attempts of the same exam, with their scores. A learner has one attempt per practical blueprint, so these are attempts of the same exam document `id` across blueprints and versions.
- **Cards from mistakes.**
  - `kubernetes_exam::failed_checks` lists every check that earned less than its points; a check missing from the grade counts as failed.
  - One click creates a `command` review card for each missed check whose task has a lesson. The question names the task and the check; the answer is the task's solution.
  - The database checks that each card names a check of this attempt that was missed, and a published lesson on the task's objective.
  - `source_card` (`practical-exam/<attempt>/<task>/<check>`) makes the request idempotent.

## Alternatives

- **Keeping the clusters for a review window after grading.** Deferred: it holds kind clusters for hours per learner and needs its own capacity rules. [ADR 0032](0032-mock-exam-review-window.md) proposes them.
- **Redoing only the incomplete tasks.** Deferred: a subset of an exam is a different scenario, which would need its own qualification. Each task's lesson already links to it.

## Consequences

The cards belong to the lesson's deck, so they appear in that domain's spaced review.
