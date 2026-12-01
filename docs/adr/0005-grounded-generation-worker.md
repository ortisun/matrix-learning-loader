# ADR 0005 — Grounded generation through a PostgreSQL job

Accepted for the first local generation adapter.

Local inference can outlast the web server's short study request permit. Running it behind the normal HTTP request would couple model latency to browsing and examination admission. A dedicated Rust worker uses a bounded PostgreSQL lease and the existing examination study permit. PostgreSQL remains authoritative for consent, jobs, model pins, completed answers and citation provenance. The web role can enqueue and read owned jobs. The worker role can claim and finish leases.

The first adapter accepts an explicitly configured loopback Ollama origin. Dispatch includes the consented question and excerpts from reviewed public lessons. It validates structured output against the exact source snapshot sent to the model. Exam policy and source eligibility are checked before dispatch and before publishing a result. Existing study pages and extractive passages use their current routes independently of this worker.

A synchronous HTTP adapter would require longer web permits and model-aware request timeouts. A broker would add an independent durable service and coordination with consent and evidence. Using PostgreSQL requires an expired-lease sweep and workload monitoring, while keeping ownership, examination admission and output publication inside database transactions.
