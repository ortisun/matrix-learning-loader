# 0024 Save wrong notebook answers to the error notebook

## Context

The design of the question bank offers to keep a wrong answer for later review. The error notebook (ADR 0004 and its practical extension) already does this for:
- lesson practice;
- timed exams;
- laboratories.

There, the learner can classify a mistake, take notes and make review cards from it. Concurso programs usually have no lessons, so a review card cannot hang from a lesson edition. The error notebook's cards do not need one.

## Decision

- **New source.** `workspace.mistake_entry` gains the source kind `notebook`. It points at the notebook item with `notebook_id` and `source_ordinal`, through a foreign key that cascades with the notebook. One entry is allowed per item.
- **Saving an answer.** `workspace.capture_notebook_mistake` saves a wrong answer only: the statement, the chosen option, the key, the explanation, the sources and the item's identity. A repeated request returns the same entry.
- **Reading an entry.** The error notebook reads the notebook as the entry's source and links back to the item. `read_question_notebook` reports the saved entry of each item, so a saved answer links to its entry instead of offering to save it again.

## Consequences

Cards made from these entries follow the existing error-notebook rules.
