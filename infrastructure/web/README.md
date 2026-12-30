# Web foundation experiment

Build from the repository root. Use wasm-bindgen-cli 0.2.130 to match Cargo.lock. Install a Chromium browser through Playwright or point CHROME_BINARY at an existing Chromium executable.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
cargo build --locked -p learning-server -p catalog-check
cargo build --release --locked -p learning-web --target wasm32-unknown-unknown --features hydrate
wasm-bindgen --target web --remove-name-section --out-dir target/site/pkg target/wasm32-unknown-unknown/release/learning_web.wasm
npm ci --prefix tests/browser
(cd tests/browser && npx playwright install chromium)
infrastructure/postgres/build.sh
infrastructure/web/verify.sh
```

On 2026-11-29 Chrome on macOS ARM64 rendered both locales, focused the catalog toggle by keyboard, expanded the list with Enter and collapsed it with Space. The release learner WASM asset measured 3,383,070 bytes before compression and 446,010 bytes with local gzip. The test uses an ephemeral Chromium profile. JavaScript in the learner application loads generated bindings. UI state and event handling are Rust.

Axum reads public listings from PostgreSQL and passes the same serialized state to both renderers. A non-owner database login resolves opaque session cookies through a narrowly granted function. Transaction-local tenant and user settings govern RLS on private notes. The test alternates users, checks an attempted tenant override, expires and revokes sessions, and verifies that unauthenticated requests fail. Session creation in this experiment is a privileged test fixture. Public identity-provider login and production deployment remain separate work.

The harness owns a temporary database container, loopback ports and server process. It removes them on exit. For development, start the server from the repository root after applying the numbered SQL migrations with an owner credential. Supply DATABASE_URL for a limited runtime login with the grants in verify.sh. LISTEN_ADDR defaults to 127.0.0.1:3000.

## CKS learner journey and restart

```sh
VERIFY_LEARNER_JOURNEY=1 infrastructure/web/verify.sh
```

The optional drill enables both self-hosted [editors](../editors/README.md) and the [Docker laboratory terminal](../labs/README.md). It uses the same build prerequisites as the default web verifier and runs with learner generation disabled. It approves the exact Portuguese binary-integrity lesson and loads its approved scenario in a disposable database. This approval is a test fixture. The shipped lesson revisions still follow the editorial workflow.

A fresh learner opens the course from the catalog and reads the lesson, its five-step flow and official reference links. The learner saves a contextual note and native diagrams in Excalidraw and Draw.io, reviews a personal card, and uses the browser terminal to stage the matching binary fixture without writing its checksum. The real worker records 70/100, preserves the missing criterion, and removes the container. The learner captures the mistake, reviews a linked card and saves a plan that explains the recommendation using that exact attempt. The dashboard independently reports one practical attempt and two recall reviews.

The harness closes Chromium and restarts Axum, the terminal gateway, the terminal broker and the same PostgreSQL container. A fresh Chromium process reopens the saved work, schedule, dashboard and recommendation. A different learner receives no private content. A read-only PostgreSQL check compares an exact digest covering the note, native editor data, sealed result, mistake, cards, FSRS decisions and plan before and after the restart. This drill exercises persistence on the existing database volume. The [backup recovery drill](../postgres/README.md) exercises point-in-time recovery on a separate volume.

## Supervised Kubernetes policy pilot

Enable `LAB_KUBERNETES_BROWSER_ENABLED=true` when the supervised capture and grade workers are available. Apply migration `0082_browser_supervised_kubernetes.sql`. Grant the web login only the two pilot capabilities. The ordinary lab routes also run with this option disabled. [Capture host setup](../labs/README.md#durable-supervised-capture-and-grading)

```sql
GRANT EXECUTE ON FUNCTION simulation.browser_kubernetes_labs(text,uuid),
    simulation.submit_browser_kubernetes_lab(text,uuid,uuid,uuid,jsonb)
