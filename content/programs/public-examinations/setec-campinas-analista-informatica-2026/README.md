# SETEC Campinas 01/2026 — Analista Técnico (Informática)

This editorial draft uses the shared inventory, lesson, single-choice practice and timed-examination contracts for a Brazilian public examination. The original lesson and four localized question documents cover one database objective and await independent review.

## Official source snapshot

The source was checked on 2026-11-30. The [INDEPAC publication index](https://indepac.selecao.net.br/informacoes/109/) identifies Concurso Público 01/2026 for SETEC Campinas, shows the examination as in progress, and is the authoritative route to the notices below.

- [Consolidated opening notice after Amendment 01](https://anexos-r2.selecao.net.br/uploads/815/concursos/109/anexos/52b446b1-6df2-4a0c-a457-2215b9f5b58f.pdf), published 2026-09-15, SHA-256 `d59adf06ecb5b790f17ad82e03d2decd3d32cea615963022b574987b702a80fd`.
- [Amendment 02](https://anexos-r2.selecao.net.br/uploads/815/concursos/109/anexos/163053a7-a0c0-497e-9990-eec03c9155eb.pdf), published 2026-11-26, SHA-256 `a83df3636205159adba179ebd943660940c5a08a28b138427dc5f2be75555631`.

The opening notice's Annex II lists relational databases, data modeling, SQL, database administration and database management systems among the role's specific knowledge. The local objective `specific-db-sql-joins` narrows that official area into an assessable competency. PostgreSQL's current official documentation was used only to verify the authored explanation of [outer joins](https://www.postgresql.org/docs/19/tutorial-join.html) and [`count`](https://www.postgresql.org/docs/19/functions-aggregate.html); it does not redefine the edital's technology-neutral objective.

## Official scoring contract

Amendment 02 restates the objective-test structure for this role: 10 Portuguese, 10 mathematics and 20 specific-knowledge questions. Opening-notice items 7.3 and 9.1–9.4 specify four alternatives, one correct response, a 0–100 scale, raw score equal to the number correct, and the formula `(100 / number of questions) * number correct`. For 40 questions, every correct response contributes 2.5 points and 20 correct responses produce the qualifying score of 50. A wrong or unanswered response adds no correct answer; the notice states no separate penalty or negative marking. The objective test is eliminatory and classificatory.

Each blueprint contains two original objective questions and has a four-minute practice limit. It uses the same 50% boundary (`objective_minimum_bps: 5000`), so one correct response reaches the local cutoff exactly. Its content scope is relational joins. The notice gives the role 3 hours and 30 minutes for the official objective and written tests together.

## Written-stage boundary

The written stage remains outside the scope of the two-item rehearsal. Opening-notice items 10.2–10.8 make its correction conditional on objective-test qualification and ranking, define one grounded theoretical-practical response, score it from 0 to 10, require at least 5, and add an eligible candidate's written score to the objective score. Amendment 02 changes the correction limits for this role to 30 open-competition, 2 disability-list, 8 black-or-brown-list, 1 quilombola-list and 1 indigenous-list responses. The notice also defines theme, paragraph and sentence structure, and formal-language criteria.

## Draft inventory and imports

| Artifact | Stable identity | State |
| --- | --- | --- |
| Inventory | `setec-campinas-analista-informatica-2026` / `edital-01-2026-r2` | Generic inventory validation available |
| Objective | `specific-db-sql-joins` | One local mapping from the edital's broad database and SQL area; not reviewed |
| Lesson | `preserving-unmatched-rows-sql`, revision 1, `en-US` and `pt-BR` | Generic lesson import available; not reviewed |
| Practice item | `sql-left-join-unmatched-rows`, revision 1, both locales | Generic practice import available; not reviewed |
| Practice item | `sql-left-join-count-zero`, revision 1, both locales | Generic practice import available; not reviewed |
| Local blueprints | UUIDs in `blueprints/en-US.json` and `blueprints/pt-BR.json` | Two-item practice recipe in each locale |

The inventory parser intentionally retains source and exam-policy extension fields in the stored authoring document. The inventory can be checked without persistence:

```text
cargo run -p catalog-check -- content/programs/public-examinations/setec-campinas-analista-informatica-2026/coverage.json
```

The lesson, practice and blueprint commands are import paths and require a configured database:

```text
cargo run -p catalog-check -- --lesson content/programs/public-examinations/setec-campinas-analista-informatica-2026/lessons/preserving-unmatched-rows-sql.en-US.json
cargo run -p catalog-check -- --practice content/programs/public-examinations/setec-campinas-analista-informatica-2026/questions/sql-left-join-unmatched-rows.en-US.json
cargo run -p catalog-check -- --blueprint content/programs/public-examinations/setec-campinas-analista-informatica-2026/blueprints/en-US.json
```

The reference verification harness runs these imports and exercises the grading paths in a disposable database. Independent editorial review and a separate listing decision are required for learner publication. [Web harness](../../../../infrastructure/web/README.md#timed-examinations)
