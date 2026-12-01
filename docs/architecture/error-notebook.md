# Error notebook

The workspace owns the learner's error entries, classifications and notes. Assessment, examination and simulation own the underlying grades. A learner can capture an incorrect answer from a submitted single-choice practice question or examination item, or a completed laboratory result below its maximum score. Correct answers, unanswered exam items, and open attempts are ineligible. All entries use the existing session and tenant membership.

## Evidence and edits

PostgreSQL verifies the source's owner and eligibility before creating an entry. For a question, it snapshots the prompt, selected answer, correct answer, grading feedback and source revision. Exact item references are copied when available. For a laboratory, eligibility requires a completed attempt and a sealed submission tied to the attempt's scenario version. The snapshot stores the score, criterion scores, evaluator version and scenario fingerprint. Captured artifact bytes and checksums stay in simulation. The detail shows each criterion that lost points and links to the exact attempt, including after runtime cleanup, scenario retirement or a new grade. Deleting the source response, examination attempt, sealed submission or learner membership cascades to the entry.

Capture replays return the same entry. The newest-first index uses an owner-scoped cursor and returns up to 30 entries per page. The detail screen links to the original result in either interface locale. Practice links keep the question's original language.

A learner can add an optional category and up to 4,000 characters of notes. The category records the learner's judgment. Revision checks protect edits across tabs. A conflicting edit keeps the submitted draft and displays the currently saved note. The learner chooses what to save after reviewing both versions.

## Remedial flashcards

From a saved entry, the learner can draft a text card. Practice and examination drafts start with the original question, correct answer and feedback. Laboratory drafts let the learner write a question about a criterion and an answer describing the expected result. The learner edits the card and chooses a retention target before saving. The memory module owns the card and uses the regular FSRS queue, ratings and history. Queue and history link to the exact notebook entry. A learner can create multiple cards from one entry. Replaying the same creation request returns the original effect and preserves review progress.

The card references either a lesson edition or an exact mistake entry. Its tenant and learner must match the entry's owner. Deleting the entry removes its cards and their review events. Self-ratings on a remedial card record recall evidence. The original examination score and practical criteria remain unchanged. [Memory architecture](memory.md)

## Authorization

The web process can execute scoped capture, list, read and edit functions. Session validation and strict-exam admission precede any source or entry access. PostgreSQL derives the scope from the exact session, then uses explicit owner predicates and row-level security for entries. During a strict exam, both the HTTP ingress and direct SQL authority deny access across the learner's memberships. Result pages display a native capture form only for eligible visible results. Notebook responses use private no-store caching and server-rendered HTML.

## Verification and remaining scope

The SQL fixtures cover ineligible results, foreign replay, exact source revision, same-text retry, stale edits, strict restrictions, session expiry and deletion cascades. Browser checks cover practice and exam capture, plus a partial lab after cleanup and a later full-score attempt. The application recovery drill restores both practice and lab notes with the original evidence and owner boundary. [Practice and exam SQL](../../tests/sql/error-notebook.sql) · [Lab SQL](../../tests/sql/practical-error-notebook.sql) · [Lab browser fixture](../../tests/browser/labs.mjs) · [Recovery drill](../../infrastructure/postgres/README.md)

Learner-authored laboratory observations, cognitive assistance signals, recurrence analysis, corrective diagrams, graph relationships and adaptive recommendations are subsequent capabilities. Keep inferences about causes separate from recorded evidence and learner annotations.
