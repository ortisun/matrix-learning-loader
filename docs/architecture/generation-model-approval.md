# Grounded generation model approval

Retrieval owns consented generation and the registry used by its job queue. Configure a learner-facing registry ID only after a release reviewer evaluates the exact model against an approved corpus of educational examples. PostgreSQL stores the approver's recorded identity, approval time, model tag, manifest digest, prompt policy and fingerprints of the dataset, capture, rendered prompts and scored report. The independently reviewed artifact stays available for audit. [Evaluation procedure](generation-evaluation.md)

## Prepare and record a decision

Use `generation-eval score` with the archived dataset, capture and reviewer decisions to assess the results. Use `approval-evidence` on the same inputs to produce the fields for the registry. It requires a digest-bound reviewer manifest. Every expected decision must match, all expected facts must be covered, and every generated claim must be supported. Include at least one expected fact. If the run fails any of these checks, the command exits without producing approval evidence. The reviewer can leave the assessments array empty when the automatic rubric classifies every claim. Archive the scored report and the exact files used to produce it.

```sh
target/debug/generation-eval score DATASET CAPTURE REVIEWS > scored.json
target/debug/generation-eval approval-evidence DATASET CAPTURE REVIEWS > approval.json
```

Release qualification also requires a representative corpus and independent review of the source material and failure modes. The tool records the declared reviewer. The authorized database operator verifies that identity and the archived files when recording the decision. The small bilingual synthetic pilot showed a factual error caused by an instruction embedded in a source and failed the expected abstention checks. Its capture is maintained as evaluation evidence. [Pilot results](generation-evaluation.md#local-baseline)

Use an administrative database connection with `ON_ERROR_STOP` enabled. Set `approval` to the contents of the evidence JSON and `registry_id` to a new identifier in `psql`. The approval and activation commit together.

```sql
BEGIN;
INSERT INTO retrieval.generation_model_approval(
    approval_id,provider_model,provider_digest,prompt_policy,prompt_sha256,
    dataset_sha256,capture_sha256,report_sha256,reviewer
)
SELECT gen_random_uuid(), evidence->>'provider_model', evidence->>'provider_digest',
       evidence->>'prompt_policy', evidence->>'prompt_sha256', evidence->>'dataset_sha256',
       evidence->>'capture_sha256', evidence->>'report_sha256', evidence->>'reviewer'
FROM (SELECT :'approval'::jsonb AS evidence) supplied
WHERE evidence->>'schema'='grounded-approval-evidence/1'
RETURNING approval_id,provider_model,provider_digest \gset
INSERT INTO retrieval.generation_model(model_id,provider_model,provider_digest,enabled,approval_id)
VALUES (:'registry_id',:'provider_model',:'provider_digest',true,:'approval_id'::uuid);
COMMIT;
```

## Upgrade and retire

Migration 0052 permanently retires every pre-existing registry ID. Jobs created before the migration keep their original ID, so a new approval cannot authorize their inference or publication. Existing completed drafts and history still use their ordinary owner, source and exam checks. The enqueue API rejects fresh requests for a retired ID and retains exact replay of an existing receipt. Use a new ID when deploying an approved model after the upgrade. [Database migration](../../migrations/0052_generation_model_approval.sql)

To retire an enabled ID, update its registry row with `enabled=false`. PostgreSQL permanently reserves the identity and preserves its approval and original pin. The Library reflects the change on its next request. Enqueue, claim and finish use the existing locking checks. After retirement commits, an outstanding claim cannot publish. An inference dispatched before retirement may run until its deadline. Pending requests pass through the existing worker and expiry cleanup.

The application's web login can ask for a boolean availability result. Approval rows, raw registry data and updates stay on the administrative connection. The worker continues to attest the local model tag and digest around inference. When changing the prompt policy or adapter behavior, obtain a fresh reviewed capture and registry ID as part of the deployment. The database binds the approval to the model pin and recorded evidence. Deployment verification must establish that the running binaries use the evaluated prompt policy and adapter configuration.

## Verification

Run `infrastructure/retrieval/verify-generation-approval.sh` against the pinned PostgreSQL image. It upgrades a database with completed, queued and leased requests from migration 0051. It checks exact approval binding, permanent retirement, compatibility with historical receipts, lease fencing and database privileges. The [Library verification](grounded-generation.md#deployment-and-verification) uses synthetic approval metadata in its disposable database to exercise live retirement with a running web process and local model. [PostgreSQL recovery](../../infrastructure/postgres/README.md) compares the restored approval digest and resumes an approved pending request.
