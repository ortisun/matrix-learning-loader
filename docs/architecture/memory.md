# Personal recall and FSRS scheduling

A learner opens a published lesson edition or an owned error notebook entry, writes a question and answer, and chooses desired retention between 70% and 99%. New cards enter the daily queue immediately. The bilingual review screen asks the learner to recall before revealing the answer and the four self-rating choices. The history page shows up to fifty recorded decisions, including the learner's rating, the pre-review recall estimate where available, the scheduled interval and the UTC deadline. Cards made from an error link to the original entry in both places. [Error notebook](error-notebook.md)

A completed cited Library draft can also seed an editable card. The learner checks the excerpt, confirms the text and retention, and reviews the saved card through the same FSRS queue. [Flashcards from cited drafts](generated-flashcards.md)

## Guided sessions

Today fixes the due card identifiers and expected review sequences at the start of a guided session. A program focus restricts the queue to that program, including cards made from its mistakes. The session address carries the assignments and a random run ID. Each step rechecks ownership, the due date and sequence. A skipped card remains due. A card rated in another tab cannot silently be replaced by a different one.

The summary counts the caller's committed review events marked with this run ID. Ratings from the regular queue or daily plan have no run ID. Migration 0128 adds the nullable column and a partial index. The web role also needs `SELECT (entry_id, program_id) ON workspace.mistake_entry` under the existing owner policy. See [verification grants](../../infrastructure/web/verify.sh).

## Scheduling contract

