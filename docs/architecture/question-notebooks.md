# Question notebooks

The question bank at `/{locale}/questions` builds notebooks (*cadernos*) of approved practice items from one program ([ADR 0021](../adr/0021-concurso-question-notebooks.md)). The learner answers each item with a confidence mark, or leaves it blank, and sees the key, the explanation and the sources right after answering. The bank shows four panels:

- the net score;
- whether answering pays off at each confidence level;
- the accuracy for each topic of the syllabus;
- the recent notebooks.

| Piece | Owner |
|---|---|
| Net score, break-even accuracy, advice, true/false items | `learning_domain::net_scoring` |
| Grading an answer | `learning_domain::assessment::SingleChoiceEvaluator`, called by `apps/server/src/question_bank.rs` |
| `assessment.question_notebook`, `question_notebook_item` | Private; reached only through the functions below |
| `assessment.create_question_notebook` | Filters by discipline, topic or the learner's latest mistakes, in random order; replay-safe on the request id |
| `assessment.read_question_notebook` | Items, with the key only for answered ones |
| `assessment.lock_notebook_item`, `record_notebook_answer` | Grading material of an open item, then the answer; the outcome must agree with the key |
| `assessment.question_bank` | Programs with items in the locale, tally, counts per confidence level and per topic, recent notebooks |
| Penalty and examining board | The `exam` block of the stored inventory (`wrong_answer_penalty_percent`, `board`, format `true-false`) |

A true/false item is a single-choice item whose options are exactly `certo` and `errado`. Programs with the `true-false` format create `concurso` tracks, and their track card links to the question bank.

Deployment: apply migration 0109 and grant the web login `EXECUTE` on the five functions above.

A wrong answer can be saved to the error notebook with `workspace.capture_notebook_mistake` ([ADR 0024](../adr/0024-notebook-mistakes.md)). Its route is `POST /{locale}/questions/{notebook}/items/{ordinal}/mistake`. Apply migration 0112 and grant the web login `EXECUTE` on that function.
