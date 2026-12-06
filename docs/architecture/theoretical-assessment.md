# Theoretical assessment

The learning domain validates an ordered multiple-choice prompt, stable choice identifiers and a private answer key. The initial evaluator is `single-choice-exact/1`. A valid selection earns either one point or zero. An unknown choice is rejected. The Rust lib keeps grading material out of the serializable prompt contract. [Evaluator](../../crates/learning/src/assessment.rs)

The first learner flow opens practice from a published lesson in the requested locale, starts an attempt pinned to the approved item revision, submits one selection and returns a recorded explanation. The PostgreSQL boundary keeps draft items and answer keys out of learner views. Authenticated attempts and results are scoped to both tenant and learner. Grading locks the owned attempt, evaluates the pinned item in Rust and commits one immutable response. An identical retry reopens that response. A different answer for the completed attempt returns a conflict.

Publication must preserve the source revision, option order and rationale. Attempt results are theoretical evidence. Practical scores and FSRS reviews keep their own evidence and handlers. A learner can retry an item after seeing its explanation, so practice scores establish neither an unseen-item result nor exam readiness.

The acceptance test runs a published item through the browser with keyboard controls. Before submitting, the page source, hydration state and network responses must contain only the public prompt. After submitting, only the owner can read the recorded result. The test also covers draft denial, identical and conflicting retries, and grading an old attempt after publishing a new revision.

## Implementation and local verification

The lesson exposes the practice list at `/{locale}/lessons/{edition}/assessments`. The latest approved item version is available for a new attempt. Identical start retries keep their original version. The server uses the authoritative evaluator and stores its result in `assessment.response`. Learner views scope attempts and results to the authenticated tenant and learner.

## Question studio

Catalog managers can open the program's question bank, choose a curriculum and objective, and enter an ordered single-choice item with two to six options. The author sets the correct option, feedback and HTTPS references in a private form. The browser and CLI use the same Rust evaluator and the same PostgreSQL writer. The shared writer stores the prompt and key atomically. An identical replay preserves the question's edition UUID, and a conflicting revision preserves the existing record.

The reviewer queue uses a separate membership capability. Reviewers inspect the exact prompt, ordered options, key, feedback and references. Approval binds to a digest of the question identity and material and records the reviewer and rationale. A reviewer cannot approve a draft they authored through the browser. The browser authoring and review pages are rendered on the server and use private, non-cacheable responses. The learner interface continues to use the narrower prompt and result views.

Publication requires a listed program, an approved lesson in the matching curriculum, objective and locale, and an approved question revision. New attempts use the latest approved revision. An attempt created before another revision is approved retains its original grading key.

## CLI and verification

Import a draft with the catalog author role and review its exact stored content with the separate reviewer role.

```sh
cargo run --locked -p catalog-check -- --practice path/to/item.json
cargo run --locked -p catalog-check -- --approve-practice path/to/item.json 'Review rationale'
```

The browser harness uses synthetic approved items in both languages and leaves the authored CKS questions in draft. It checks feedback secrecy, concurrent identical and conflicting submissions, and a historical result after a newer version is approved. The application restore drill includes a stored theoretical result and verifies it remains visible to its owner.

## Questions inside lessons

The lesson page reads the approved prompts for its objective and language (at most 20) and shows one at a time, each as a no-script form with the options, a fresh attempt id and a key bound to the session, edition, item, revision and attempt id, the same scope as the practice list. Answering posts to `/{locale}/lessons/{edition}/questions`, which starts the attempt with `assessment.start_attempt` and records the choice in the same transaction, then returns to `?question=<item>#lesson-questions`, so the page opens on that question's feedback; the page ignores a `question` that is not one of its prompts. Grading uses `record_choice`, the same function as the practice page, so both record identical evidence. The page shows the learner's latest result for each prompt revision; answering again creates a new attempt. The answer key never reaches the page before an answer is recorded.
