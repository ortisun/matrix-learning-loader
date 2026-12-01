# Foundation design

Status: proposed design for the first learner journey. The repository started empty.

## C4 context and containers

```mermaid
flowchart LR
    Learner --> Web[Leptos SSR and WASM workspace]
    Editor[Curriculum editor] --> Web
    Web --> API[Axum modular monolith]
    Web --> Editors[Separate origins for drawing editors]
    API --> IdP[OIDC identity provider]
    API --> PG[(PostgreSQL)]
    Worker[Rust workflow workers] --> PG
    Worker --> Sources[Official publishers]
    Worker --> Models[Consented model providers]
    Gateway[Terminal gateway] --> Sandbox[Per-session execution environment]
    Web --> Gateway
    Worker --> Broker[Scoped lab provisioner]
    Broker --> Sandbox
```

The API binds identity, tenant and active exam policy to each command. The gateway exchanges a short-lived session capability for one sandbox connection. The grader reads external state through a scoped provider and records rubric evidence. The learner never receives the grader's credentials.

## Dependency graph

Arrows below mean “depends on”. Contexts can initially live in one crate. Extract workers at privilege or workload boundaries.

```mermaid
flowchart TD
    UI[Web, CLI and MCP adapters] --> UseCases[Application use cases]
    UseCases --> Policy[Identity and exam authorization]
    UseCases --> Domain[Catalog, workspace, learning and assessment domains]
    UseCases --> Ports[Repository, scheduler, grader and execution traits]
    Adapters[SQLx, FSRS and execution providers] --> Ports
    Bootstrap[Composition root] --> Adapters
    Bootstrap --> UseCases
    CKS[Versioned CKS package] --> Contract[Universal package contract]
    Domain --> Contract
```

## Ownership and consistency

| Owner | Canonical records | Consumers |
|---|---|---|
| Catalog, curriculum and sources | Immutable program releases, source snapshots, objective IDs, reviewed coverage links and prerequisite sets | Content Studio, library, exam blueprint compiler and study planner |
| Workspace | Tenant-owned documents, native editor payloads, revision parents, anchored annotations, personal note links, chunked artifacts | Editor adapters, personal knowledge map, export and retrieval |
| Simulation and assessment | Exact scenario qualification and release state, leased runtime, attempt, submission key, rubric version, observed state and criterion scores | Content studio, examination, error notebook and analytics |
| Examination | Released ordered recipes, objective scoring thresholds, owned theoretical snapshots and immutable raw grading evidence. Practical blueprints pin the scenario and link the learner to one simulation attempt. | Timed practice, deadline worker, result review and learner evidence |
| Learning and memory | Competency evidence by modality, immutable review event and versioned scheduler state | Planner, readiness and learner dashboard |
| Analytics | Read projections from recorded assessment, simulation and memory evidence, including UTC daily history and observed objective results by modality. Configuration for examination readiness. | Learner dashboard, study planner and readiness calculation |
| Study planner | Learner preferences, versioned daily plans and exact review assignments | Planned review workspace |
| Agents | Authorized tool intent, budget, checkpoint and approval bound to immutable arguments. PostgreSQL owns tool authorization and execution receipts. | Workflow worker, audit and evaluation |
| Agent memory | Learner-confirmed episodes tied to an exact membership, cited receipt and retention deadline. Retrieval owns the source verification rule. | Library memory and scoped export |
| Telemetry | Validated, replay-safe OpenTelemetry histogram windows for HTTP, worker execution and terminal phases, plus aggregate queue observations. Worker domains retain ownership of execution outcomes, queues and lease rules. | Operational reports |

A submission transaction records a unique submission ID, evaluation request and outbox event. Workers acquire short leases, release the transaction, then perform external work. Commit the result only while holding the current lease token. Enforce a unique evidence key per attempt, rubric and criterion. A retried result must never double-count a learner's performance.

Store official relationships as versioned edges with provenance. Derive AGE projections using stable entity IDs and replayable events. Enforce tenant scope before graph expansion and again when resolving returned IDs. Partition embedding searches by compatible model revision, modality, dimensions and distance metric. Fuse authorized lexical, vector and graph candidates and record their source revisions. Purge derived records on deletion.

## First learner journey

Select the published program and topic in English or Brazilian Portuguese. Read a reviewed lesson with a diagram and official references. Save a note and both native drawing formats. Create a card and record an FSRS review. Open a scoped terminal in a fresh lab, submit an attempt and inspect criterion-level feedback. Review the mistake, practical evidence and next study activity. Reconnect from a clean browser after restarting the application. Acceptance requires recovery of each committed artifact and the same recommendation inputs from PostgreSQL.
