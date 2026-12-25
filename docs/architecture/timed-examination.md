# Timed theoretical examinations

The learner selects a fixed examination blueprint and receives a durable attempt for that blueprint version. The initial recipe contains one to fifty ordered, approved single-choice items from one program, curriculum version and language. Release freezes the blueprint settings and item identities. PostgreSQL validates eligibility and snapshots the pinned material when the learner starts. Operators can withdraw a blueprint from new attempts. Existing attempts remain available to their owners.

The examination snapshot carries the question and ordered options, exact source identity, and private key and feedback. Later question edits and approvals leave the attempt's material intact. Learner pages receive only the current prompt, the learner's saved answer and flags, navigation, and remaining time before finalization. The server requires an active session and matches both tenant and learner before reading or changing an attempt.

## Option order

Migration 0129 opts twenty original blueprints into balanced presentation in both languages. Before enabling another blueprint in `examination.independent_options`, check that its alternatives can stand alone. Keep the authored order for external papers and items that refer to option positions. Two-choice items retain their order.

At the first start, PostgreSQL assigns the answer to a randomly chosen least-used position among items of the same width and shuffles the remaining options. The stored attempt keeps this order through navigation, autosave, replay and grading by option ID. The policy leaves prior attempts and ordinary practice untouched.

## Blueprint studio

A platform catalog manager opens **Exam blueprints** from a course's authoring page. The manager selects a curriculum version and question language, enters the title and duration, chooses timed practice or a strict closed-book exam, and may set a minimum score on the 0–100 scale. Each selected row pins an approved question revision. Number the chosen questions consecutively from 1 to set the attempt order. A draft contains 1–50 questions. The browser offers up to 200 approved revisions within the selected scope.

After creating the draft, the manager reviews its pinned order and records a separate publishing decision with a rationale. PostgreSQL rechecks the course listing, scope and question approvals at publication. Withdrawal removes the blueprint from new attempts. Learners with an existing attempt can resume it and receive its result. A different recipe or configuration uses a new blueprint identity.

