# Concurso modelo: Analista de TI (estilo Cebraspe)

This package is a model *edital* (syllabus) used to exercise concurso tracks and
the question notebook (ADR 0021). It does not reproduce the syllabus of any real
agency or exam.

- `coverage.json` lists the disciplines (domains) and topics (objectives). The
  `exam` block says the exam uses true/false items in which a wrong answer
  cancels a right one (`wrong_answer_penalty_percent: 100`).
- `questions/` holds original items written in the board's style, in pt-BR.
  True/false items are single-choice items whose options are exactly `certo`
  and `errado`. Each item cites the law or official documentation it rests on.

Each topic has a complete lesson in pt-BR (law article by article, case law, Cebraspe traps and exam notes), at least 60 true/false items and at least 60 flashcards. Answering always `certo` (or always `errado`) must not pay off: in each topic with 20 or more true/false items, 40–60% of the keys are `certo` (`true_false_keys_are_balanced` in catalog-check). Items cite the official source (planalto.gov.br, STF, STJ, scrumguides.org, DBMS documentation) and are checked against the law in force; values that change by decree, such as the dispensa thresholds of Lei 14.133/2021, name the year they apply to.

Import and approve the items like any other practice question:

```sh
catalog-check --import content/programs/concursos/analista-ti/coverage.json
for item in content/programs/concursos/analista-ti/questions/*.json; do catalog-check --practice "$item"; done
```
