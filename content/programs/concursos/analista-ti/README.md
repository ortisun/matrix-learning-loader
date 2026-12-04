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

Import and approve the items like any other practice question:

```sh
catalog-check --import content/programs/concursos/analista-ti/coverage.json
for item in content/programs/concursos/analista-ti/questions/*.json; do catalog-check --practice "$item"; done
```
