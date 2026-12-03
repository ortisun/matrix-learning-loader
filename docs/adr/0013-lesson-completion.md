# 0013 Record lesson completion as a learner declaration

## Context

The course outline and the home show how far a learner has gone through a track. Today they can only say "started": a lesson with at least one minute of active study time. The design canvas shows completed lessons and modules ("38 of 64 lessons"). Study time cannot tell a finished lesson from an abandoned one, and the study plan's activity completion (`study_planner.activity_completion`, migration 0085) records that a planned day's activity was done, tied to one plan, not that a lesson was read to the end. [Study plan](../architecture/study-plan.md) · [Study time](../architecture/study-time.md)

## Decision

A learner marks a lesson as completed with a button at the end of the lesson page, and can undo it. The record belongs to the workspace domain, next to study time and highlights. It is keyed by tenant, learner, program, curriculum version and lesson identity, so it covers every revision and both languages of the lesson; it keeps the edition and time of the latest mark for audit. Marking again is idempotent; undoing deletes the record.

PostgreSQL functions that take the session token, authorised by `workspace.mistake_authority`, write and read the record. A strict examination blocks writes. The course outline shows completed lessons and modules and counts completed lessons in its progress; the home's tracks count completed lessons beside started ones. "Started" stays as the lighter signal.

Completion is study evidence, not competency. Readiness, prerequisites and the study plan's recommendations do not read it.

## Alternatives

- Infer completion from reading behaviour (scroll depth, study time above the reading estimate). Rejected: it is unreliable across devices and reading speeds, would need client telemetry, and a learner cannot correct it.
- Reuse the study plan's activity completion. Rejected: it requires a day plan, records one recommendation, and cannot be undone per lesson; the two change for different reasons.
- Require a passed practice item to complete a lesson. Rejected for now: not every lesson has practice items, and competency is already measured by assessments and readiness.

## Consequences

A learner can declare a lesson done without having understood it; progress figures therefore say "completed", never "mastered". One more table and three functions need grants for the web login. A later rule (for example, suggesting completion after the lesson's questions are answered) can build on the same record without changing its meaning.
