# Reviewed curriculum prerequisites

The curriculum domain owns prerequisite declarations, and the study planner reads approved declarations from PostgreSQL. A set belongs to one program and one **exact curriculum version**, with a positive, immutable revision. Approval records the reviewer, timestamp, material digest, and rationale.

## Declaration and approval contract

A revision replaces the complete set of declarations. An objective's `requires` entries point to its prerequisites. Every endpoint must exist in the selected curriculum version. Validation rejects duplicate objectives or edges, self-dependencies, and cycles across the whole document. The database bounds each document to 512 declared objectives, 4,096 edges, and 1 MiB. Each edge needs an HTTPS source and a nonblank rationale of at most 2,000 characters.

An approved `"requires": []` explicitly declares an empty prerequisite list. An omitted objective has **unknown prerequisites**. Review can cover a subset of the curriculum. Include every declaration that should remain active.

For a listed program, the planner uses the highest approved revision of the exact curriculum version. Replaying an older approval preserves the active revision. The internal projection returns the two objective IDs for each active edge.

The database canonicalizes objective and requirement ordering and hashes the program code, exact version, revision, and canonical document. Use the digest returned by the review command to approve a set.

## Operator access

Each command requires `DATABASE_URL` for its PostgreSQL connection and `MATRIX_SESSION_TOKEN` for an existing, unexpired application session. Provision these as environment variables through the deployment's secret mechanism.

The session's exact `(tenant_id, user_id)` membership needs `identity.platform_catalog_manager` to author, or `identity.platform_content_reviewer` to review and approve. Approval requires a reviewer whose stable user UUID differs from the author's, including across tenant memberships. Each operation checks both the PostgreSQL grant and the application session.

Migration 0043 revokes public access. For preprovisioned, otherwise unprivileged database roles named `prerequisite_author` and `prerequisite_reviewer`, the deployment owner grants only:

```sql
GRANT USAGE ON SCHEMA curriculum
    TO prerequisite_author, prerequisite_reviewer;
GRANT EXECUTE ON FUNCTION
    curriculum.author_store_prerequisites(text,uuid,text,integer,jsonb)
    TO prerequisite_author;
GRANT EXECUTE ON FUNCTION
    curriculum.reviewer_prerequisites(text,uuid,text,integer),
    curriculum.approve_prerequisites(text,uuid,text,integer,text,text)
    TO prerequisite_reviewer;
```

An identity operator separately provisions or revokes exact application memberships. Restrict CLI roles to the function grants shown above. The server uses its existing scoped planner entry points.

## Author and reviewer runbook

Set `PROGRAM_UUID` to an existing program's **public UUID**. The curriculum inventory and all referenced objectives must already exist. This synthetic statistics example assumes version `1.0` with objectives `sort`, `median`, and `interpret`. Use reviewed sources for real material. The `example.test` URLs belong to the synthetic example.

Save the complete proposed set as `statistics-prerequisites.json`:

```json
{
  "curriculum_version": "1.0",
  "revision": 1,
  "objectives": [
    {"objective_id": "sort", "requires": []},
    {
      "objective_id": "median",
      "requires": [{
        "objective_id": "sort",
        "source": "https://example.test/statistics#ordering",
        "rationale": "Order the values before locating the middle position."
      }]
    },
    {
      "objective_id": "interpret",
      "requires": [{
        "objective_id": "median",
        "source": "https://example.test/statistics#median",
        "rationale": "Identify the median before interpreting it in context."
      }]
    }
  ]
}
```

With the author's connection and session configured, store the private draft:

```sh
cargo run --locked -p catalog-check -- \
  --prerequisite-draft "$PROGRAM_UUID" statistics-prerequisites.json
```

In the reviewer's independently configured environment, inspect that exact revision:

```sh
cargo run --locked -p catalog-check -- \
  --review-prerequisites "$PROGRAM_UUID" 1.0 1
```