The backend uses the Rust fsrs crate pinned to 7.0.0 (BSD-3-Clause) with its FSRS-7 default parameter vector. Each review records the actual parameters, library version, time, elapsed whole days, desired retention, rating, estimated recall before the review, and resulting difficulty and both stability traces. The next interval rounds the selected model interval to the nearest day with a minimum of one day. Due time advances in multiples of 24 hours. Elapsed time uses complete 24-hour periods since the preceding review, including across daylight-saving transitions. The first review has no prior recall estimate. [Upstream scheduling examples](https://github.com/open-spaced-repetition/fsrs-rs)

The authoritative state is the immutable event sequence in PostgreSQL. A security-invoker view derives each owner's latest schedule. No job needs to mutate a card when its deadline passes. The queue selects the oldest due card first, with a stable identifier tie-break. Each form binds the session, card and next sequence number. A unique event key prevents concurrent repeats from recording a second review. A retry with a different rating receives 409. Both the history and queue use transaction-scoped identity and row-level security.

Self-ratings provide recall evidence. Practical competency, independent exam performance and calibrated readiness have their own evidence requirements.

## Forecast evaluation

The performance dashboard pairs the stored pre-review forecast with the rating from the same committed review. Hard, Good and Easy count as reported recall. Again counts as reported failure to recall. Each evaluated review has a valid stored forecast, supported scheduler version and parameter vector, and records at least one elapsed day since its preceding review. The preceding review can fall outside the selected window. An initial review contributes to total activity.

The current program and curriculum filter applies to the owning lesson or error notebook entry. The same dashboard request uses one scoped observation time and exact 24-hour days. Each scheduler version and exact parameter vector forms a separate group. PostgreSQL rounds each probability to the nearest millionth before assigning its ten-percentage-point band and aggregating the integer counts and sums. The final band includes 100%. The dashboard shows the four most recent groups and totals across all groups in the selected window. The parameter fingerprint identifies a group without exposing the values of its parameters.

Rust computes the mean predicted recall, the fraction of reviews reporting recall and the binary Brier error. For predictions `p` and outcomes `y` in `{0, 1}`, the Brier score is the mean of `(p - y)²`. The panel displays it on a 0–1 scale and lower values indicate smaller prediction errors in the sample. The visible bands compare the mean prediction with the observed rate for the reviews in that band. [Brier's forecast scoring paper](https://journals.ametsoc.org/view/journals/mwre/78/1/1520-0493_1950_078_0001_vofeit_2_0_co_2.xml) · [FSRS implementation](https://github.com/open-spaced-repetition/fsrs-rs)

The comparison appears after at least 30 eligible reviews on 10 different cards in the same group. A displayed band requires at least five eligible reviews on three cards. Lower-sample groups and bands retain counts. These display thresholds limit the presentation of sparse comparisons and carry no statistical confidence guarantee. Repeated reviews may concern the same card, ratings are self-reported and the reviewed sample depends on learner behavior. Empirical validation with representative data, uncertainty estimates and per-user parameter fitting remain separate work.

## Image occlusion

A learner opens an approved lesson and selects **Create visual flashcard**. The learner supplies a static PNG, a question, a textual answer, a description of the visible image and one rectangular region in source pixels. The top-left corner is `(0, 0)`. A localized native form supports keyboard entry and submission. The Rust/WASM preview mounts on the server-rendered form, checks the PNG header before opening an object URL and updates the rectangle as the learner edits its coordinates. The image stays on the device until the learner submits the form. [PNG image header](https://www.w3.org/TR/png/#11IHDR)

Rust decodes the upload under a byte and pixel limit and encodes two fresh PNG images. The prompt replaces the selected pixels with an opaque fill. Both images omit input metadata. PostgreSQL stores the pair in an owned `memory.visual_card` row associated with the existing `memory.card`. Creation persists both rows in one transaction and replays an identical request. A changed retry conflicts. Limits are 1 MiB for the upload, 1,600 pixels per side, one million pixels total, 2 MiB per stored image and 32 MiB of image data per membership. [PNG decoder contract](https://docs.rs/png/0.18.1/png/struct.Decoder.html) · [Visual card migration](../../migrations/0055_visual_cards.sql)

The daily queue and assigned plan use the same card identifier and FSRS event sequence as text cards. Both pages use server-rendered navigation and native forms. Before reveal, the response contains only the prompt image, question and description. An explicit reveal request for the currently displayed card shows the original and the rating form. Each image request independently checks session, membership and strict examination policy. Image responses use `private, no-store` and `image/png`. A card or membership deletion cascades to its visual data. Learner-initiated card deletion and import from editable diagrams are separate capabilities.

## Reproduction

Run infrastructure/web/verify.sh with the prerequisites in the web runbook. The harness creates a lesson card at 93% desired retention, reviews it in Chromium, retries the submission, checks ownership from a second session and inspects the persisted event. It shifts the synthetic first occasion back thirty days and submits a lapse rating concurrently. A Rust integration test replays both ratings using the stored parameter vectors, compares all three state fields, checks predicted recall and verifies both deadlines. Separate SQL assertions cover the initial review and 23-hour and 24-hour elapsed boundaries. The harness also creates and reviews a card linked to a theoretical error. With `VERIFY_LABS=1`, it exercises the same queue with a learner-authored practical card. All fixture data is ephemeral.

The visual fixture submits synthetic PNGs through the native form. It checks masked and original pixels, direct image authorization and reveal before rating. The same browser run rates a visual card from a saved plan and checks the unchanged assignment and retry behavior. The application recovery harness fingerprints both stored images under the restricted reader role. [Web verification](../../infrastructure/web/verify.sh) · [Application recovery](../../infrastructure/postgres/verify-app.sh)

## Review session

The review page shows the cards due today split into new (never reviewed) and review, an estimate of two minutes per card (the study plan's figure), and the next due card with its kind (question and answer, cloze for cards whose question contains the `_____` blank, or image occlusion) and the lesson it came from. Each rating shows the interval it would schedule. The preview and grading use the same `next_states` function in `apps/server/src/memory.rs`, so the interval shown is the one recorded. Intervals are whole days, at least one; there are no intra-day learning steps.

The page stays server-rendered with native forms and does not load the shared runtime, like the study plan, so keyboard shortcuts (Space to reveal, 1 to 4 to rate) are not offered; adding them needs a decision about scripts on review pages.

## Card kinds and decks

A card is `basic` or `command` (`memory.card.kind`, migration 0099). The card form offers "The answer is a command to type during review". During review a command card shows a field for the command; "Check" submits it with a plain GET and the server compares it with the answer using `learning_domain::recall::same_command`, which ignores a leading `$ ` prompt, line continuations and repeated whitespace but not case or argument order. The result and the answer are then shown; the learner still rates the recall. The page keeps working without scripts.

Decks group cards by the curriculum domain of the lesson they came from; cards made from the error notebook form the "Error notebook" deck. `memory.card_decks(session, locale)` returns each deck with its due and total counts and each card's deck key (`<public program id>:<domain id>`), with domain titles in the page's language. `?deck=` limits the queue, its counts and the next card to one deck, and rating returns to the same deck.

Deployment: apply migration 0099, add `kind` to the web login's column-level `INSERT` on `memory.card` (`INSERT (id,edition_id,question,answer,target,kind)`), and grant it `EXECUTE` on `memory.card_decks(text,text)`.

## Review techniques

The review page shows the learner's study techniques beside the card, all as server-rendered forms (`apps/server/src/review_techniques.rs`, `memory.review_preference`):

- **Desired retention** (85, 90 or 95%) replaces every card's own target when grading and when previewing intervals. Until the learner chooses one, each card keeps its target.
- **Interleaving** (on by default) takes due cards in due order across lessons. Turned off, the queue finishes one lesson's due cards before the next.
- **Elaboration** adds a prompt under the revealed answer to explain why it is true.
- **Pomodoro** cycles of 25 minutes of focus and 5 of rest (`learning_domain::pomodoro`). The start and pause times are stored, so the clock survives the page load after each rating; CSS animates the remaining time from the elapsed time the server renders.
- **Feynman technique**: explain the current card's lesson in plain words. The form posts to the notebook, which saves the explanation as a note tagged `feynman`, and links back to the lesson for comparison.

Deployment: apply migration 0104 and grant the web login `SELECT, INSERT, UPDATE` on `memory.review_preference`.
