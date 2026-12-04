# 0021 Practise concurso items in question notebooks with net scoring

## Context

Brazilian public-service exams (*concursos*) are prepared differently from certifications. Learners work through large banks of items filtered by discipline and topic, in notebooks (*cadernos*) of 10 to 30 items. Cebraspe, the most common examining board, uses true/false items (*certo ou errado*) in which each wrong answer cancels a right one, and a blank item neither scores nor costs. The decision to leave an item blank is part of the strategy, so a learner needs to know how accurate they are when they are unsure.

Until now, practice questions were single-choice items answered inside a lesson or in a timed exam, with one score per item and no blank answers or confidence marks.

## Decision

- **Items.** A true/false item is a single-choice item whose options are exactly `certo` and `errado`, in that order (`net_scoring::is_true_false`). It uses the existing package format, import, review, approval and evaluator. Lettered items (A–E) are ordinary single-choice items. There is no new item policy: the penalty belongs to the exam, not to the item.
- **Exam facts.** A program's inventory can describe its examining board (`board`), the `true-false` format and `wrong_answer_penalty_percent`, which is the share of a right answer that a wrong one cancels (100 for Cebraspe). A program with the `true-false` format makes a track of kind `concurso` (ADR 0020).
- **Notebooks.** `assessment.question_notebook` is a private, ordered selection of up to 50 approved items of one program, in one language. The learner can limit it to a discipline (domain), a topic (objective), or the items whose latest answer was wrong. The notebook stores the penalty that applied when it was created.
- **Answers.** Each item is answered once, with a confidence mark (sure, in doubt, guess), or left blank. The server grades the item with the single-choice evaluator. The database records the answer only if its outcome agrees with the stored key, and keeps the key, explanation and references hidden until the item is answered. A repeated submission of the same answer is harmless; a different answer conflicts.
- **Scoring and advice.** `learning_domain::net_scoring` owns the rules.
  - The net score is the number of right answers minus the penalty times the number of wrong ones.
  - Answering pays off when the learner's accuracy at a confidence level is above `penalty / (1 + penalty)`, which is 50% for Cebraspe.
  - The bank gives advice for a level only after 10 answers at that level.
- **Syllabus coverage.** The question bank shows the accuracy for each topic of the syllabus (*edital verticalizado*), computed from all of the learner's answers.

## Alternatives

- **A new `true-false` item policy and table.** Rejected: it would duplicate import, approval, the evaluator and the error notebook for an item that is structurally a two-option choice.
- **Reusing exam attempts for notebooks.** Rejected: exams are timed, graded at the end and closed-book. A notebook gives feedback after each item and has no deadline.

## Consequences

- The first concurso package (`content/programs/concursos/analista-ti`) is a model syllabus with original items. It does not reproduce the syllabus of any real agency.
- Not covered yet:
  - uploading a real syllabus (*edital*) PDF;
  - essay questions (*discursivas*) graded against the board's criteria;
  - striking out options;
  - saving notebook mistakes to the error notebook and to flashcards.
