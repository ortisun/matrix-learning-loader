# 0025 Grade essay questions with a pinned model against the board's criteria

## Context

Public-service exams include essay questions (*discursivas*): a statement, a line limit and criteria with points, such as structure and each aspect the answer must address. Learners need many graded attempts, and human grading does not scale to that.

The platform already runs pinned, approved models for cited Library drafts and laboratory drafts (ADR 0012), through Ollama or a dated OpenAI snapshot.

## Decision

- **Prompts.** An essay prompt is package content (`essays/*.json`) with:
  - the statement;
  - the line limit;
  - 1 to 8 criteria worth up to 100 points in total;
  - HTTPS references.

  `catalog-check --essay` stores a revision as the author role, and `--approve-essay` approves exactly the reviewed file as a different reviewer role.
- **Answers.**
  - The learner writes within the line limit, measured as 80 characters per sheet line, with each paragraph taking at least one line.
  - The learner consents to send the text to the named model.
  - The answer is queued with the pinned model of `ESSAY_GRADING_MODEL`, an entry of `assessment.essay_grading_model` approved for the `essay-grading/1` prompt policy. A learner has one answer waiting at a time.
- **Grading.**
  - The `essay-grading-worker` binary claims an answer under a two-minute lease and sends the statement, the criteria and the answer as data, with a JSON schema for the reply.
  - `learning_domain::essay::parse_grade` accepts the reply only if it scores every criterion once, in the rubric's order, within its points, with a comment, plus a summary. The database checks the grade's shape against the rubric again.
  - A provider failure is retried once.
- **Display.** The learner sees the score per criterion, the model's comments and the model's name, with a reminder that the grade is an estimate.

## Alternatives

- **Peer or human grading.** Out of reach for the number of attempts learners need, though it could be added later for selected answers.
- **Asking the model for a free-form text review.** Rejected: the scores could not be checked against the criteria.

## Consequences

- The grade is an estimate from a model and can be wrong. The rubric and the comments make each score inspectable.
- Not covered yet:
  - deductions for language errors, which Cebraspe applies per error;
  - worker telemetry for this queue;
  - an evaluation drill for the grading prompt.
