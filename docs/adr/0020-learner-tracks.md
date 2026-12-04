# 0020 Keep learner goals as tracks

## Context

A learner may prepare for several goals at once, such as the CKA in three weeks and an AWS associate exam with no date yet. The home page infers "tracks" from the study plan and from study time, but the learner cannot declare a goal, give it an exam date, or see each goal's progress side by side. The study plan has exactly one program per learner, by design: it schedules one day at a time for the learner's focus.

## Decision

A track is an explicit learner goal (`workspace.learner_track`): a program and curriculum version, an optional exam date and optional weekly hours, created and archived by the learner. Tracks are private to their owner and reached only through `SECURITY DEFINER` functions that check the session.

- **Kinds.** The first kind is `certification`. Public-service exams (*concursos*), languages and free subjects become kinds when their content and question formats exist, each with its own progress measure.
- **Exam facts.** An inventory may describe its exam in an optional `exam` block, such as format, duration, number of questions and passing mark. Imports keep the original document, so the Trilhas page reads these facts from the stored inventory.
- **Progress.** The Trilhas page shows, for each track:
  - the days until the exam;
  - the readiness index from the existing evaluation, which the home page also uses;
  - the share of objectives with evidence;
  - the lessons completed;
  - a link to continue.
- **Study plan.** The study plan keeps one program, the focus. The page marks the track whose program is the plan's focus and links to the plan to change it. Tracks never write the plan, so pacing has one owner.

## Alternatives

- **Turning the study plan into several programs.** Rejected for now: the daily schedule, its reviews and its calendar assume one program, and splitting a day between goals is a separate planning decision.
- **Deriving tracks only from activity, as the home page does.** Rejected: an exam date and an abandoned goal cannot be expressed.

## Consequences

The exam date of the focus track and the plan's own target date can differ until the plan reads it from the track.