The JSON response contains `status`, `objectives`, `digest`, `approved`, and `can_approve`. Check the complete chain, source relevance, version, and omitted objectives. When `can_approve` is true and editorial review is complete, set `REVIEW_DIGEST` to the returned lowercase SHA-256 digest and approve it with a specific rationale:

```sh
cargo run --locked -p catalog-check -- \
  --approve-prerequisites "$PROGRAM_UUID" 1.0 1 "$REVIEW_DIGEST" \
  'Reviewed ordering, median calculation, and interpretation dependencies.'
```

Identical author retries return success. Changed material at the same revision conflicts. Approval retries require the same reviewer membership, digest, and normalized rationale. A digest mismatch, changed approval, or attempted new approval below an already approved revision conflicts. For corrections, submit a complete document at a new revision greater than every stored revision, then obtain independent review. To withdraw all edges, approve a new revision with explicit empty declarations.

## Planner behavior and release boundaries

Opening the study plan reads the latest committed approved set directly from PostgreSQL. The same ranking supplies the current activity and future recommendations. The saved plan's FSRS batch, budget, and completed reviews remain intact. [Study plan behavior](study-plan.md)

The sequencing rule requires at least one valid result and full credit in every observed comparable practice or laboratory context for the prerequisite. It selects the latest practice result by objective, item, revision, and locale, and the latest lab result by scenario, fingerprint, and evaluator. The evidence must belong to the same learner, tenant, and curriculum version. A qualifying intermediate result releases the sequence along that path. An independent requirement still applies when its own evidence is outstanding.

Transitive dependency closure includes objectives whose lessons are unavailable, so a published ancestor can still precede a published descendant across that gap. The planner schedules published lessons and uses prerequisites to advise study order.

## Retrieval projection

Apache AGE receives a derived `REQUIRES` edge from each dependent objective to its prerequisite. Both endpoints retain the exact program and curriculum version. Each edge carries the active release's `release_revision` and `material_digest`. The projection selects the highest approved release for a listed program.

Approval and program visibility changes invalidate the graph. The existing maintenance role and `retrieval.refresh_context_if_dirty()` cron job rebuild it, with unchanged function signatures and result fields. `relationship_count` still counts `COVERS` edges, while `objective_count` includes prerequisite-only objectives. [Retrieval operation and grants](../../infrastructure/retrieval/README.md#schedule-graph-refresh)

Search follows directed prerequisite edges from dependent to prerequisite for up to three hops. Every objective must match the exact program and curriculum version. Returned lessons use the requested locale and latest published revision. Traversal includes approved intermediate objectives awaiting a published lesson. Candidates rank by shortest validated distance within the graph channel, with same-objective results first. Every hop must match the active relational edge, release revision, and material digest. A refresh makes paths from the newly approved release available for search. The planner reads the latest approval directly from PostgreSQL.

The search API adds a deterministic `graph_path` per lesson with a graph contribution. It contains `anchor_edition_id`, `program_id`, `curriculum_version`, ordered `objectives`, and `prerequisite_release`. The release contains numeric `revision` and lowercase SHA-256 `material_digest`. For a same-objective path, the array contains one objective and the release is null. Grant the web role execute access to `retrieval.related_edition_paths(uuid[],text,integer)`. The previous `related_editions(uuid[],text,integer)` ABI remains available as a wrapper.

Persisted retrieval provenance, model grounding, general GraphRAG, and editorial review of production CKS dependencies remain pending. PostgreSQL owns the approved declarations.

Implementation and verification resources. [Editorial migration](../../migrations/0043_curriculum_prerequisites.sql) · [Planner migration](../../migrations/0044_prerequisite_study_order.sql) · [Graph projection](../../migrations/0045_prerequisite_graph_projection.sql) · [Validated graph paths](../../migrations/0047_validated_graph_paths.sql) · [CLI adapter](../../apps/catalog-check/src/prerequisites.rs) · [SQL fixture](../../tests/sql/curriculum-prerequisites.sql) · [Web verification](../../infrastructure/web/verify.sh)