TO web_runtime;
```

An operator inserts an enrollment for an active tenant membership, an approved lesson edition and an exact supervised scenario. An operator can withdraw the enrollment by deleting that row.

```sql
INSERT INTO simulation.browser_kubernetes_enrollment(
    tenant_id,learner_id,edition_id,scenario_id,scenario_fingerprint
)
SELECT :'tenant'::uuid,:'learner'::uuid,:'edition'::uuid,scenario_id,scenario_fingerprint
FROM simulation.supervised_kubernetes_profile WHERE scenario_id=:'scenario'::uuid;
```

The eligible learner opens the lesson, selects the Kubernetes policy exercise and submits JSON in a native form. The shared result page shows progress and criterion scores; the private authorization matrix stays in the assessment pipeline. [Admission and replay](../../docs/architecture/lab-submissions.md#browser-pilot-admission)

Run the Chromium drill with the normal web build prerequisites and the local Kind and Docker images used by the durable capture test.

```sh
VERIFY_KIND_BROWSER=1 infrastructure/web/verify.sh
```

The local drill checks the Portuguese exercise with JavaScript disabled. It submits a policy with an extra `watch` permission, verifies cluster removal, then expects 80/100 and a private error notebook entry. It also checks that an exact retry preserves the attempt, that a changed submission conflicts and that withdrawal blocks the form while keeping the owner's result available.

## Catalog administration

Open `/{locale}/admin/programs` with an active session for an explicitly authorized catalog manager. The same permission also makes **Manage programs** available from the learner catalog. The capability applies to the shared platform catalog and is attached to one exact tenant membership. Grant it through a privileged operational connection. An ordinary learner or tenant administrator inherits no catalog authority.

```sql
INSERT INTO identity.platform_catalog_manager (tenant_id, user_id)
VALUES (:'tenant_id'::uuid, :'user_id'::uuid);
```

Apply migration `0022_catalog_administration.sql`. Grant the web login `SELECT` on `catalog.public_program` and `EXECUTE` on `catalog.can_manage_programs(text)`, `catalog.admin_programs(text,text,integer)` and `catalog.admin_create_program(text,text,text)`. Remove any existing web login grant on `catalog.program` after updating the application. Keep role assignment and audit records accessible only to operators.

The catalog administration page is rendered by Leptos on the server. Its native form creates an unlisted program and records one catalog creation audit event. An identical retry preserves the existing program and its visibility. A conflicting name leaves the stored program intact and returns a conflict. Removing a membership revokes its manager capability and leaves the audit event attributed to the recorded membership IDs. The browser verifier checks permission denial, keyboard submission, public draft exclusion, cursor pagination, locale switching and form submission with JavaScript disabled. The usual test identity fixture supplies a temporary session. Public identity-provider provisioning remains open work.

Run `infrastructure/web/verify-catalog-concurrency.sh` to verify what happens when a create waits on a session revocation, a manager grant deletion or a program code while its session expires. The drill uses separate connections to a disposable PostgreSQL instance and asserts that each denied create leaves both catalog and audit state untouched.

The content studio links each program to its curriculum versions and saved lesson editions. Migration `0023_content_authoring.sql` adds the scoped read and write functions used by that screen. Copy the corresponding `GRANT EXECUTE` statements from `verify.sh` to the web login. Keep the invoker storage functions and raw authoring tables outside the web login's grants. The authorized browser path records one event per new inventory or lesson edition.

## Courses, lesson order and lesson questions

Apply migrations `0133_courses.sql` to `0139_lesson_labs.sql`, in order, before starting the application that needs them. Then grant the web login `EXECUTE` on `workspace.courses(text,text,uuid)` and `SELECT` on `assessment.lesson_prompt`. The course page, the course list on Today and the questions at the end of a lesson read only these two.

The four files that a content package may carry are written by the author login. Give it `EXECUTE` on `assessment.store_lesson_items(text,text,jsonb)`, `simulation.store_lesson_labs(text,text,jsonb)`, `content.store_lesson_order(text,text,jsonb)` and `content.store_retired_lessons(text,text,jsonb)`. Keep `assessment.lesson_item`, `simulation.lesson_lab_link`, `content.lesson_order` and `content.retired_lesson` outside both logins' grants. The [import guide](../../docs/content-authoring/import.md) shows the commands, and [ADR 0035](../../docs/adr/0035-courses-tracks-and-lesson-questions.md) records the decision.

## Editorial review and listing

Apply migrations `0024_browser_review.sql` and `0025_browser_listing.sql` and grant the web login the six editorial and listing functions shown in `verify.sh`. Grant the human reviewer role through a separate operator connection.

```sql
INSERT INTO identity.platform_content_reviewer (tenant_id, user_id)
VALUES (:'tenant_id'::uuid, :'user_id'::uuid);
```

Reviewers use `/{locale}/review`. They approve an exact edition from its preview and enter the rationale. Catalog managers open **Catalog visibility** in the course studio to publish or withdraw a course. A publish request requires at least one approved lesson edition. Treat that count as availability evidence. Use the curriculum coverage report for scope or readiness decisions.

The web drill uses separate synthetic reviewer, manager and learner sessions. It checks approval before listing, selection of the latest approved edition, preservation of previously approved edition links, withdrawal and replay of a prior publication request. The database drills also verify browser reviewer attribution and the versioned visibility audit.

Apply migrations `0026_question_authoring.sql` and `0027_question_review.sql` for the question bank and question review queue. Give the web login the six scoped assessment functions in `verify.sh`. Migration `0116_question_review_paging.sql` pages the review queue 50 drafts at a time and filters it by program; grant the web login `assessment.reviewer_question_page(text,uuid,integer)` and `assessment.reviewer_question_programs(text)` too, and keep `assessment.waiting_questions()` outside its grants. Give the existing CLI author login execute access to `assessment.store_practice_draft(text,text,text,text,integer,text,jsonb)` while retaining its existing item and key grants. Keep assessment tables, private material helpers and audit tables outside web login grants.

The browser drill creates and reviews two revisions with different correct answers, then completes an existing attempt under its original revision and a new attempt under the current revision. It checks that private feedback and the correct option identifier stay out of the pre-submission response and hydration state.

## Timed examinations

Apply all application migrations before updating the server. The theoretical blueprint studio uses migration 0074. Grant both logins usage on `examination`. The learner web path needs `list_blueprints_with_profile`, `start_attempt`, `read_attempt_with_completion`, `save_answer`, `autosave_answer`, `begin_web_request` and `finish_web_request`, with the signatures shown in `verify.sh`. Give the grading login execute access to `prepare_submission` and `finish_submission`. Set `EXAM_GRADING_DATABASE_URL` to that limited grading login before making blueprints available. The operator fixture in `examination-fixture.sql` demonstrates timed practice and strict closed-book recipes with synthetic questions.

Run `VERIFY_EXAM_AUTOSAVE=1 infrastructure/web/verify.sh` with the Rust WebAssembly assets rebuilt. The Chromium case exercises an isolated strict attempt with live answer changes and the authenticated autosave acknowledgement. The ordinary suite also exercises the native forms with JavaScript disabled. [Automatic answer saving](../../docs/architecture/timed-examination.md#automatic-answer-saving)

The browser drill covers an owned attempt, saved choices and flags, reload, stale edits, quiz-source changes, deadline rejection and the final result. A strict attempt blocks study requests across the learner's sessions and memberships. Lessons require an active session, including when a reader comes from the public program listing. Exact attempt recovery remains available and the restriction ends on submission or expiry. The accepted snapshots and results are recoverable from PostgreSQL. [Examination architecture](../../docs/architecture/timed-examination.md)

`VERIFY_REFERENCE_PROGRAMS=1 infrastructure/web/verify.sh` also runs the application through the AWS Cloud Practitioner reference draft. It imports the exact bilingual curriculum, lessons, question revisions and ordered blueprint files. The test uses disposable reviewer and operator actions to publish the fixture, then uses Chromium to read both lesson editions and check the raw practice credit. Apply migration 0065 to enable the blueprint authoring command and the objective-score view. [Blueprint import](../../docs/content-authoring/import.md#import-an-examination-blueprint)

### Blueprint studio

Apply migration 0074 and grant the web login execution on the six `examination.author_*blueprint*` functions listed in `verify.sh`. Open **Exam blueprints** from the course authoring page. The functions derive the catalog manager from the active session. Keep blueprint tables, publication audit and the importer function outside the web login's grants.

Run `VERIFY_BLUEPRINT_STUDIO=1 infrastructure/web/verify.sh` to test composing and publishing a strict blueprint in Chromium with JavaScript disabled, then withdrawing it while a learner has an active attempt. The SQL fixture separately checks stale requests, exact replay, approved scope and frozen material. [Blueprint studio architecture](../../docs/architecture/timed-examination.md#blueprint-studio)

### Timed practical exams

Apply migrations `0075_practical_examination.sql` and `0076_practical_blueprint_studio.sql` before upgrading the web application or lab worker. Grant the web login execution on the four practical learner functions and the five practical authoring functions shown in `verify.sh`. Keep blueprint tables, audit records and sealed evidence outside the web login's grants. Existing catalog managers open **Practical exams** in course authoring and compose a draft from an exact approved edition and terminal-allowlisted scenario. A separate action publishes or withdraws the blueprint with a recorded reason.

The operator import path also accepts an explicit duration within the scenario's approved lifetime.

```sql
INSERT INTO examination.practical_blueprint(edition_id,scenario_id,title,duration_seconds,available)
VALUES (:'approved_edition_id'::uuid,:'approved_scenario_id'::uuid,:'title',120,true);
```

Add `access_profile` with `'strict-practical-closed-book/1'` to the insert for a closed-book practical exam. Migration 0083 adds the profile. Grant the learner web login `list_practical_blueprints_with_profile` and `read_practical_attempt_with_profile`, as in `verify.sh`. The server now calls those two functions. Migration 0084 lets the studio select the profile. Grant the web login `author_create_practical_blueprint_with_profile`, `author_practical_blueprints_with_profile` and `author_practical_blueprint_with_profile` before updating the server.

The browser terminal and the registration worker must be enabled for new learner starts. Reuse the existing terminal broker and gateway setup. The learner opens **Practical exams** in **Practice exams**. Existing attempts retain their deadline and task across withdrawal. [Terminal runbook](../labs/README.md#browser-terminal-discovery) · [Practical exam architecture](../../docs/architecture/practical-examination.md)

Run `VERIFY_PRACTICAL_EXAM=1 infrastructure/web/verify.sh` with a freshly built native server and WebAssembly module. The flag enables the real Docker worker, terminal broker, and gateway. It uses synthetic recipes in the disposable database. The closed-book drill uses its own learner with two memberships, so the restriction does not affect the other drills.

Run `VERIFY_PRACTICAL_BLUEPRINT_STUDIO=1 infrastructure/web/verify.sh` to include catalog manager draft creation, publication, withdrawal and learner resumption with the practical runtime drill.

### Laboratory scenario studio

Apply migrations `0077_scenario_studio.sql` through `0079_scenario_qualification_queue.sql` and grant the web login the scoped `simulation` studio functions listed in `verify.sh`. Managers open **Lab scenarios** in course authoring. Saving a draft queues the execution test. Independent content reviewers open the scenario queue from editorial review and can approve a revision after the worker records a pass. Studio role grants leave the existing operator-controlled terminal fingerprint allowlist private.

Run `VERIFY_SCENARIO_STUDIO=1 infrastructure/web/verify.sh` to verify creation, the trusted Docker test, independent approval and learner visibility. `VERIFY_GENERATED_LABS=1` adds a model-generated draft that is saved through the studio and qualified in Docker. [Generated laboratory drafts](../../docs/architecture/generated-laboratories.md) The Docker host needs the same pinned image as the laboratory worker. [Scenario studio architecture](../../docs/architecture/scenario-studio.md)

### Deadline worker

Create a dedicated worker login and grant only these examination functions. Keep its connection string separate from the web and manual grading credentials.

```sql
GRANT USAGE ON SCHEMA examination TO examination_deadline_worker;
GRANT EXECUTE ON FUNCTION examination.claim_expired_attempt(),
    examination.finish_expired_attempt(uuid,jsonb),
    examination.defer_expired_attempt(uuid,text) TO examination_deadline_worker;