Browser actions use exact membership authority, immutable attribution and request identifiers. Visibility changes serialize on the blueprint, advance a revision and reject out-of-date forms. The database advances this revision for operator visibility changes as well. The draft importer and browser share the existing blueprint draft storage operation. The browser receives question summaries and pinned identifiers for composition. Grading material remains with the assessment and examination authorities. [Web runbook](../../infrastructure/web/README.md#blueprint-studio)

## Deadline and saving

PostgreSQL owns the absolute deadline. Every answer write locks the attempt and checks `clock_timestamp()` after any wait. The server renders the examination page, and a small Rust WebAssembly timer updates the displayed time from the server's remaining seconds. A restarted server and a reconnected learner use the stored deadline. Forms submit the expected revision for each answer. An identical retry preserves the previously recorded revision. A changed stale form displays a conflict and restores the latest saved values. The learner can save an answer, clear it, flag a question, and revisit it.

### Automatic answer saving

The Rust WebAssembly controller saves changes to the active question's selection and review flag. It sends one save at a time and retains the newest edit in the open page while waiting for acknowledgement. The existing answer endpoint accepts the same form and CSRF token with `Accept: application/json`. The response confirms the authoritative answer revision. PostgreSQL reads it while holding the same attempt lock as the answer write. The browser expects the next revision for a changed answer. A matching value that reappears after intervening revisions produces a conflict and calls for reloading the saved answer.

Question navigation and manual finalization wait for pending edits to reach the server. After a connection interruption, retry first resolves the exact request whose outcome was uncertain and then saves any newer edit. Reloading restores the answer committed in PostgreSQL. Browser memory holds uncommitted edits for the lifetime of the page. The native **Save answer** form remains available when the page runs without WebAssembly.

The compact success body is `{"revision":1}`. An HTTP 409 contains `reason` with `stale`, `expired`, or `submitted`. An invalid answer receives HTTP 422 with `reason` set to `invalid`. Ordinary form requests retain the native redirect and error screens. The response uses the same study permit, session, exact membership, deadline, and private cache policy as a native save. Apply migration 0073 and grant the web role execution on `examination.autosave_answer(text,uuid,integer,integer,text,boolean)` before deploying the enhanced form.

## Finalization and scoring

Manual finalization uses a separate database connection pool with execute permission on the session-scoped grading functions. It locks the attempt, reads the private grading inputs inside the same transaction, grades the fixed answer set with Rust's `SingleChoiceEvaluator`, and records one complete result. A failure before commit rolls back the terminal change. A repeated manual submission reopens the same result. Correct answers earn one point. Incorrect and unanswered items earn zero. The UI distinguishes manual submission from automatic deadline scoring.

The exam records use the fixed aggregate scoring policy `fixed-single-choice-sum/1` and remain independent of ordinary practice attempts and FSRS. Practical examination runtimes, weighted sections and adaptive selection remain separate roadmap items.

A blueprint can specify `objective_minimum_bps`, an integer from 1 through 10,000 in hundredths of a point on a 0–100 scale. The submitted result shows `100 × correct / total` and whether it meets the configured minimum. The Rust domain checks the exact fraction before rounding the display to two decimals. PostgreSQL freezes the minimum at release with the ordered question recipe and exposes it through the owner-authorized submitted view. Manual and deadline scoring both preserve the same immutable raw question results for analytics, review and error capture.

The AWS Cloud Practitioner rehearsal uses raw practice credit. This reference draft covers a specific objective and requires separate editorial review before publication. [AWS draft](../../content/programs/aws/cloud-practitioner/README.md)

## Deadline worker

`examination-worker` polls PostgreSQL for expired active attempts with eligible retry schedules. The attempt row is the durable work item. A bounded batch of one uses `FOR UPDATE SKIP LOCKED`, reads the frozen grading inputs, calls the same Rust evaluator as manual submission and saves the result before releasing the row. The worker role can only claim, complete or defer eligible work. Completion and deferral require a claim from the current transaction. No learner session or current publication is required to grade an accepted attempt.

An interrupted transaction releases the row for another worker. A deterministic failure defers the item with bounded backoff. The fifth failure quarantines it for review. Manual finalization remains available if the snapshot can be evaluated. Database or connection failures roll back and leave eligibility intact. The worker reconnects with bounded backoff. Result, completion source and actual submission time become immutable at commit.

The deadline cuts off saves. After it passes, the learner can refresh the result or use the manual fallback while the deadline worker is pending. Only saved answers are scored. The worker supports multiple instances, with one transaction per attempt and no long external calls. The shared validator allows up to 16 MiB of result JSON so the entire supported 50-item recipe fits even with JSON text escaping.

## Closed-book profile

An operator selects `strict-theory-closed-book/1` before releasing a theoretical blueprint. Existing blueprints default to `timed-practice/1`. The profile becomes immutable at release and is copied into every attempt. The exam listing explains the restriction before start. The learner can use either interface locale to resume the same attempt. The language of the questions comes from the blueprint.

While a strict attempt is active, the learner's other sessions and tenant memberships inherit the restriction. Only an exact membership can discover, read, save or submit the attempt. Requests from another membership get a generic block with no attempt identifier. Static assets and session identity remain available. Lessons require an active session for all readers. Public catalog metadata remains discoverable.

The Axum boundary checks product routes before calling their handlers. Study, search, earlier results, editorial functions, and lab requests are blocked with HTTP 423 and no-store caching. The PostgreSQL exam and lab authorities apply the same policy to exam history and edits, lab creation, terminal ticket issuance, redemption and lease renewal. MCP lesson reads use the learner-wide study policy and hold it through a bounded stdio flush. [MCP lesson access](mcp-lessons.md#consent-and-release)

The stable learner identifier determines the PostgreSQL policy lock. An allowed web operation acquires a session-bound 12-second permit under a shared transaction lock. Admission and the handler share an 8-second execution budget. Both web and grading connections enforce a 3.5-second PostgreSQL statement limit. The response is returned only after PostgreSQL confirms that the permit and session are still valid. A canceled request or deleted session leaves its permit in effect until expiry. Normal admissions prune expired rows in bounded batches. This gives a strict start a bounded way to detect in-flight help without retaining a database connection during inference. Admission holds the exclusive policy lock and fails without starting the clock while a live permit, an uncleaned lab, or a live terminal lease exists. The restriction ends on committed submission or at the stored deadline. An expired attempt can still be finalized with its saved answers.

The guarantee applies to the implemented platform routes and scoped terminal authority. Production deployments must keep the direct operator CLI and Docker connection on the execution side of the trust boundary. Previously delivered data and external assistance are outside the platform's control.

## Simulados page

`/{locale}/exams` follows the design's "Simulados e exames". The design's tabs become in-page sections, so every exam stays on one page without a script:

- **Sections.** Practical exams come first, then theory exams, then the history. The "Práticos", "Objetivos e teóricos" and "Histórico" links jump to each one.
- **Active session.** Every exam with an attempt still under way gets a banner with "Back to the exam".
- **Program filter.** `?program=<id>` filters the page. The learner's track programs and the chosen program are shown as chips, and every other program waits behind "More programs".
- **Cards.** Each card shows:
  - the program and the state (in progress, finished, strict mode or not started);
  - the format;
  - the questions, the duration and the program's passing percentage;
  - the learner's score on a bar marked at the pass line;
  - start, resume, review and, after a graded timed practice, retake.
- **History.** Finished exams are listed newest first, with the date, score, minutes taken, pass or below the pass line, and a link to the correction.
- **How the practical exam works.** A side panel summarizes it in four steps.

### Retaking a timed practice

Start and resume always return the latest owned attempt. **Retake exam** submits its own form key bound to the session, blueprint, exam kind and previous attempt. Under the membership and blueprint lock, PostgreSQL compares the previous id to the latest attempt. Only a matching submitted timed practice can start a fresh clock with new answer rows. A duplicate or stale request returns the latest attempt, even after a subsequent submission. A deadline pending grading still counts as active. Closed-book exams retain a single attempt.

`examination.my_exam_history(session, locale)` expands each visible exam to the same tenant and learner’s attempts. A strict session sees only the admitted attempt. Cards use the latest attempt and history links go to each individual result. The history also supplies the passing percentage when reviewing earlier attempts. The existing `my_exam_overview` returns just the latest attempt per blueprint.

Deploy migration 0131 after 0124. Grant the web login `EXECUTE` on `examination.my_exam_history(text,text)`, `examination.my_exam_overview(text,text)` and `examination.start_attempt(text,uuid,uuid)`. The two-argument start keeps its existing replay contract.

## Local verification

The web harness loads a two-item Portuguese blueprint. It checks private prompts and ownership, saves and clears flags, reloads the attempt, mutates a source question to exercise snapshot stability, and rejects an answer after the PostgreSQL deadline. The learner then finalizes and sees the same result on retry. The PostgreSQL recovery harness compares an in-progress saved answer and a separate finalized result before and after restoration. [Browser harness](../../infrastructure/web/README.md) · [Recovery harness](../../infrastructure/postgres/README.md)

The strict drill checks a blocked start while a permit or lab is still active, exact access through alternate sessions, generic denial in another membership, and restoration of normal access after submission or deadline expiry. It cancels a client during a real row-lock wait, observes another session hit the database statement limit, and confirms that the saved answer and revision survived both requests. The recovery harness restores an active strict attempt, its selected answer, and the cross-membership restriction. [Strict SQL checks](../../tests/sql/strict-examination.sql) · [Terminal authority checks](../../tests/sql/terminal-authority.sql) · [Strict browser journey](../../tests/browser/strict-examination.mjs)

The deadline drill checks rolled-back claims, separate roles, an expired attempt waiting on a manual row lock, recovery with a fresh Rust worker, immutable replay and a maximum-length 50-item result. The recovery harness restores one sealed deadline result and then finalizes a separate pending attempt under the restricted worker role. [Deadline SQL checks](../../tests/sql/examination-deadline.sql) · [Browser journey](../../tests/browser/examination.mjs) · [Worker runbook](../../infrastructure/web/README.md#deadline-worker)
