# Importing curricula and draft content

## Register a learning program

Sign in with an account that has catalog management access. Open **Manage programs** from the web catalog, enter a course name and stable program ID, and select **Create draft**. The ID must match the curriculum and lesson files. It accepts 3–64 characters, using lowercase ASCII letters, digits and single hyphens between words. Programs start unlisted so the author and reviewer can prepare their content before release.

An operator can also create the catalog record with a database migration or a privileged connection.

```sql
INSERT INTO catalog.program (program_id, name)
VALUES ('linux-foundations', 'Linux Foundations');
```

After a reviewer approves a lesson, open **Catalog visibility** in the program's studio to publish or withdraw the program. Enter a reason for the visibility change. An operator can also manage listing through a privileged database connection. To include assessment items, follow the [practice authoring and review workflow](../architecture/theoretical-assessment.md).

```sql
UPDATE catalog.program SET listed = true WHERE program_id = 'linux-foundations';
```

The learner interface shows listed programs and their approved content. [Catalog administration setup](../../infrastructure/web/README.md#catalog-administration)

## Author a curriculum and lesson drafts in the browser

Open a program from **Manage programs**. Create a curriculum version and add one row per objective. Use the same domain identifier to group related objectives. Each objective needs a unique identifier and a competency statement. Saving the same program and version with identical content reopens the existing record. Changed content requires a new version.

Choose **New lesson** alongside a saved curriculum version. Select the objective, set the lesson identifier, revision and language, and enter the title, plain text and one HTTPS reference per line. Separate paragraphs with a blank line. Enclose source or configuration examples in lines with three backticks. The opening line may include a language name such as `yaml`. The preview, review screen and learner view preserve example indentation. Save the draft to open its private preview. Open the existing edition to start a new revision. Each saved edition has its own stable URL, and a previous edition remains available to authorized editors.

For a short procedure, use a `flow` fence. Write the figure caption first, followed by two to eight steps, one per line. Separate each step title and description with `|`. Both fields are plain text. The preview, review screen and lesson render the result as a captioned, ordered sequence. A malformed flow is readable as a code example. Use the same order in each translation. [Bilingual example](../../content/programs/cncf/cks/README.md#draft-coverage-by-objective)

````text
```flow
Verify a downloaded artifact
Identify the release | Match the version and platform to the release record.
Compare the digest | Proceed when the candidate matches the trusted digest.
```
````

Catalog managers can enter up to 32 objectives per browser curriculum form. Use the CLI for larger inventories and files that include source provenance or curriculum weights. Browser-authored learning objectives are editorial drafts and carry no official-source verification until reviewed. Program listings and lesson approvals follow the separate release workflow.

## Author and review questions in the browser

Open **Question bank** in the course studio and choose **New question** for the intended curriculum version. Select an objective and language, enter the prompt and answer options, and record the correct option, feedback and HTTPS references. Save the question as a draft. Use the private preview to inspect the exact material or start a new revision.

A reviewer opens **Review questions** from **Editorial review**. They inspect the question, verify the answer and references, and enter an approval rationale. Learners can start the latest approved revision from an approved lesson with the same objective, curriculum version and language in a listed program. [Question studio architecture](../architecture/theoretical-assessment.md#question-studio)

## Import a curriculum or lesson from files

The catalog-check Rust binary accepts a coverage file for validation. Add --import to install a validated inventory in PostgreSQL for a registered program. Choose --lesson to import a lesson draft. Set DATABASE_URL to a limited authoring login and apply migrations first. The discovery harness provides a reproducible local database, role grants and integration tests.

```sh
cargo run --locked -p catalog-check -- --import content/programs/cncf/cks/coverage.json
cargo run --locked -p catalog-check -- --lesson content/programs/cncf/cks/lessons/rbac.en-US.json
cargo run --locked -p catalog-check -- --lesson content/programs/cncf/cks/lessons/rbac.pt-BR.json
```

To import every lesson in a package, run `catalog-check --lesson-dir content/programs/cncf/cks/lessons` as the author. It reads JSON files in filename order and validates each lesson and its figures in the same way as `--lesson`. Each draft commits separately. Fix the first failing file and rerun the command to resume.

A reviewer can approve one edition with `catalog-check --approve "$edition" "$rationale"`. For a batch, put the reviewed edition UUIDs in a file, one per line, then run `catalog-check --approve-lessons "$rationale" < reviewed-ids.txt` with the reviewer login. All approvals in that batch commit together. An unknown, duplicate or previously approved edition rolls back the batch.

The inventory revision preserves the source URL, source hash, domain weights and objective mappings as JSONB. Each domain may also carry a display title per interface language, `"title": {"en-US": "Cluster Setup", "pt-BR": "Configuração do cluster"}`; it names the module in the learner's course outline. Titles have 1 to 120 characters. Without one, the outline derives a label from the domain ID. Domains appear in inventory order and lessons in the order of their objectives, so list domains and objectives in the order learners should study them. Learner-facing roles have no inventory or draft table grants. The program listing is separately controlled. A canonical inventory can be imported concurrently and repeatedly. Changing any field under the same program and revision fails. Use a new version when the source changes.

After applying migration `0023_content_authoring.sql`, grant the existing authoring database login execute permission on `curriculum.store_inventory(text,text,jsonb)` and `content.store_lesson_draft(text,text,text,text,integer,text,text,text,text[])`. The functions use that login's existing table permissions. The browser uses separate functions that verify the exact authenticated session.

A draft identifies its program, curriculum version, objective, stable lesson ID, positive revision and locale. Its title, body and HTTPS references are required. A database trigger checks membership in the named curriculum version. An author login has insert and select access on drafts. It cannot change a stored revision or write approval records. The published view selects the newest explicitly approved revision per lesson and locale in listed programs. Reviewer provisioning is deployment-specific.

The [CKS package inventory](../../content/programs/cncf/cks/README.md#draft-coverage-by-objective) lists the lessons and practice items awaiting review. Import verifies the authoring contract and curriculum objective reference. Published coverage requires independent editorial approval and release.

## List the questions of each lesson

A lesson shows every approved question of its objective until the package says otherwise. When an objective has more than one lesson, add `lesson-questions.json` to the package:

```json
{
  "promql": ["promql-lookback-gap", "promql-range-in-graph"],
  "promql-2-rates": ["promql-window-too-short"]
}
```

Keys are lesson ids. Values are question ids of the same objective, in the order the lesson shows them. After importing the lessons and the questions, run `catalog-check --lesson-questions PACKAGE_DIR`. It replaces the whole list of that curriculum version. From then on, a lesson of a listed objective shows only its own questions, and a lesson the file leaves out shows none. [Decision](../adr/0035-courses-tracks-and-lesson-questions.md)

Deployment: apply migration 0134, grant the author login `EXECUTE` on `assessment.store_lesson_items(text,text,jsonb)` and the web login `SELECT` on `assessment.lesson_prompt`. Migration 0137 replaces that view with one that reads only the objective of the open lesson; the grants stay.

## List the laboratories of each lesson

A laboratory opens from every lesson of its objective until the package says otherwise. When the objective has more than one lesson, add `lesson-labs.json`, with lesson ids as keys and laboratory ids as values:

```json
{
  "self-healing-deployments": ["cka-probes-and-replicas"]
}
```

After importing the lessons and the laboratories, run `catalog-check --lesson-labs PACKAGE_DIR`. It replaces the whole list of that curriculum version. From then on, a listed laboratory opens only from the lessons that name it, and one the file leaves out keeps following its objective.

Deployment: apply migration 0139 and grant the author login `EXECUTE` on `simulation.store_lesson_labs(text,text,jsonb)`.

## Set the reading order of the lessons

The inventory follows the exam outline, and an outline is rarely a good order to study in. `lesson-order.json` holds the reading order of the whole course, a list of lesson ids:

```json
["renda-fixa", "taxas-equivalentes", "duration-cupom"]
```

List every lesson of the course. Lessons stay grouped by module: a module takes the place of its first listed lesson, and inside it the lessons follow the list. What the file leaves out comes last, in the order of the inventory and then by id. A package whose outline and ids already sort in reading order (`promql`, `promql-2-rates`) needs no file. After importing the lessons, run `catalog-check --lesson-order PACKAGE_DIR`, which replaces the order of that curriculum version. The course page, the lesson outline, the figure numbers, the next lesson of a course and the knowledge map all follow it.

Deployment: apply migrations 0135 and 0138 and grant the author login `EXECUTE` on `content.store_lesson_order(text,text,jsonb)`.

## Retire a lesson that another one replaces

Lesson ids are permanent, and an old lesson may hold the notes and highlights of learners, so a replaced lesson is not deleted. List it in `retired-lessons.json`, with the lesson that takes its place:

```json
{ "caso-deployment-1": "rolling-updates-with-deployments" }
```

Then run `catalog-check --retired-lessons PACKAGE_DIR`, which replaces the whole list of that curriculum version. The course, search and the study plan stop offering the old lesson. Its page keeps opening for whoever has the link. The command refuses a replacement that is not approved in every locale of the old lesson, or that is retired itself. Take the old lesson out of `lesson-order.json` and `lesson-questions.json` in the same change.

Deployment: apply migration 0136 and grant the author login `EXECUTE` on `content.store_retired_lessons(text,text,jsonb)`.

## Import and approve a flashcard deck

A curated deck (`flashcards/<deck>.<locale>.json`, see [ADR 0016](../adr/0016-curated-flashcard-decks.md) and the Kubernetes authoring guide for the format) holds 1 to 60 cards for one objective. Import the draft with the authoring login and approve the exact file with the reviewer login:

```sh
cargo run --locked -p catalog-check -- --deck content/programs/cncf/cka/flashcards/dns-coredns.en-US.json
cargo run --locked -p catalog-check -- --approve-deck content/programs/cncf/cka/flashcards/dns-coredns.en-US.json "Reviewed against the cited sources"
```

`catalog-check` validates IDs, lengths and HTTPS references before storing the draft. Replaying the same file is accepted; different cards under the same revision conflict. Approval fails when the file differs from the stored draft. The newest approved revision of each deck in a listed program appears on the lessons of its objective and language, where a learner adds it to their reviews. The local development environment imports and approves every deck under a package's `flashcards/` directory.

Deployment: apply migration 0101. Grant the authoring login `SELECT, INSERT` on `content.deck_version` and `EXECUTE` on `content.store_deck_draft(text,text,text,text,integer,text,text,jsonb)`; the reviewer login `SELECT` on `content.deck_version` and `INSERT (program_id,curriculum_version,deck_id,locale,revision,rationale)` on `content.deck_approval`; and the web login `EXECUTE` on `memory.lesson_decks(text,uuid)` and `memory.adopt_deck(text,uuid,text)`.

## Import an examination blueprint

Import the curriculum and the exact referenced question editions first. A `timed-exam-blueprint/1` document supplies a new UUID, program, curriculum version, locale, title, duration in seconds and an ordered array of one to fifty question references. Each reference identifies an objective, item and revision within the selected curriculum and language. Specify `objective_minimum_bps` for a 0–100 objective scale with a qualification threshold, or omit it for raw practice credit. [Timed examination scoring](../architecture/timed-examination.md#finalization-and-scoring)

```sh
cargo run --locked -p catalog-check -- --blueprint content/programs/aws/cloud-practitioner/blueprints/en-US.json
```

Apply migration 0065 and grant the author login `USAGE` on `examination` and `EXECUTE` on `examination.store_blueprint_draft(uuid,text,text,text,text,integer,smallint,jsonb)`. The command only creates an unavailable draft or reopens an identical recipe. Use a fresh UUID for a changed recipe. The runtime validates each question against its independent approval before creating an attempt. After the independent question review, an operator reviews the recipe and sets `examination.blueprint.available` for the exact UUID. The catalog listing remains a separate decision. Release freezes the recipe and threshold.

## Import a laboratory scenario package

Register the program and import its curriculum first. Use the catalog program's public UUID, a current catalog manager session in `MATRIX_SESSION_TOKEN` and a limited database login in `DATABASE_URL`.

```sh
cargo run --locked -p catalog-check -- --scenario-package "$PROGRAM_UUID" \
  content/programs/cncf/cks/scenario-package.json
```

The version 1 manifest names one curriculum version and up to 128 scenario files with their durations in seconds. Paths resolve relative to the manifest and must remain inside the package directory. The manifest and each scenario file have a 64 KiB limit. The artifact-integrity parser and source-reference checks are shared with browser authoring. Each scenario's objective must exist in the selected version of the target program. [CKS manifest](../../content/programs/cncf/cks/scenario-package.json)

Apply the scenario studio and qualification migrations through `0079_scenario_qualification_queue.sql`. The database login requires `USAGE` on `simulation` and `EXECUTE` on `simulation.author_store_scenario(text,uuid,uuid,text,text,integer,jsonb)`. PostgreSQL resolves the importing manager from the session independently of the login. The transaction stores all scenarios and queues their execution tests together. A rejected entry rolls back the package.

The target program, curriculum version, objective, scenario code and document revision determine the scenario UUID. An exact import by the original manager reuses the stored records and existing jobs. Change the document revision when the recipe or time limit changes. An independent reviewer can approve each validated revision through **Editorial review**. A listed program and an approved lesson for the objective are required for learner visibility. [Scenario studio](../architecture/scenario-studio.md) · [Qualification runbook](../../infrastructure/labs/README.md#qualify-a-scenario-revision)

## Adopt a legacy laboratory scenario

Use the existing program and scenario UUIDs, curriculum version, current duration and the exact artifact-integrity recipe. The command uses the current catalog manager session and an adoption login with `USAGE` on `simulation` and `EXECUTE` on `simulation.adopt_legacy_scenario(text,uuid,uuid,text,integer,jsonb)`. Apply migration `0080_legacy_scenario_adoption.sql` first. The login needs no direct access to scenario tables.

```sh
cargo run --locked -p catalog-check -- --scenario-adopt "$PROGRAM_UUID" \
  "$CURRICULUM_VERSION" "$SCENARIO_UUID" "$TTL_SECONDS" "$SCENARIO_FILE"
```

A successful adoption suspends new attempts while the exact stored revision goes through Docker qualification and independent editorial review. The original UUID, recipe, duration and existing attempt snapshots remain available. The author event records the manager and the previous availability. An exact replay by that manager preserves the current approval and queue state. A changed recipe or duration, or an existing author record from another route, prevents adoption.

## Review and release

Open **Editorial review** with an authorized reviewer account. Choose a pending lesson revision and inspect its objective, text and references. After technical, pedagogical and license checks, record the reason for approving that revision. The studio lists the approved edition. The catalog manager chooses when to make the program visible.

A reviewer with their own database identity can also inspect an exact `content.lesson` row and record the decision through the CLI.

```sh
cargo run --locked -p catalog-check -- --approve "$EDITION_ID" "$REVIEW_RATIONALE"
```

Grant the reviewer SELECT on content.lesson and column-level INSERT on content.approval for the revision key and rationale. The database supplies the reviewer identity and timestamp. Authors have no approval grant. A repeated approval leaves the first decision intact and reports an error. The program page lists the latest approved revision per lesson, curriculum version and language. An edition URL continues to identify exactly the approved revision a learner read.

## Source monitoring

Register the exact HTTPS retrieval URL, publisher and reviewed SHA-256 digest in sources.reference. pg_cron enqueues due checks hourly. Run the source-monitor binary periodically with a limited database login and SOURCE_HOSTS set to a comma-separated list of permitted publisher hosts. Each invocation claims one due check. It reads up to 16 MiB over TLS with redirects disabled and releases the database transaction before making the request. Configure worker network egress to permitted public publishers in deployment.

An observed digest that differs from the approved digest creates a review record. sources.affected_lesson resolves the affected editions by exact reference URL. Repeated observation of the same change retains one review. Failed checks retry up to five claims, after which an operator can inspect last_error and reset attempts and due_at after remediation. Approved digests and educational text require separate editorial action.

Run the live acceptance drill with the web harness after building source-monitor. It uses an intentionally incorrect baseline for one real Kubernetes reference, checks it twice and verifies that one review maps to the English and Brazilian Portuguese editions of both RBAC revisions.

```sh
cargo build --locked -p source-monitor
VERIFY_LIVE_SOURCES=1 infrastructure/web/verify.sh
```