```

Run the worker in the foreground under a process supervisor with `DATABASE_URL` set to the dedicated login.

```sh
cargo run --locked -p examination-worker
```

Use `-- --once` to process at most one eligible attempt. Continuous mode polls every two seconds when idle and resumes polling after reconnects. Inspect `status=error` logs for database access or configuration failures and `status=quarantined` for repeated evaluation failures. The logs omit attempt identifiers and grading data. An authorized operator can inspect counts by `deadline_finalization_status` and `deadline_finalization_error` in `examination.attempt`. Qualify backlog drain, alerting and deployment recovery at production scale.

## Error notebook

Apply migrations `0032_error_notebook.sql` and `0033_practical_error_notebook.sql`. Grant the web login `workspace.capture_mistake(text,text,uuid,integer)`, `workspace.capture_lab_mistake(text,uuid)`, `workspace.list_mistakes(text,uuid)`, `workspace.read_mistake_with_practical(text,uuid)` and `workspace.save_mistake(text,uuid,integer,text,text)`. The public database roles have no raw entry or submission access.

Open `/{locale}/mistakes` to review saved mistakes. An incorrect practice response or examination item, or a completed lab below its maximum score, shows a native save action. The browser harness checks idempotent capture, original feedback and references, foreign access and conflicting notes. Enable `VERIFY_LABS=1` to exercise practical capture, including opening a partial grade again after a later full score. [Error notebook architecture](../../docs/architecture/error-notebook.md)

Apply `0034_mistake_flashcards.sql` for remedial cards. Grant `EXECUTE` on `memory.create_mistake_card(text,uuid,uuid,text,text,smallint)` to the web login. For an existing deployment, revoke any table-level `INSERT` on `memory.card` granted to the web login or inherited from its roles. Grant `INSERT (id,edition_id,question,answer,target)` for the existing lesson-card route (with `kind` from migration 0099). Keep the existing `SELECT` grants on `memory.card` and `memory.schedule`, plus `SELECT, INSERT` on `memory.review`. The SQL fixture checks that web writes to the source column go through the scoped function.

Apply `0055_visual_cards.sql` before running the web application with visual recall. Grant `SELECT (card_id,width,height,description)` on `memory.visual_card` and `EXECUTE` on `memory.create_visual_card(text,uuid,uuid,text,text,text,smallint,text,integer,integer,integer,integer,integer,integer,bytea,bytea)` and `memory.read_visual_face(text,uuid,boolean)` to the web login. Image bytes are available through the scoped read function. Keep the private image route under the same examination middleware as the review queue. The web harness exercises image occlusion in the daily queue and in a saved study plan. [Memory architecture](../../docs/architecture/memory.md#image-occlusion)

The visual form loads the shared WASM module for the preview. The daily queue, review history and assigned plan use native pages and load no hydration assets. The browser gate checks the authoring asset requests and verifies that revealing a visual review does not load the runtime.

These release measurements were taken on ARM64 macOS with wasm-bindgen 0.2.130. Each gzip value comes from `gzip -c` on the generated module. The `--remove-name-section` flag removes packaged debug names. The compiler output under `target/wasm32-unknown-unknown/release` remains available for debugging. The preceding same-shell terminal build measured 4,617,793 bytes before compression and 608,361 bytes with gzip. [Terminal build measurement](../labs/README.md#browser-terminal-discovery)

| Visual recall implementation | Packaged WASM bytes | Gzip bytes |
|---|---:|---:|
| Full hydration with debug names | 5,974,060 | 739,721 |
| Full hydration with debug names removed | 1,642,180 | 545,080 |
| Scoped preview with debug names | 4,058,562 | 553,882 |
| Scoped preview with debug names removed | 1,223,847 | 414,335 |

Transfer time and startup on target devices remain release measurements.

Choose **Create review flashcard** on an owned notebook entry, edit the draft, and save it to the daily queue. The browser harness exercises an edited theoretical card and a self-authored practical card with `VERIFY_LABS=1`. It checks replay, session ownership and the saved FSRS decision. [Remedial cards SQL fixture](../../tests/sql/mistake-flashcards.sql)

## Learner evidence

Apply migrations through `0071_recall_calibration.sql`. Grant the web login `USAGE` on schema `analytics` and `EXECUTE` on `analytics.learner_evidence(text,uuid,text,integer)`. The report runs in PostgreSQL and the web process under the existing session and strict examination policy.

Open `/{locale}/dashboard` from the catalog. The native filter accepts a program and curriculum version plus a 7-, 30- or 90-day window. See the daily UTC activity, open the exact daily results, and compare both halves of the selected period for each observed objective and modality. The SQL fixtures cover date boundaries, score reconciliation, version and grading context, tenant isolation and strict mode. The browser harness uses the assessment and recall records it creates, and `VERIFY_LABS=1` includes sealed practical grades. [Evidence architecture](../../docs/architecture/learner-evidence.md)

Run `VERIFY_RECALL_CALIBRATION=1 infrastructure/web/verify.sh` to check the bilingual dashboard with synthetic review pairs in Chromium. This option retains the calibration fixture for the duration of the disposable browser run. It exercises exact program scope, model parameter separation, the minimum sample requirement, and the mobile layout. [Forecast evaluation](../../docs/architecture/memory.md#forecast-evaluation)

## Examination readiness

Apply migrations through `0072_strict_item_history.sql` after deploying a server that accepts the new optional evidence field. Grant the web login `USAGE` on schema `analytics` and `EXECUTE` on `analytics.readiness_input(text,uuid,text)`. A deployment operator inserts each reviewed policy revision into `analytics.readiness_profile`. Keep policy writes and read access to raw grades outside the web role. Profiles use internal program IDs and exact inventory versions. The chooser exposes listed programs with configured profiles.

For target programs already imported into a staging database, run this example with `psql` as a role authorized to insert profiles. Substitute the internal IDs and inventory versions. The values are examples for testing a practical and a theoretical target, and require editorial review before use in production.

```sql
INSERT INTO analytics.readiness_profile (
    program_id, curriculum_version, revision, window_days, coverage_minimum_percent,
    practice_weight, exams_weight, practical_weight, recall_weight,
    practice_minimum_samples, exams_minimum_samples, practical_minimum_samples, recall_minimum_samples
)
VALUES
    ('practical-example', '1.0', 1, 60, 60, 20, 0, 70, 10, 12, 0, 6, 10),
    ('theory-example', '1.0', 1, 45, 70, 30, 60, 0, 10, 20, 3, 0, 15);
