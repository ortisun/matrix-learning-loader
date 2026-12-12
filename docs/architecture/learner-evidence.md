# Learner evidence dashboard

The dashboard reads committed grading and review records in PostgreSQL. Analytics owns the projection. Assessment, examination, simulation and memory own the source records. Learners can select an exact program and curriculum version and inspect the last 7, 30 or 90 days. The page follows the design's "Estatísticas", where programs and periods are chip links (`?scope=<program>:<version>&days=7|30|90`), so filtering needs no form or script. Available curriculum filters come from their evidence and cards across all dates. Without a `scope` in the address, the page opens on the study plan's focus track, or else the first track, when that program has evidence. `?scope=` with no value shows every program. Each recent result links to the original assessment attempt.

| Evidence | Observation |
|---|---|
| Theoretical practice | Submitted responses and points from the saved deterministic grade |
| Examination | Submitted attempts and points from manual or deadline grading |
| Laboratory | Completed attempts with sealed evidence, timed by submission sealing |
| Memory | Recorded FSRS reviews, self-ratings of Again and cards due now |

The point totals describe the work completed in the selected period. A memory self-rating records recall. Due cards describe the current queue for the selected curriculum. Lesson cards inherit their edition's curriculum. Remedial cards inherit the source mistake's curriculum. A later score or card review leaves earlier grading evidence intact.

## Daily activity and objective results

The daily history groups the same valid grades and FSRS reviews as the summary by UTC date. The 7-, 30- and 90-day filters count exact 24-hour intervals backward from the observation timestamp. The first and last UTC dates may contain partial days. Empty days retain a place in the series. The visual shows the number of practice attempts, submitted exams, graded labs and reviews. The accessible day table preserves exact counts and earned and possible points. Again ratings describe the learner's reported recall and stay separate from demonstrated performance.

The objective table compares evidence in the first and second halves of the selected period. Each row represents an exact program, curriculum version, objective and modality. The row uses the curriculum's authored competency title when available. A theoretical practice grade contributes to its pinned item objective. A submitted exam contributes the raw earned point of each answered pinned item to that item's objective. A practical grade contributes to the objective represented by its historically attributable sealed laboratory result. Rows show earned and possible points and the number of observations separately for each half. An empty half denotes missing evidence. The table shows the 24 most recently evidenced rows with a count of the omitted results.

The comparison describes observed activity. A learner can repeat an item, and difficulty and assessment conditions can differ between periods. Empirical calibration and longitudinal mastery inference have their own evidence requirements.

The forecast evaluation panel compares recorded FSRS predictions with reported recall in the same program, curriculum and period. It separates scheduler and parameter groups and shows sample counts for groups awaiting sufficient evidence. [Forecast evaluation](memory.md#forecast-evaluation)

## Repeated misses

A recurring miss requires at least two committed grades for the same comparable item or criterion in the selected interval. A theoretical practice comparison uses the exact program, curriculum, objective, item revision, language and policy. An examination comparison uses the pinned item and its revision, language and examination profile. An unanswered item affects examination points and contributes no answered opportunity to recurrence. A practical comparison uses the scenario, specification fingerprint, evaluator and criterion position. The comparison also preserves the criterion path and its possible points.

Each row reports missed and eligible occurrences and points to the latest recorded miss. A later success adds an eligible occurrence and preserves historical misses. The calculation uses grade identities. Saving an error, editing its note or reviewing a flashcard leaves the count unchanged. The observed count helps the learner choose an activity. Mastery inference and readiness calibration are separate capabilities.

The dashboard links to a curriculum-specific readiness report with its own evidence window and sufficiency rules. [Examination readiness](examination-readiness.md)

## Access and operation

`analytics.learner_evidence` verifies the exact session and derives tenant and learner scope through the existing strict-study authority. It exposes counts, source links and safe learner-visible labels. The HTTP route also applies the strict examination permit. The PostgreSQL web login receives schema usage and permission to execute the projection. Raw grading inputs, unpublished answer keys and captured lab artifacts stay in their owning contexts.

The projection summarizes persisted evidence within one database snapshot at read time. Daily buckets and objective comparisons use the same scoped request and cutoff. Benchmark the query on representative long histories before selecting additional indexes or asynchronous projections. [Web verification](../../infrastructure/web/README.md#learner-evidence) · [Recovery drill](../../infrastructure/postgres/README.md)

## Statistics of one program

When a program is selected, the page also shows its indicators (`analytics.learner_statistics`, `apps/web/src/statistics_view.rs`): tasks solved and accuracy against the previous period, theoretical and practical exams, cards reviewed with retention, highlights and notes, weekly study time and results, the readiness forecast with its signals, the domain matrix, mistakes by category and the cards due over the next 14 days. `/{locale}/dashboard/export.csv` returns the same numbers as `section,item,metric,value` rows; fields that a spreadsheet would read as formulas are prefixed with an apostrophe.

- A task is one objective result: a practice answer, an exam item or a laboratory. `analytics.graded_events` is the single source of these events for the evidence trends and the statistics.
- Accuracy is the average of each task's score ratio, so a laboratory and a question weigh the same.
- `learning_domain::statistics` classifies a domain as ready from 80% accuracy and as a priority below 60%, and computes retention as the share of reviews not rated Again.
- Time per task is not recorded, so the page does not show it.

Deployment: apply migration 0105 and grant the web login `EXECUTE` on `analytics.learner_statistics(text,uuid,text,integer,text)`.
