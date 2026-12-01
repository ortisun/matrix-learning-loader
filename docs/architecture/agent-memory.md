# Episodic agent memory

On a verified claim in a completed Library draft, choose **Remember this claim**. The preview distinguishes the generated statement from its verified quotation. Choose 7, 30 or 90 days and confirm. Agent Memory retains the selected claim and its provenance for the exact membership. The source receipt, policy and original model boundary remain owned by Retrieval. [ADR 0009](../adr/0009-consented-episodic-agent-memory.md)

The bilingual **Agent memory** page lists current episodes. Selecting a saved episode reopens the same evidence in the Library and suggests an editable question using the public lesson title. The original draft question is absent. The model receives only the independently confirmed question and the existing approved source projection. A returned quotation can be checked at its pinned source revision. [Grounded generation](grounded-generation.md)

The learner can remove an episode or download their current memory as JSON. When a source is unavailable, the list and export provide only its opaque memory ID and retention dates so the learner can still remove it. Expired entries are excluded immediately. Deleting the original evidence or membership removes the attached content. Agent Memory is independent of the FSRS review queue.

## Authorization and lifecycle

Every read, focus, save and forget command checks the learner's exact session, membership and current study policy. Save validates the current quoted source under the owning receipt and passes a source-bound confirmation seal. The browser submits the requested retention and confirmation with the form identity. The write keeps quota enforcement and replay checks transactional. An exact retry preserves the original expiry. Removing or expiring an entry erases its content and retains a record of the request ID until the generation job is deleted. A new confirmation can save the same claim again. The learner can keep up to 24 current entries across memberships, including entries whose source is unavailable.

The owned episode is a snapshot of the claim, quotation, lesson identifiers, revision, language and source digest. Listing checks current publication before returning content. Selecting a memory revalidates its exact receipt and evidence context. Deleting or expiring an episode removes its content from reads and exports. Expiry maintenance purges stored content in bounded batches. The existing strict exam policy applies to browser requests and the database commands.

The native routes are `/{locale}/library/memory`, `/{locale}/library/memory/export`, `/{locale}/library/memory/{id}/forget` and `/{locale}/library/evidence/{evidence}/generations/{receipt}/memory/{ordinal}`. Responses are private and non-cacheable, with no-referrer policy. Export uses an attachment with version 1, `items` and `unavailable` metadata.

## Deployment

Apply migration 0064. Give the web role the scoped functions below along with the existing generation source verifier and study admission permissions. Give a dedicated maintenance role the expiry function.

```sql
GRANT USAGE ON SCHEMA agent_memory TO learning_web, learning_maintenance;
GRANT EXECUTE ON FUNCTION agent_memory.list_claims(text),
    agent_memory.focus_claim(text,uuid,uuid),
    agent_memory.remember_claim(text,uuid,uuid,smallint,uuid,smallint,jsonb),
    agent_memory.forget_claim(text,uuid) TO learning_web;
GRANT EXECUTE ON FUNCTION agent_memory.expire_claims(integer) TO learning_maintenance;
```

Schedule the bounded expiry command with the PostgreSQL maintenance role and its existing cron privileges. [pg_cron scheduling](https://github.com/citusdata/pg_cron#managing-and-creating-jobs)

```sql
SELECT cron.schedule('agent-memory-expiry','* * * * *',
    'SELECT agent_memory.expire_claims(64)');
```

Run the generation drill with `VERIFY_AGENT_MEMORY=1` and the pinned local model. The PostgreSQL recovery drill compares the exact restored episode and exercises the effect of deleting its parent job. As with other private records, backup retention governs historical copies. After a point-in-time restore, reconcile deletion requests recorded after the restore point before reopening learner access. [Generation drill](../../infrastructure/retrieval/verify-generation.sh) · [Application recovery](../../infrastructure/postgres/verify-app.sh)

The initial workflow covers explicitly retained episodes from cited Library claims. Semantic recall, multi-agent workflow memory, cross-topic consolidation and broader learner-data export remain open.
