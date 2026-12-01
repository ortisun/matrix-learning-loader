# ADR 0007 — Authorize agent tool execution through the workflow lease

Accepted for the grounded generation workflow.

The generation worker needs reviewed public passages to draft a response. The learner grants consent for a specific question and evidence set. A job claim pins the request, approved model, exact current source projection and study permit.

The Rust registry defines each approved tool and its typed contract. PostgreSQL enforces the resource binding. The claim commits a metadata authorization associated with one attempt, and a later statement rechecks authority before reading excerpts. The database refuses excerpt retrieval inside the transaction that made the claim. This preserves a record of authorization even if the worker aborts its subsequent read. The execution timestamp records a successful read committed by the worker. A successful completion requires the current attempt's execution timestamp and live study permit.

The previous compound claim returned excerpts with the job. That design kept the transaction count low but combined queue acquisition and content disclosure. The separate read adds a database round trip and revalidates the pinned projection. It keeps the worker grant focused on one operation and makes retry and withdrawal enforceable at content access. A generic tool server, user-provided queries and model-selected lease identifiers would add exposure without serving the current workflow.

Deletion follows the parent job and evidence. The metadata record keeps no lease bearer, question, excerpt or provider response. Historical completed requests remain readable under the existing evidence policy. Roll out the worker and migration together. [Tool contract](../architecture/agent-tools.md) · [PostgreSQL transaction identity](https://www.postgresql.org/docs/17/functions-info.html#FUNCTIONS-PG-SNAPSHOT)
