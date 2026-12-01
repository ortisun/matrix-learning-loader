# Examination readiness

The learner opens **Examination readiness** from **Performance** and selects an exact program and curriculum version. The page initially selects the first available target in catalog title and curriculum version order. It shows a descriptive index out of 100 when the latest profile's coverage and evidence requirements are met. Each evidence row shows the sample count, aggregate score, observed score range, weight, and contribution when available. The view displays the required evidence when the index is withheld.

## Evidence

| Signal | Eligible records | Interpretation |
|---|---|---|
| Theoretical practice | Grade from the first recorded start of each objective and logical question in the selected curriculum, across languages and revisions | Recorded first-attempt performance. Prior study, viewing the same item elsewhere, and help received on the attempt can affect it. |
| Closed-book simulations | Submitted grades recorded under the strict theoretical examination policy | Performance under the platform's study restrictions. Different simulations can contain overlapping questions. |
| Laboratories | Valid grade from the first recorded assignment of each scenario, with a completed attempt and a sealed submission whose provenance matches the pinned specification | Practical work graded against the stored rubric. Completion can include the use of guidance. |
| Self-rated recall | Latest recorded review in the window for each owned card linked to the selected curriculum | A rating of Hard, Good, or Easy counts as recalled. The learner chooses the rating after seeing the answer. [Anki answer button definitions](https://docs.ankiweb.net/manual/studying#answer-buttons) |

Practice response, exam submission, laboratory seal, and review timestamps must fall within the profile window as of the UTC timestamp shown on the report. Each day in the window spans 24 hours. A retake cannot replace the first practice start or the first lab assignment. An earlier ungraded start or assignment can leave a question or scenario without a qualifying sample. A laboratory grade stays attached to the curriculum and objective of the pinned lesson edition. Recall cards contribute to the recall signal. Assessed coverage counts distinct curriculum objectives with an eligible practice or laboratory grade or an answered, graded item in an eligible strict exam, including when that modality carries zero weight. Its denominator is the complete set of objectives in the selected curriculum.

## Question assignment history

The readiness report compares question occurrences in the member's graded closed-book simulations submitted during the profile window. It shows how many questions were assigned, answered and correct in each group. The accuracy denominator is answered questions. Blank answers count toward assignments, and an empty answered sample has no percentage. The existing readiness index continues to use its four configured signals.

An earlier assignment is an assessment start or item in another examination belonging to the exact membership. It can be incomplete, ungraded or older than the reporting window. The other start must precede or share the compared simulation's start timestamp. A later practice attempt leaves that classification unchanged. Item identity uses the selected program, curriculum version, objective and logical item identifier across languages and revisions. Only resolvable pinned items contribute. Multiple occurrences of one logical item in a single exam are assigned together and excluded from both groups. The report shows the number of excluded occurrences.

This history captures recorded assignments. Learners can encounter question stems in practice listings before starting an attempt, see related material in other curricula, or study outside the platform. Verified platform delivery and independent performance on unseen questions require additional evidence.

## Index

An authorized deployment operator configures a revisioned profile for a listed program and its exact curriculum. The newest revision applies. Every profile supplies a 7–365 day window, an assessed coverage minimum, and four weights totaling 100. Each weighted signal has a positive minimum sample count. A zero weight excludes that signal from the index, while available evidence stays visible. Each program can choose weights appropriate to its exam format.

Each signal score uses earned points divided by possible points, rounded down to basis points. The index uses the configured weighted average of these scores and rounds down to basis points. Each row rounds its contribution separately. Totals and displayed row contributions can differ slightly because of rounding. Coverage compares the exact assessed fraction with the required percentage. The index is available once every weighted signal and coverage satisfy their configured minimums.

Sample counts, missing requirements, and observed score ranges help readers judge the extent of the available evidence. The ranges are descriptive, and the minimums are profile policy. The index has no interpretation as a probability of passing. Item difficulty, verified unseen exposure, timing, hint dependence, mistake recurrence, and FSRS retention estimates remain future weighted inputs. Passing probabilities require calibrated models and verified exam outcomes.

## Deployment and authorization

PostgreSQL owns profiles and reads evidence from the owning domains. The Rust learning domain owns the arithmetic and sufficiency policy. The web adapter serves the bilingual page at `/{locale}/readiness` with a native GET filter and private no-store responses. The strict exam middleware and database entry point enforce the current study authority. The read function scopes evidence to the authenticated membership and returns aggregates without question keys, learner answers, or private artifacts.

Migration 0058 creates the profile table without publishing any weights. Migration 0072 adds the optional question-history field to the private payload. Deploy a server that accepts the field before applying 0072. Use only reviewed profiles for production targets. The [web runbook](../../infrastructure/web/README.md#examination-readiness) describes grants and local verification.