```

To revise a policy, insert a higher revision for the same program and curriculum. To withdraw it, insert a higher revision with `enabled=false` and the policy's existing settings. The chooser then leaves that target unavailable until an enabled higher revision is inserted.

Open **Examination readiness** from **Performance**. The web harness provisions a synthetic profile in its disposable database and exercises the page before and after evidence exists. The fixture shows the profile columns and deliberately low thresholds used for that isolated check. [Readiness architecture](../../docs/architecture/examination-readiness.md), [Browser fixture](readiness-fixture.sql)

Run `VERIFY_STRICT_ITEM_HISTORY=1 infrastructure/web/verify.sh` to retain the synthetic question-assignment fixture for the Chromium run. It compares the two groups in both locales, checks that a second membership receives its own empty evidence, and exercises the narrow layout. [Question assignment history](../../docs/architecture/examination-readiness.md#question-assignment-history)

## Daily study plan

Apply migrations `0036_study_plan.sql` through `0044_prerequisite_study_order.sql` and `0085_study_activity_completion.sql`. Grant the web login `USAGE` on schema `study_planner` and `EXECUTE` on the following functions.

- `study_planner.read_daily_plan(text,text)`
- `study_planner.save_daily_plan(text,uuid,text,integer,text,integer,uuid,integer,integer,text)`
- `study_planner.read_daily_batch(text,uuid)`
- `study_planner.authorize_daily_review(text,uuid,uuid,integer)`
- `study_planner.read_calendar(text)`
- `study_planner.save_calendar(text,text,integer[],integer)`
- `study_planner.save_calendar_plan(text,uuid,text,integer,text,integer,uuid,integer,integer,text,integer)`
- `study_planner.complete_activity(text,uuid,uuid)`

Open `/{locale}/study-plan` from the catalog or dashboard. Select a program and exact curriculum, choose the daily time budget, and optionally record a target date. Open `/{locale}/study-plan/calendar` to set the time zone and weekday minutes. Use a zone with an exact name in the PostgreSQL deployment's time zone data. Enter zero to mark a rest day. Generate today's plan and open its planned review batch. The regular FSRS memory permissions also apply to the planned route. [Study plan architecture](../../docs/architecture/study-plan.md)

Open a generated plan again after graded practice or a completed laboratory to see the current recommendation. A comparable full-credit result can retire the earlier miss. The new recommendation uses the original plan and review batch. The browser harness verifies that the learner can complete a card before the grade and resume the same batch afterward.

After saving a program and curriculum, the page shows up to seven future dates with published lesson links and projected review counts. The optional target date limits the range. A saved weekly calendar supplies the time zone and each day's minutes. Learners who use the legacy plan see UTC dates with the saved daily minutes. Remaining review backlog represents the current known due dates that could not fit within the displayed range.

Select **Mark as studied** on today's activity to record it. The plan keeps the completed lesson and the next days start with the following one. The harness checks a forged form token, an anonymous request, another learner, and a retry from a tab opened before completion. [Activity completion](../../docs/architecture/study-plan.md#activity-completion)

Approved curriculum prerequisites participate in the activity ranking. Editors can submit and approve exact revisions with the Rust CLI. The verification script exercises those commands under separate scopes and also checks the effect of an approved chain on a synthetic statistics curriculum. [Curriculum prerequisites](../../docs/architecture/curriculum-prerequisites.md)

## Contextual note acceptance

An authenticated learner can open **Personal note** from an approved lesson edition. The note's identity includes the tenant, learner and immutable edition. A normal HTML form submits a session- and edition-bound CSRF value and the last observed revision. A successful save redirects to the note. PostgreSQL archives the old body and advances the revision in the same transaction. An identical retry preserves the existing revision. A conflicting save returns HTTP 409 with the current database text and the submitted draft, allowing the learner to merge and resubmit.

The editor displays the latest twenty historical revisions. Choosing a revision copies its text into the editor. Saving creates a new revision. While typing, the WASM client also keeps a draft in the current tab's session storage when available. After a reload, the learner can compare, recover or discard that draft. The session storage key is scoped to the authenticated session and edition. Closing the tab can remove this temporary copy. Committed revisions are durable in PostgreSQL.

The browser test exercises two tabs and two authenticated users on one edition. It verifies save and reload, conflicting submissions, historical restoration, typing during disconnection, recovery after reconnect and refresh, a forged form token and an anonymous request. The database assertion checks the number of archived revisions. The existing unanchored notes remain readable through the notes API.

## Personal knowledge map

The map opens from the learner catalog or a saved contextual note. Its native forms create and remove owner-scoped relationships between notes, including notes whose approved editions have different languages. The focused page shows links from this note and backlinks to it. The SQL boundary verifies both endpoints before consulting the private Apache AGE projection. Apply migrations 0056 and 0057 and use the grants in the web harness. [Graph contract and operations](../../docs/architecture/personal-note-graph.md)

## Lesson drafts from cited generation

Apply migration 0062 and grant `content.lesson_generation_provenance(text,uuid,uuid)` to the web role for Studio previews and editorial reviews. Enable the two scoped intake functions for the Library workflow using the deployment grants. The generation drill exercises the full authoring and reviewer journey with a local approved model. [Generated lesson grants and verification](../../docs/architecture/generated-lessons.md#deployment-and-verification)

## Authorized search API

An authenticated client can make a read-only `POST /api/search` with an application/json body.

```json
{"query":"verify a binary","locale":"en-US","limit":10}
```

Optional `program` and `curriculum` fields select the exact program ID and curriculum version. Locales are `en-US` or `pt-BR`. Queries accept up to 2,000 characters after trimming. The default and maximum result limit is 20.

The response has channel availability and ordered hits. Each hit includes its kind, source UUID, revision, title, plain-text excerpt, and application link. The request searches current published lessons and the authenticated owner's current notes anchored to approved editions. The route reads scoped PostgreSQL records and returns `Cache-Control: private, no-store` on success. The graph and semantic channels are disabled by default. [Retrieval decision](../../docs/adr/0004-authorized-retrieval.md)

A lesson found through the graph channel includes `graph_path`. It records the approved anchor edition and ordered curriculum objectives, with the approved release revision and digest for prerequisite paths. The channel traverses up to three relations. Apply migration 0047 and grant the web role execute permission on `retrieval.related_edition_paths(uuid[],text,integer)` before enabling graph search in the updated server. [Graph path contract and verification](../retrieval/README.md#prerequisite-projection-and-search)

Create a durable retrieval evidence set through the explicit JSON endpoint and request its bounded context through the authenticated context route. Apply migration 0049 and install its scoped function grants. The verification harness checks capture, private access, context citations, revalidation and deletion. [Retrieval evidence API and grants](../../docs/architecture/retrieval-evidence.md)

## Knowledge library

Open **Knowledge library** from the catalog with a learner session. The native search form returns exact matching passages and saves private source references for review. The saved-source URL carries an opaque evidence ID. The passage API selects and validates quotes against the same authorized context. Both the library and the API are restricted during strict examinations. The library uses the configured search channels and the existing migration 0049 grants. [Library and passage contract](../../docs/architecture/retrieval-evidence.md#extractive-passages-and-the-learner-library)

## Optional search channels

With `RETRIEVAL_GRAPH_ENABLED=true`, the API also ranks related lessons that share a seed's curriculum objective. Grant the web login execute permission on `retrieval.related_editions(uuid[],text,integer)`. The projection contains public approved edition and objective identifiers. Current publication is checked before returning results. Each hit lists its matching channels in `matched_via`.

The local `VERIFY_RETRIEVAL_GRAPH=1 infrastructure/web/verify.sh` drill loads the pinned PostgreSQL/AGE image, checks a scheduled refresh under restricted privileges and verifies an API result obtained through a private note's approved edition anchor. The semantic drill runs the real embedding worker and verifies ranking, locale filters and learner isolation through the search API. [Retrieval verification and configuration](../retrieval/README.md)

## Fixture screens

Some screens need infrastructure before a browser can reach them, such as a Kubernetes mock exam with its kind clusters. For visual review, `cargo run -p learning-web --features ssr --example fixture_screens -- DIR` renders them from fixture data to static HTML. Copy `apps/web/style.css` to `DIR/style.css`, serve `DIR` over loopback HTTP and open or screenshot the pages. The drills can also capture the screens they reach: set `TEST_SCREENS_DIR` when running `verify.sh`.
