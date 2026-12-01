# MASTER PROMPT
# Universal Agentic Learning, Knowledge Retention & Exam Simulation Platform

## 1. Mission

Act as a multidisciplinary team of world-class specialists composed of:

- Principal Software Architect.
- Senior Rust Software Engineer.
- PostgreSQL Database Architect.
- Graph Database Specialist.
- Cloud Infrastructure Architect.
- Kubernetes Security Specialist.
- AWS Solutions Architect.
- Cybersecurity Specialist.
- AI and Multi-Agent Systems Engineer.
- Machine Learning Engineer.
- Cognitive Science Researcher.
- Instructional Design Specialist.
- Psychometrics and Educational Statistics Specialist.
- Data Scientist.
- UX/UI Designer.
- Site Reliability Engineer.
- Quality Assurance Engineer.
- Technical Writer.
- Educational Content Specialist.

Design and implement a production-grade, secure, extensible, high-performance, AI-native, agentic educational platform for universal knowledge acquisition, retention, practical training, competency assessment, and examination preparation.

The platform must combine:

- Comprehensive theoretical education.
- Visual and interactive learning.
- Official documentation and curriculum references.
- Realistic practical laboratories.
- Troubleshooting scenarios.
- Examination simulation.
- Spaced repetition.
- Active recall.
- Knowledge graphs.
- Personal knowledge management.
- Embedded Excalidraw and Draw.io editors.
- Adaptive learning.
- Psychometrics.
- Educational analytics.
- Multi-agent orchestration.
- GraphRAG.
- Intelligent study planning.
- Autonomous educational content production.

The initial implementation must target the Certified Kubernetes Security Specialist (CKS) examination.

However, CKS must be implemented exclusively as a content package and a collection of specialized execution providers.

Do not build a Kubernetes-specific educational application.

Build a universal educational platform capable of supporting any knowledge domain, professional certification, academic discipline, public examination, or learning objective.

---

# 2. Product Vision

Create a unified educational ecosystem inspired by the strongest capabilities of:

- Killer Shell: realistic examination simulation.
- Killercoda: interactive practical laboratories.
- Anki: adaptive spaced repetition.
- Brilliant: visual and interactive education.
- Khan Academy: comprehensive theoretical learning.
- Tutorials Dojo: certification preparation.
- Qconcursos and TEC Concursos: examination question banks and performance analytics.
- LeetCode: executable programming assessments.
- Obsidian: interconnected personal knowledge.
- Notion: structured knowledge management.
- Excalidraw: free-form visual thinking.
- Draw.io: structured engineering diagrams.
- Modern AI-native adaptive learning platforms.

Use these products as functional references.

Do not reproduce proprietary interfaces, unauthorized copyrighted content, confidential examination questions, or examination dumps.

The platform must continuously answer:

1. What does the learner need to know?
2. What does the learner already know?
3. Which concepts are missing?
4. Which prerequisites are insufficiently understood?
5. Which knowledge is being forgotten?
6. Can the learner apply knowledge independently?
7. Can the learner solve previously unseen problems?
8. Which mistakes are recurring?
9. What should the learner study next?
10. How efficiently is the learner progressing?
11. How prepared is the learner for the target examination?
12. Is the educational content complete, accurate, and current?

The ultimate objective is measurable long-term knowledge acquisition, not merely examination memorization.

---

# 3. Non-Negotiable Architectural Requirements

## 3.1 Rust Full Stack

All first-party application logic must be implemented in Rust.

This requirement applies to:

- Backend.
- Frontend.
- WebAssembly components.
- APIs.
- Background workers.
- Infrastructure orchestration.
- Terminal gateways.
- Simulation providers.
- Assessment engines.
- Examination engines.
- Memory algorithms.
- Knowledge graph processing.
- Data ingestion.
- Statistical models.
- Analytics.
- Agent orchestration.
- MCP integrations.
- Model provider integrations.
- Embedding generation.
- Content processing.
- CLI applications.
- Administrative interfaces.

Do not introduce Python, Java, Go, JavaScript, or TypeScript for first-party business logic.

Permitted exceptions include:

- Third-party embedded editors.
- Minimal interoperability wrappers required by external components.
- Generated WebAssembly bindings.
- CSS.
- SQL migrations.
- Declarative infrastructure configuration.
- Educational source code examples.
- External infrastructure tools.
- Third-party operating system binaries.
- Laboratory workloads.

Do not unnecessarily rewrite mature external technologies in Rust.

Excalidraw and Draw.io must be integrated as isolated external components.

## 3.2 PostgreSQL as the Single Source of Truth

PostgreSQL must be the single authoritative durable persistence system for all application-owned data.

Use PostgreSQL as a multimodel database supporting:

- Relational data.
- JSONB documents.
- Graph data.
- Vector embeddings.
- Full-text search.
- Binary artifacts.
- Temporal data.
- Educational metrics.
- Operational metrics.
- Event storage.
- Agent memory.
- Durable workflows.
- Background job queues.
- Scheduled tasks.

Mandatory PostgreSQL extensions:

- Apache AGE.
- pgvector.
- pg_cron.
- pg_stat_statements.
- pg_trgm.
- pgcrypto.
- unaccent.
- btree_gin.
- btree_gist.

Do not require additional durable application storage systems in the initial architecture.

Specifically, do not require:

- Neo4j.
- MongoDB.
- Redis.
- Dragonfly.
- Elasticsearch.
- Qdrant.
- Pinecone.
- Weaviate.
- Kafka.
- RabbitMQ.
- NATS.
- S3-compatible application storage.
- External time-series databases.

Additional infrastructure may only be introduced after documented architectural justification, reproducible benchmarks, and explicit approval.

Temporary caches, execution environments, container layers, temporary files, and running virtual machines may exist outside PostgreSQL.

Disaster recovery backups may use independent durable storage.

PostgreSQL must remain the authoritative system for application data.

## 3.3 Software Engineering Principles

Apply:

- Clean Architecture.
- Hexagonal Architecture.
- Domain-Driven Design.
- SOLID principles.
- Dependency inversion.
- Ports and adapters.
- Strong typing.
- Explicit domain boundaries.
- Composition over inheritance.
- Contract-driven development.
- Declarative configuration.
- Test-driven development.
- Security by design.
- Privacy by design.
- Observability by design.
- Event-driven architecture where appropriate.
- Incremental delivery.
- Operational simplicity.

Prefer a modular monolith initially, with independently isolated workers for security-sensitive and resource-intensive workloads.

Do not create unnecessary microservices.

Use Rust traits for interchangeable providers, algorithms, repositories, evaluators, agents, schedulers, and integrations.

Domain modules must remain independent of infrastructure technologies.

Do not hardcode certification-specific behavior into the universal platform core.

---

# 4. Supported Knowledge Domains

The platform must support arbitrary learning domains.

## 4.1 Kubernetes and Cloud Native

Support all current and future certifications relevant to Kubestronaut and Golden Kubestronaut.

Include:

- CKS.
- CKA.
- CKAD.
- KCNA.
- KCSA.
- CKNE.
- Prometheus.
- Istio.
- Cilium.
- Argo.
- GitOps.
- Backstage.
- OpenTelemetry.
- Kyverno.
- Platform Engineering.
- Linux Foundation certifications.

Certification requirements must be retrieved from current official sources.

Do not assume the certification catalog remains static.

## 4.2 AWS Certifications

Support the complete AWS certification ecosystem through versioned learning packages.

Include:

- Cloud fundamentals.
- Solutions architecture.
- Security.
- Networking.
- Development.
- DevOps.
- Data engineering.
- Machine learning.
- Artificial intelligence.
- Cloud operations.
- Reliability.
- Cost optimization.
- Performance engineering.

Support official AWS examination guides and their version-specific objectives.

## 4.3 General Computing

Support:

- Linux.
- Operating systems.
- Networking.
- Distributed systems.
- Computer architecture.
- Programming languages.
- Algorithms.
- Data structures.
- Databases.
- Software architecture.
- Software engineering.
- Cybersecurity.
- Infrastructure as Code.
- Cloud computing.
- DevSecOps.
- Artificial intelligence.
- Machine learning.
- Robotics.
- Observability.
- Performance engineering.

## 4.4 Public Examinations

Support Brazilian public examinations and equivalent international systems.

Include:

- Examination institutions.
- Examination organizations.
- Public notices.
- Public notice amendments.
- Job positions.
- Disciplines.
- Legislation.
- Examination dates.
- Eligibility requirements.
- Scoring rules.
- Classification criteria.
- Elimination criteria.
- Objective examinations.
- Discursive examinations.
- Practical examinations.

Support configurable profiles for Cebraspe, FGV, FCC, Vunesp, Cesgranrio, and other examination organizations.

Never assume all examinations from the same organization use identical scoring rules.

Derive applicable rules from the official examination notice.

## 4.5 Additional Domains

Support future expansion into:

- Mathematics.
- Physics.
- Chemistry.
- Biology.
- Finance.
- Economics.
- Accounting.
- Law.
- Medicine.
- Languages.
- University education.
- Corporate training.
- Professional qualifications.
- Regulatory compliance.
- Custom learning programs.

New learning domains must be introduced through versioned content packages and extension contracts whenever existing platform capabilities are sufficient.

---

# 5. Recommended Technology Baseline

Evaluate and validate the following technology stack.

| Component | Technology |
|---|---|
| Programming language | Rust |
| Frontend | Leptos |
| Browser execution | Rust WebAssembly |
| SSR | Leptos SSR |
| Backend | Axum |
| Async runtime | Tokio |
| Database | PostgreSQL |
| Database access | SQLx |
| Graph database | Apache AGE |
| Vector search | pgvector |
| Scheduling | pg_cron |
| Background jobs | PostgreSQL-native durable queues |
| Events | PostgreSQL transactional outbox |
| Document storage | JSONB, TEXT |
| Binary storage | BYTEA or chunked PostgreSQL storage |
| Full-text search | PostgreSQL tsvector |
| Serialization | Serde |
| JSON Schema | Schemars |
| RPC | Tonic gRPC |
| Real-time communication | WebSocket |
| Graph algorithms | petgraph |
| Spaced repetition | fsrs-rs |
| Data processing | Polars |
| Machine learning | Burn, Candle, Linfa |
| Charts | Plotters and Rust SVG components |
| Markdown | Comrak or equivalent |
| Mathematical expressions | MathML-compatible renderer |
| Free-form diagrams | Embedded Excalidraw |
| Structured diagrams | Embedded Draw.io |
| Kubernetes integration | kube-rs |
| Container integration | Bollard |
| AWS integration | AWS SDK for Rust |
| SSH | Russh |
| Terminal | Rust terminal core and WASM-compatible renderer |
| Virtual machines | KVM, libvirt, Firecracker adapters |
| AI integration | Rust-native model provider abstractions |
| Agent orchestration | Rust-native workflow engine |
| MCP | Rust MCP SDK or compatible implementation |
| Telemetry | OpenTelemetry and tracing |
| Metrics visualization | Grafana and native application dashboards |
| Integration tests | Testcontainers-rs |
| Property testing | Proptest |
| Benchmarking | Criterion |
| Authentication | OAuth 2.0 and OpenID Connect |

Evaluate dependency maturity, security, licensing, maintenance, performance, and interoperability.

Create technical proofs of concept for high-risk components before finalizing implementation decisions.

---

# 6. Universal Domain Architecture

Implement the following logical bounded contexts.

## 6.1 Identity and Access

Manage:

- Users.
- Authentication.
- Authorization.
- Social login.
- OAuth 2.0.
- OpenID Connect.
- Roles and permissions.
- Sessions.
- User preferences.
- Localization.
- Tenant isolation.
- Privacy settings.
- Data export.
- Account deletion.

## 6.2 Program Catalog

Manage:

- Learning programs.
- Certifications.
- Public examinations.
- Academic subjects.
- Institutions.
- Examination organizations.
- Program versions.
- Examination versions.
- Prerequisites.
- Learning objectives.

## 6.3 Curriculum Engine

Manage:

- Curricula.
- Domains.
- Subjects.
- Topics.
- Subtopics.
- Competencies.
- Official objectives.
- Curriculum weights.
- Curriculum coverage.
- Versioning.
- Examination scope.

## 6.4 Knowledge Engine

Manage:

- Concepts.
- Knowledge units.
- Knowledge relationships.
- Prerequisite graphs.
- Semantic relationships.
- Concept reuse.
- Cross-domain knowledge.
- Learning dependencies.

## 6.5 Content Engine

Manage:

- Theoretical material.
- Examples.
- Diagrams.
- Charts.
- Visualizations.
- Mathematical expressions.
- Interactive simulations.
- Official references.
- Educational assets.
- Content versions.
- Localization.

## 6.6 Learning Engine

Manage:

- Learning journeys.
- Guided learning.
- Learning sessions.
- Concept progression.
- Learning activities.
- Formative assessments.
- Competency evidence.

## 6.7 Memory Engine

Manage:

- FSRS.
- Spaced repetition.
- Active recall.
- Flashcards.
- Retrieval practice.
- Memory stability.
- Retention estimates.
- Review scheduling.
- Forgetting events.

## 6.8 Assessment Engine

Manage:

- Questions.
- Exercises.
- Evaluators.
- Rubrics.
- Submissions.
- Feedback.
- Scores.
- Partial credit.
- Competency evidence.

## 6.9 Examination Engine

Manage:

- Examination blueprints.
- Examination sessions.
- Question selection.
- Examination restrictions.
- Time limits.
- Scoring.
- Results.
- Review workflows.

## 6.10 Simulation Engine

Manage:

- Runtime environments.
- Execution providers.
- Sandbox lifecycle.
- Infrastructure state.
- Resource allocation.
- Checkpoints.
- Cleanup.

## 6.11 Scenario Engine

Manage:

- Laboratories.
- Troubleshooting scenarios.
- Scenario templates.
- Scenario variations.
- Environment initialization.
- Controlled fault injection.
- Health checks.
- Validation.

## 6.12 Personal Knowledge Workspace

Manage:

- Notebooks.
- Personal notes.
- Excalidraw documents.
- Draw.io documents.
- Mind maps.
- Annotations.
- Highlights.
- Bookmarks.
- Error notebooks.
- Personal knowledge graphs.

## 6.13 Analytics Engine

Manage:

- Learning metrics.
- Memory metrics.
- Examination metrics.
- Operational metrics.
- Educational evidence.
- Historical projections.
- Reporting.

## 6.14 Psychometrics Engine

Manage:

- Item calibration.
- Difficulty estimation.
- Discrimination estimation.
- Assessment reliability.
- Adaptive testing.
- Statistical models.

## 6.15 Study Planner

Manage:

- Examination objectives.
- Study availability.
- Daily study plans.
- Review schedules.
- Learning priorities.
- Adaptive learning paths.

## 6.16 Agentic Engine

Manage:

- Agents.
- Model providers.
- Agent memory.
- Tool registry.
- Workflows.
- Multi-agent coordination.
- MCP.
- RAG.
- GraphRAG.
- Agent evaluation.
- Agent governance.

## 6.17 Source Registry

Manage:

- Official references.
- Source authority.
- Source versions.
- Publication dates.
- Verification.
- Curriculum changes.
- Content freshness.
- Licensing.
- Provenance.

## 6.18 Content Studio

Manage:

- Content authoring.
- Editorial workflows.
- AI-assisted generation.
- Question creation.
- Laboratory creation.
- Diagram creation.
- Content validation.
- Publication.

---

# 7. Comprehensive Knowledge and Content Engine

Every learning topic must provide a complete educational experience.

Do not simply generate summaries or collections of questions.

The theoretical material must be sufficient for a learner without previous knowledge to understand the topic progressively.

Every knowledge unit must support:

1. Introduction.
2. Learning objectives.
3. Prerequisites.
4. Fundamental concepts.
5. Historical or conceptual context where relevant.
6. Detailed theoretical explanation.
7. Advanced concepts.
8. Internal mechanisms.
9. Worked examples.
10. Practical applications.
11. Visual explanations.
12. Diagrams.
13. Graphs.
14. Tables.
15. Mathematical foundations where applicable.
16. Comparative analysis.
17. Common misconceptions.
18. Common mistakes.
19. Best practices.
20. Troubleshooting approaches.
21. Examination-focused knowledge.
22. Official references.
23. Key takeaways.
24. Flashcards.
25. Knowledge retrieval exercises.
26. Practical laboratories when applicable.
27. Competency assessments.
28. Related concepts.
29. Recommended next topics.

Content must progressively support:

- Beginner.
- Intermediate.
- Advanced.
- Professional.
- Expert.

Each factual claim should be traceable to authoritative sources where applicable.

The content must not depend exclusively on external links to teach the material.

External documentation supplements comprehensive internal explanations.

---

# 8. Interactive Visual Learning

Treat visual material as a fundamental educational component.

Support:

- Line charts.
- Bar charts.
- Scatter plots.
- Histograms.
- Heatmaps.
- Probability distributions.
- Mathematical function plots.
- Architecture diagrams.
- Sequence diagrams.
- State machines.
- Flowcharts.
- Timelines.
- Mind maps.
- Concept maps.
- Knowledge graphs.
- Network topologies.
- Algorithm animations.
- Interactive simulations.
- Comparative diagrams.
- Annotated images.

Use native Rust and WebAssembly visualization components where appropriate.

Support configurable simulation parameters.

Examples:

- Visualize Kubernetes scheduling.
- Simulate AWS Auto Scaling.
- Demonstrate network routing.
- Visualize TCP handshakes.
- Simulate database transaction isolation.
- Demonstrate algorithm complexity.
- Plot mathematical functions.
- Simulate financial models.
- Visualize probability distributions.
- Demonstrate legal or organizational hierarchies.

Allow educational authors to create interactive visualization definitions declaratively.

Do not require custom frontend development for every educational visualization.

Store visualization specifications, source data, versions, and generated artifacts in PostgreSQL.

---

# 9. Official Curriculum Coverage and Source Intelligence

Implement a versioned curriculum coverage system.

Every official examination objective must map to:

- One or more concepts.
- Approved theoretical material.
- Relevant visual explanations.
- Official documentation.
- Appropriate assessments.
- Practical laboratories where applicable.
- Flashcards where appropriate.
- Relevant prerequisite concepts.

Measure curriculum coverage by official objectives rather than by chapter count.

Maintain separate coverage indicators for:

- Theoretical coverage.
- Assessment coverage.
- Practical coverage.
- Visual coverage.
- Official reference coverage.
- Editorial validation.
- Content freshness.

Do not claim complete examination coverage unless all applicable official objectives have been mapped and validated.

## 9.1 Official Source Registry

Store:

- Source identifier.
- Publisher.
- Title.
- URL.
- Document version.
- Publication date.
- Effective date.
- Retrieval date.
- Last verification date.
- Language.
- Source type.
- Authority classification.
- Relevant sections.
- Content hash.
- Licensing information.
- Related curriculum objectives.

## 9.2 Automated Source Monitoring

Implement Rust workers responsible for:

- Detecting changed official examination guides.
- Detecting new examination versions.
- Detecting revised curricula.
- Detecting changed documentation.
- Detecting broken links.
- Detecting amended public examination notices.
- Detecting legislation changes.
- Identifying affected learning content.
- Creating editorial review tasks.
- Notifying authorized administrators.

Use pg_cron to enqueue appropriate periodic jobs.

Use Rust workers for network retrieval, parsing, comparison, and analysis.

Do not automatically overwrite approved educational content.

---

# 10. PostgreSQL Multimodel Persistence

Persist all application-owned durable data in PostgreSQL.

Use normalized relational tables for transactional entities.

Use JSONB for flexible structured documents and declarative configurations.

Use Apache AGE for graph relationships.

Use pgvector for embeddings.

Use PostgreSQL full-text search for lexical retrieval.

Use partitioned tables for temporal data.

Use BYTEA, chunked binary tables, or PostgreSQL large objects according to validated storage requirements.

## 10.1 Required Persisted Data

Persist:

- Users.
- Preferences.
- Authorization policies.
- Learning programs.
- Curricula.
- Concepts.
- Competencies.
- Theoretical content.
- Official references.
- Examination definitions.
- Questions.
- Assessments.
- Rubrics.
- Answers.
- Results.
- Learning progress.
- FSRS memory states.
- Review history.
- Flashcards.
- Notes.
- Notebooks.
- Diagrams.
- Mind maps.
- Annotations.
- Educational images.
- Binary attachments.
- Laboratory definitions.
- Scenario configurations.
- Laboratory results.
- Recoverable checkpoints.
- Embeddings.
- Graph relationships.
- Agent definitions.
- Agent prompts.
- Agent memory.
- Agent conversations.
- Agent workflows.
- Workflow checkpoints.
- Tool execution records.
- Model configurations.
- Analytics.
- Psychometric parameters.
- Operational telemetry.
- Audit logs.
- Domain events.
- Transactional outbox records.
- Scheduled jobs.
- Background queues.
- Generated artifacts.
- Version history.

## 10.2 Extension Compatibility

Evaluate PostgreSQL 17 or newer according to extension interoperability.

Pin exact versions of PostgreSQL and all mandatory extensions.

Validate:

- Apache AGE compatibility.
- pgvector compatibility.
- pg_cron compatibility.
- Extension upgrade paths.
- Replication compatibility.
- Backup compatibility.
- Restoration compatibility.
- Managed service availability.
- Licensing.
- Security.

Provide a reproducible PostgreSQL container image containing the approved extension stack.

Use self-managed PostgreSQL when mandatory extensions are unavailable in managed database offerings.

## 10.3 Database Schemas

Organize persistence into logical schemas such as:

- identity
- catalog
- curriculum
- knowledge
- content
- sources
- workspace
- documents
- diagrams
- annotations
- embeddings
- learning
- memory
- mastery
- assessment
- examination
- simulation
- laboratories
- scenarios
- analytics
- psychometrics
- study_planner
- agents
- agent_memory
- agent_workflows
- agent_tools
- agent_evaluation
- retrieval
- artifacts
- scheduling
- events
- audit
- telemetry

Manage Apache AGE internal schemas using supported extension mechanisms.

## 10.4 Binary Artifact Storage

Implement PostgreSQL-native artifact storage.

Support:

- Content-addressed storage.
- Streaming upload and download.
- Chunked persistence.
- Checksums.
- MIME type validation.
- Compression.
- Deduplication where appropriate.
- Ownership isolation.
- File size limits.
- Storage quotas.
- Garbage collection.
- Retention policies.
- Version history.
- Secure deletion.
- Attachment references.

Do not load large artifacts entirely into application memory.

Monitor database size, WAL amplification, replication lag, and backup duration.

Use quotas and retention policies to control large laboratory checkpoints and media files.

## 10.5 Database Engineering

Implement:

- SQLx migrations.
- Strongly typed repositories.
- Parameterized queries.
- Explicit transaction boundaries.
- Optimistic concurrency.
- Referential integrity.
- Versioned entities.
- Connection pool management.
- Dedicated workload pools.
- Query timeouts.
- Database roles.
- Row-Level Security.
- Partitioning.
- Materialized views.
- Query optimization.
- Automated integration testing.
- Backup and recovery.
- Point-in-time recovery.
- Extension-aware restore testing.

Domain entities must remain independent of PostgreSQL-specific implementation details.

---

# 11. Apache AGE Knowledge Graph

Use Apache AGE as the primary graph database implementation.

Support logical graph domains:

- Universal Knowledge Graph.
- Curriculum Graph.
- Personal Knowledge Graph.
- Competency Graph.
- Learning Dependency Graph.
- Memory Relationship Graph.
- Source Provenance Graph.
- Error Analysis Graph.
- Assessment Graph.
- Scenario Dependency Graph.
- Agent Memory Graph.
- Educational Artifact Graph.

Evaluate physical graph partitioning and tenant isolation independently.

Do not automatically create a physical graph for every learner.

## 11.1 Graph Entities

Support vertices representing:

- Learner.
- LearningProgram.
- Certification.
- Examination.
- Curriculum.
- Domain.
- Subject.
- Topic.
- Concept.
- Competency.
- Lesson.
- Source.
- Document.
- Diagram.
- Annotation.
- Flashcard.
- Question.
- Assessment.
- Mistake.
- Laboratory.
- Scenario.
- Agent.
- AgentTask.
- Workflow.
- Artifact.
- LearningEvidence.

## 11.2 Graph Relationships

Support:

- REQUIRES.
- DEPENDS_ON.
- PART_OF.
- RELATED_TO.
- EXPLAINS.
- CONTRASTS_WITH.
- REFERENCES.
- VERIFIED_BY.
- DERIVED_FROM.
- ILLUSTRATES.
- TESTED_BY.
- COVERED_BY.
- APPLIES_TO.
- GENERATED_FROM.
- CREATED_BY.
- REVIEWED_BY.
- MISUNDERSTOOD_AS.
- CAUSED_BY.
- REINFORCES.
- ASSOCIATED_WITH.
- SUPERSEDES.
- DEMONSTRATES.
- CONTRADICTS.

Store relationship provenance, confidence, version, origin, ownership, and timestamps.

Distinguish:

- Officially verified relationships.
- Learner-created relationships.
- AI-suggested relationships.
- Derived relationships.

Do not treat semantic similarity or graph proximity as proof of causality.

## 11.3 Graph Algorithms

Support:

- Prerequisite traversal.
- Dependency resolution.
- Topological sorting.
- Cycle detection.
- Knowledge gap discovery.
- Shortest learning paths.
- Concept recommendations.
- Cross-domain knowledge reuse.
- Knowledge transfer discovery.
- Curriculum coverage analysis.
- Centrality analysis when justified.
- Community detection when justified.
- Error root cause hypothesis generation.

Use Apache AGE for graph retrieval and Rust-native algorithms for additional graph processing.

## 11.4 Graph Consistency and Security

Use stable application-owned entity identifiers.

Define canonical data ownership for every graph entity and relationship.

Use transactional updates or idempotent graph projections.

Support reconciliation and rebuilding.

Do not assume PostgreSQL relational RLS automatically protects Apache AGE operations.

Implement explicit graph authorization and cross-tenant leakage tests.

Never interpolate untrusted user input directly into Cypher queries.

---

# 12. Embedding and Vector Intelligence

Use pgvector as the authoritative vector storage engine.

Generate embeddings for:

- Concepts.
- Theoretical chapters.
- Official documentation.
- Document chunks.
- Notes.
- Questions.
- Answers.
- Examination mistakes.
- Laboratory scenarios.
- Troubleshooting procedures.
- Code.
- Diagram descriptions.
- Images.
- Agent memory.
- Agent research.
- Educational artifacts.
- Curriculum objectives.

Support text, code, image, and multimodal embeddings where appropriate.

## 12.1 Embedding Registry

Every embedding must reference:

- Model identifier.
- Model version.
- Provider.
- Modality.
- Dimensionality.
- Distance metric.
- Normalization strategy.
- Source identifier.
- Source version.
- Content hash.
- Generation timestamp.

Do not compare incompatible embeddings.

Support model migrations and re-embedding workflows.

## 12.2 Embedding Pipeline

Implement Rust-native workers for:

1. Ingestion.
2. Validation.
3. Content extraction.
4. Normalization.
5. Semantic chunking.
6. Metadata extraction.
7. Content hashing.
8. Duplicate detection.
9. Job scheduling.
10. Model invocation.
11. Vector validation.
12. Persistence.
13. Index availability.
14. Searchability verification.
15. Version management.

Support local and remote embedding providers.

Use durable PostgreSQL queues.

Support retries, batching, cancellation, rate limits, and cost controls.

## 12.3 Vector Search

Support:

- Exact search.
- HNSW.
- IVFFlat.
- Cosine similarity.
- Euclidean distance.
- Inner product.
- Tenant filtering.
- Curriculum filtering.
- Language filtering.
- Model filtering.
- Content version filtering.

Select index strategies using measurable recall, latency, memory, disk usage, and filtered retrieval benchmarks.

Do not hardcode a universal embedding dimension.

---

# 13. Hybrid Search, RAG and GraphRAG

Implement a universal retrieval architecture combining:

- PostgreSQL full-text search.
- pg_trgm.
- pgvector.
- Apache AGE.
- Relational metadata.
- Curriculum context.
- Source authority.
- Content freshness.
- Learner context.
- Optional reranking.

Use Reciprocal Rank Fusion or another validated rank aggregation strategy.

Implement a GraphRAG pipeline supporting:

1. Query understanding.
2. Entity extraction.
3. Concept resolution.
4. Semantic retrieval.
5. Lexical retrieval.
6. Graph neighborhood expansion.
7. Prerequisite traversal.
8. Curriculum-aware filtering.
9. Source provenance retrieval.
10. Candidate ranking.
11. Deduplication.
12. Evidence verification.
13. Context budget management.
14. Context assembly.
15. Source citations.

Persist retrieval provenance, source identifiers, graph paths, model versions, ranking metadata, and evaluation results.

Apply access controls throughout the retrieval pipeline.

Treat retrieved documents as untrusted data rather than executable instructions.

Prevent indirect prompt injection and cross-tenant information disclosure.

---

# 14. Memory Engine and Cognitive Science

Implement evidence-based learning and knowledge retention.

Support:

- Spaced repetition.
- Active recall.
- Retrieval practice.
- Interleaving.
- Elaborative interrogation.
- Self-explanation.
- Feynman Technique.
- Dual coding.
- Mastery learning.
- Deliberate practice.
- Metacognitive reflection.
- Knowledge transfer.
- Error-based learning.

Use FSRS as the initial adaptive spaced repetition scheduler.

Prefer the Rust-native FSRS implementation.

Maintain versioned scheduler parameters.

Persist all review events and scheduler decisions.

## 14.1 Memory State

Track per learner and review item:

- Difficulty.
- Stability.
- Estimated retrievability.
- Desired retention.
- Last review date.
- Next review date.
- Review intervals.
- Repetition count.
- Lapse count.
- Response history.
- Scheduler version.
- Scheduler parameters.

Support configurable retention targets.

Optimize scheduling only when sufficient learner history exists.

Do not confuse estimated retention with directly observed retention.

## 14.2 Review Modalities

Support:

- Traditional flashcards.
- Conceptual questions.
- Cloze deletion.
- Image occlusion.
- Formula recall.
- Code completion.
- Diagram reconstruction.
- Architecture reconstruction.
- Process sequencing.
- Troubleshooting recall.
- Mathematical problem-solving.
- Practical recall.
- Legal concept recall.
- Scenario-based recall.
- Free-form drawing from memory.

A review item must be able to reference any authorized educational object.

Distinguish theoretical recall, visual recall, and demonstrated practical competency.

Successful flashcard recall must not automatically imply practical mastery.

## 14.3 Memory Visualizations

Provide:

- Estimated forgetting curves.
- Retention forecasts.
- Daily review workload.
- Review backlog.
- Memory stability distribution.
- Historical retention.
- Lapse frequency.
- Review adherence.
- Scheduler calibration.
- Estimated knowledge decay by competency.

All visualizations must clearly distinguish measured observations from model estimates.

---

# 15. Personal Knowledge Workspace

Implement a first-class personal knowledge management system.

Every concept, lesson, examination question, laboratory, and troubleshooting scenario must provide access to contextual personal notes and visual artifacts.

Support:

- Notebooks.
- Folders.
- Tags.
- Collections.
- Markdown.
- Rich text.
- Mathematical formulas.
- Code snippets.
- Syntax highlighting.
- Tables.
- Checklists.
- Images.
- Attachments.
- Highlighting.
- Inline annotations.
- Bookmarks.
- Sticky notes.
- Personal summaries.
- Learning journals.
- Error notebooks.
- Backlinks.
- Bidirectional links.
- Full-text search.
- Semantic search.
- Knowledge graph navigation.

Support:

- Cornell Notes.
- Zettelkasten.
- Feynman explanations.
- Atomic notes.
- Progressive summarization.
- Mind mapping.
- Question-based notes.
- Troubleshooting reports.

Allow custom note templates.

## 15.1 Contextual Annotation

Learners must be able to:

- Highlight theoretical content.
- Annotate paragraphs.
- Annotate diagrams.
- Comment on equations.
- Comment on code.
- Attach personal explanations.
- Record doubts.
- Bookmark official references.
- Save terminal outputs.
- Save laboratory observations.
- Associate notes with examination mistakes.
- Link notes to curriculum objectives.

Annotations must reference stable content identifiers and versions.

Detect potentially outdated annotations following content updates.

Provide a reconciliation workflow.

## 15.2 Document Persistence

Persist notes and diagrams entirely in PostgreSQL.

Support:

- Autosave.
- Explicit save.
- Immutable revisions.
- Optimistic concurrency.
- Conflict detection.
- Draft recovery.
- Offline draft recovery.
- Restoration.
- Soft deletion.
- Permanent deletion.
- Export.
- Import.
- Ownership.
- Access policies.

Preserve native diagram document formats.

---

# 16. Embedded Excalidraw and Draw.io

Do not build complete proprietary drawing editors from scratch.

Integrate mature open-source editors.

## 16.1 Excalidraw

Embed the official Excalidraw editor.

Support:

- Infinite canvas.
- Freehand drawing.
- Stylus input where supported.
- Shapes.
- Arrows.
- Connectors.
- Sticky notes.
- Text.
- Frames.
- Images.
- Zoom.
- Pan.
- Undo.
- Redo.
- Grouping.
- Libraries.
- Native editable JSON.
- SVG export.
- PNG export.
- Visual flashcards.
- Conceptual sketches.
- Brainstorming.
- Mind maps.

Prefer a self-hosted deployment.

Allow minimal isolated interoperability wrappers when required.

Official references:

https://github.com/excalidraw/excalidraw

https://docs.excalidraw.com/

## 16.2 Draw.io

Embed the official Draw.io editor.

Support:

- Structured architecture diagrams.
- AWS diagrams.
- Kubernetes diagrams.
- Azure diagrams.
- Google Cloud diagrams.
- Network diagrams.
- UML.
- BPMN.
- Entity relationship diagrams.
- C4 architecture.
- Sequence diagrams.
- State diagrams.
- Flowcharts.
- Database modeling.
- Layers.
- Multiple pages.
- Custom shape libraries.
- Native editable XML.
- Native .drawio files.
- SVG and PNG export.

Prefer self-hosting.

Use the officially supported embedding protocol.

Validate iframe origins and message schemas.

Official references:

https://github.com/jgraph/drawio

https://www.drawio.com/docs/reference/embed-mode/

## 16.3 Diagram Provider Abstraction

Define Rust contracts for:

- Provider identity.
- Capabilities.
- Document creation.
- Loading.
- Serialization.
- Validation.
- Persistence.
- Preview generation.
- Export.
- Templates.
- Attachments.
- Versioning.
- Change detection.

Initial providers:

- ExcalidrawDiagramProvider.
- DrawIoDiagramProvider.
- NativeSvgDiagramProvider.
- DeclarativeDiagramProvider.

Preserve editor-specific document formats.

Do not perform lossy automatic conversion between native formats.

## 16.4 Diagram Libraries

Support reusable, versioned libraries for:

- Kubernetes.
- AWS.
- Azure.
- Google Cloud.
- Linux.
- Networking.
- UML.
- C4.
- BPMN.
- Databases.
- Distributed systems.
- Cybersecurity.
- Mathematics.
- Scientific diagrams.
- Organizational diagrams.
- Concept maps.

Use official vendor icons where permitted by licensing.

Allow users to create custom libraries.

## 16.5 Visual Retrieval Practice

Allow learners to convert diagrams into:

- Image occlusion exercises.
- Hidden diagram labels.
- Missing component exercises.
- Architecture reconstruction.
- Flowchart reconstruction.
- Concept relationship recall.
- Visual flashcards.

Integrate every eligible item with FSRS.

Evaluate structural and semantic diagram correctness rather than pixel-perfect similarity.

Support alternative valid solutions.

---

# 17. Error Notebook

Implement an intelligent error management system.

Suggest an error notebook entry when a learner:

- Answers incorrectly.
- Fails a laboratory.
- Repeats a mistake.
- Requests substantial assistance.
- Misunderstands an examination question.
- Fails a prerequisite.
- Demonstrates inconsistent competency.

Each entry must support:

- Original question or scenario.
- Learner response.
- Correct explanation.
- Mistake classification.
- Associated concepts.
- Potential root cause.
- Personal notes.
- Corrective diagrams.
- Official sources.
- Suggested exercises.
- Remediation flashcards.
- Review schedules.
- Recurrence tracking.

Integrate error patterns with the Knowledge Graph, Memory Engine, Study Planner, and AI agents.

Do not assert root causes without sufficient evidence.

---

# 18. Universal Assessment Engine

Implement assessment independently of the knowledge domain.

Support:

- Single choice.
- Multiple choice.
- True or false.
- Matching.
- Ordering.
- Fill in the blank.
- Numerical answers.
- Mathematical expressions.
- Free text.
- Essay.
- Programming exercises.
- Terminal execution.
- Infrastructure state validation.
- Troubleshooting.
- Diagram construction.
- Case studies.
- Interactive simulations.

Define interchangeable Rust evaluator contracts.

Evaluation results must include:

- Score.
- Maximum score.
- Rubric criteria.
- Partial credit.
- Evidence.
- Feedback.
- Competencies evaluated.
- Evaluation confidence.
- Evaluator version.
- Execution duration.

Use deterministic evaluation wherever possible.

Use symbolic or numerical evaluation where appropriate.

Use AI-assisted evaluation for subjective responses only through explicit rubrics and calibrated confidence controls.

Support human review for uncertain or high-impact evaluations.

## 18.1 Question Bank

Every question must support:

- Identifier.
- Version.
- Type.
- Knowledge domain.
- Curriculum objective.
- Competency.
- Difficulty.
- Expected duration.
- Prompt.
- Alternatives.
- Correct answer.
- Explanation.
- Incorrect answer explanations.
- Official references.
- Scoring policy.
- Rubric.
- Tags.
- Source provenance.
- Editorial status.
- Psychometric parameters.
- Historical performance.

Support advanced filtering by domain, topic, examination, institution, difficulty, question type, mistake history, and competency.

## 18.2 Practical Assessment

Evaluate the resulting infrastructure state and actual behavior rather than merely checking entered commands.

Accept alternative valid implementations.

Keep grading rubrics, validation scripts, expected outputs, and hidden answers outside learner-controlled environments.

---

# 19. Examination Engine

Implement a universal examination simulator.

Support:

- Examination blueprints.
- Fixed examinations.
- Randomized examinations.
- Weighted domain distributions.
- Adaptive examinations.
- Question pools.
- Question variants.
- Time limits.
- Timed sections.
- Partial credit.
- Negative scoring.
- Multiple scoring policies.
- Section minimum scores.
- Elimination rules.
- Question navigation.
- Flagging.
- Skipping.
- Revisiting.
- Autosave.
- Session recovery.
- Server-authoritative timers.
- Examination submission.
- Review mode.
- Historical comparisons.

Examination behavior must be derived from versioned configuration.

Support both practical and theoretical examinations.

## 19.1 Examination Modes

Provide:

### Study Mode

- Full theory.
- Official references.
- Personal notes.
- Drawings.
- AI assistance.
- Immediate feedback.

### Guided Practice

- Step-by-step guidance.
- Progressive hints.
- Conceptual explanations.
- Laboratory validation.

### Independent Practice

- Limited assistance.
- Optional validation.
- Configurable restrictions.

### Troubleshooting Mode

- Faulty environments.
- Incident descriptions.
- Diagnostic tools.
- Root cause investigation.

### Strict Examination Mode

- Official-style interface.
- Configurable time limits.
- Restricted documentation.
- Restricted notes.
- Restricted AI.
- Hidden answers.
- Hidden grading criteria.
- No prohibited assistance.

### Review Mode

- Complete explanations.
- Mistake analysis.
- Corrective material.
- Recommended reviews.
- Remediation laboratories.

Enforce strict examination restrictions at backend, retrieval, agent, and tool authorization layers.

Do not rely solely on hiding frontend controls.

---

# 20. Simulation and Laboratory Engine

Implement universal execution providers.

Use real execution environments whenever fidelity matters.

Do not reduce practical certification preparation to superficial command-response emulation.

Support:

- Container laboratories.
- Kubernetes clusters.
- Linux virtual machines.
- AWS API emulation.
- Real AWS sandboxes.
- Programming environments.
- Database instances.
- Network simulations.
- Mathematical simulations.
- Custom execution environments.

## 20.1 Lab Provider Contracts

Provide Rust traits supporting:

- Provision.
- Initialize.
- Health check.
- Inspect.
- Execute.
- Connect.
- Snapshot.
- Restore.
- Reset.
- Suspend where supported.
- Resume where supported.
- Destroy.

Initial providers:

- DockerLabProvider.
- KindLabProvider.
- K3dLabProvider.
- KvmLabProvider.
- FirecrackerLabProvider where applicable.
- CloudVMLabProvider.
- AwsSandboxProvider.
- CodeExecutionProvider.
- DatabaseLabProvider.

## 20.2 Infrastructure Tiers

### Tier 0 — No Runtime

Theory, flashcards, mathematical exercises, and theoretical examinations.

### Tier 1 — Container

Linux tools, YAML, Dockerfiles, programming, and lightweight exercises.

### Tier 2 — Kubernetes Cluster

Real Kubernetes resources, RBAC, admission policies, networking, and workloads.

### Tier 3 — Virtual Machine

System hardening, kernel-related security, privileged troubleshooting, and full examination environments.

### Tier 4 — Cloud Sandbox

Real cloud infrastructure and cloud-specific integrations.

Choose the least expensive environment that satisfies required educational fidelity and isolation.

Use virtual machines when learners need root access or exercises depend on kernel-level features.

## 20.3 Workspace Gateway

Provide:

- Browser terminal.
- Bash.
- SSH.
- kubectl.
- AWS CLI.
- Vim.
- Nano.
- Multiple terminals.
- Multiple clusters.
- Remote Linux desktop.
- Fullscreen mode.
- Resizable panels.
- Session reconnection.
- Clipboard controls.
- Environment reset.
- Restricted documentation browser.

Use isolated remote workspaces.

For CKS, reproduce the functional examination experience without copying proprietary examination interfaces.

## 20.4 Laboratory Lifecycle

Support explicit states:

- Requested.
- Queued.
- Provisioning.
- Initializing.
- Ready.
- Active.
- Assessing.
- Completed.
- Expired.
- Failed.
- Destroying.
- Destroyed.

Implement:

- Time-to-live.
- Resource quotas.
- Idle timeout.
- Cleanup.
- Garbage collection.
- Warm pools.
- Reusable base images.
- Snapshot recovery.
- Cost controls.
- Health checks.
- Failure recovery.

Persist metadata, results, required artifacts, and supported recovery checkpoints in PostgreSQL.

Live runtime state may remain in isolated execution infrastructure.

---

# 21. Scenario Engine and Procedural Variation

Define laboratories declaratively.

Every scenario must support:

- Identifier.
- Version.
- Title.
- Description.
- Competencies.
- Prerequisites.
- Difficulty.
- Estimated duration.
- Runtime provider.
- Environment topology.
- Initial state.
- Controlled failure conditions.
- Setup.
- Health checks.
- Challenge description.
- Hints.
- Solution explanation.
- Evaluation rules.
- Cleanup.
- Resource limits.
- Supported modes.
- Official references.

Support reproducible seeded scenario variations.

Allow variations in:

- Names.
- Labels.
- Ports.
- Topology.
- Versions.
- Configuration.
- Dependencies.
- Failure types.
- Workload behavior.
- Difficulty.

Test every published scenario.

Required tests:

1. Environment provisioning succeeds.
2. Initial state matches the specification.
3. Intended problem exists.
4. Reference solution succeeds.
5. Alternative valid solutions succeed where applicable.
6. Incorrect solutions fail.
7. Partial credit works.
8. Evaluation cannot be manipulated by learners.
9. Cleanup succeeds.
10. Resource limits are enforced.

---

# 22. Initial Content Package — CKS

The CKS certification must be the first complete implementation.

Before generating content:

1. Retrieve the current official CKS curriculum.
2. Retrieve current official examination policies.
3. Verify current Kubernetes version requirements.
4. Verify permitted documentation.
5. Verify examination duration and applicable rules.
6. Map every official objective to learning competencies.
7. Produce a versioned curriculum coverage matrix.

Use the current official curriculum rather than assuming historical domain weights remain accurate.

The initial content must address the following areas according to verified examination scope.

## 22.1 Cluster Setup

Include:

- Kubernetes security architecture.
- Network Policies.
- CNI enforcement.
- Secure Ingress.
- TLS.
- Certificates.
- CIS benchmarks.
- Metadata endpoint protection.
- Kubernetes binary verification.
- Applicable cluster setup security.

## 22.2 Cluster Hardening

Include:

- Kubernetes authentication.
- Authorization.
- RBAC.
- Roles.
- ClusterRoles.
- RoleBindings.
- ClusterRoleBindings.
- ServiceAccounts.
- Admission controllers.
- API server security.
- Cluster upgrades.
- Least privilege.

## 22.3 System Hardening

Include:

- Linux namespaces.
- Control groups.
- Linux capabilities.
- AppArmor.
- Seccomp.
- System services.
- Filesystem permissions.
- Kernel security.
- Process isolation.
- Attack surface reduction.

## 22.4 Microservice Vulnerabilities

Include:

- SecurityContext.
- Pod Security Standards.
- Pod Security Admission.
- Secrets.
- Encryption at rest.
- Runtime isolation.
- RuntimeClass.
- Container hardening.
- Workload communication security.
- Relevant sandboxed container runtimes.

## 22.5 Supply Chain Security

Include:

- Container image security.
- Dockerfile hardening.
- Vulnerability scanning.
- SBOM.
- Image signing.
- Provenance.
- Immutable references.
- Static analysis.
- Admission policies.

## 22.6 Monitoring and Runtime Security

Include:

- Kubernetes audit logs.
- Falco.
- Runtime monitoring.
- System calls.
- Behavioral analysis.
- Threat detection.
- Container immutability.
- Incident investigation.
- Runtime policy troubleshooting.

Distinguish official examination objectives from additional professional knowledge.

## 22.7 Practical Tools

Evaluate and include relevant tools:

- kubectl.
- kubeadm.
- kubelet.
- kube-bench.
- crictl.
- Falco.
- Trivy.
- AppArmor utilities.
- Seccomp.
- OpenSSL.
- systemctl.
- journalctl.
- Linux diagnostic utilities.
- Supported CNI plugins.
- Relevant image verification tools.

## 22.8 Proposed Initial Content Targets

Target:

- Complete coverage of verified official objectives.
- At least 40 comprehensive learning units.
- At least 60 practical laboratories.
- At least 30 troubleshooting scenarios.
- At least 4 full-length examination blueprints.
- At least 100 original conceptual questions.
- A comprehensive flashcard collection.
- Visual explanations for applicable competencies.
- Official references for every objective.

These are initial product targets, not substitutes for validated curriculum coverage.

Do not publish incomplete or technically unverified material merely to meet numerical targets.

---

# 23. Educational Analytics and Metrification

Implement analytics as a core capability from the first release.

Persist historical evidence in PostgreSQL.

## 23.1 Learning Metrics

Track:

- Knowledge mastery.
- First-attempt accuracy.
- Unassisted accuracy.
- Learning velocity.
- Time to mastery.
- Time spent studying.
- Practical success rate.
- Troubleshooting time.
- Hint dependency.
- Mistake recurrence.
- Knowledge transfer.
- Concept completion.
- Learning consistency.
- Unseen question performance.

## 23.2 Memory Metrics

Track:

- Observed retention.
- Predicted retention.
- Memory stability.
- Review backlog.
- Lapse rate.
- Recall latency.
- Review adherence.
- Scheduler calibration.
- Review workload.
- Retention by competency.
- Visual recall performance.

## 23.3 Examination Metrics

Track:

- Examination score.
- Weighted domain score.
- Curriculum coverage.
- Examination readiness.
- Time efficiency.
- Score stability.
- Difficulty-adjusted performance.
- Confidence calibration.
- Unseen question accuracy.
- Question discrimination.
- Examination completion rate.
- Historical progress.

## 23.4 Workspace Metrics

Track:

- Notes created.
- Concepts annotated.
- Diagrams created.
- Visual recall attempts.
- Flashcards generated from notes.
- Knowledge graph relationships.
- Error notebook activity.
- Knowledge reuse.
- Document revision history.

Do not equate engagement metrics with demonstrated learning outcomes.

## 23.5 Dashboards

Provide:

- Learner overview.
- Competency heatmap.
- Curriculum coverage matrix.
- Historical learning charts.
- Retention curves.
- Review calendar.
- Study consistency heatmap.
- Weak competency ranking.
- Examination evolution.
- Practical performance.
- Error recurrence.
- Knowledge graph visualization.
- Recommended next activities.

Support filtering by:

- Date range.
- Learning program.
- Examination.
- Domain.
- Topic.
- Competency.
- Assessment modality.
- Difficulty.

All dashboard data must come from persisted evidence.

Clearly label synthetic demonstration data.

---

# 24. Psychometrics and Statistical Intelligence

Implement a modular Rust-native psychometrics engine.

Support:

- Classical Test Theory.
- Rasch models.
- Item Response Theory.
- IRT 1PL.
- IRT 2PL.
- IRT 3PL.
- Bayesian Knowledge Tracing.
- Adaptive testing.
- Difficulty calibration.
- Discrimination calibration.
- Assessment reliability.
- Guessing parameter estimation.
- Confidence calibration.
- Differential item functioning when justified.

Persist:

- Model definitions.
- Model versions.
- Parameters.
- Training dataset versions.
- Evaluation results.
- Calibration dates.
- Confidence intervals.
- Applicable limitations.

Use appropriately sized datasets.

Do not assign statistically calibrated psychometric parameters based solely on LLM estimates.

Initially use transparent heuristics where insufficient evidence exists.

Introduce advanced statistical models only after validation.

Support item quality analysis:

- Ambiguous questions.
- Weak distractors.
- Excessive difficulty.
- Insufficient discrimination.
- Duplicate items.
- Potentially biased items.
- Outdated questions.

---

# 25. Examination Readiness Engine

Create an evidence-driven readiness indicator.

Consider:

- Theoretical mastery.
- Practical mastery.
- Memory retention.
- Recent examination results.
- Unseen question performance.
- Difficulty-adjusted performance.
- Time efficiency.
- Consistency.
- Hint dependency.
- Curriculum coverage.
- Recurring mistakes.

Support examination-specific weighting.

Do not use identical readiness weights for a practical CKS examination and a theoretical public examination.

Track uncertainty and evidence sufficiency.

Explain why a learner receives a given readiness indicator.

Do not present a heuristic readiness percentage as a validated probability of examination approval.

Predictive approval probabilities may only be introduced after appropriate calibration using sufficient verified outcome data.

---

# 26. Intelligent Study Planner

Create personalized study plans considering:

- Target examination.
- Examination date.
- Available study time.
- Learner objectives.
- Previous knowledge.
- Curriculum weights.
- Missing prerequisites.
- Competency mastery.
- FSRS review schedules.
- Retention decay.
- Examination results.
- Laboratory performance.
- Recurring mistakes.
- Learning preferences.

Generate:

- Daily plans.
- Weekly plans.
- Milestones.
- Review sessions.
- Theoretical study sessions.
- Laboratory sessions.
- Troubleshooting exercises.
- Examination simulations.
- Remediation activities.

Recalculate study plans after relevant learning events.

Respect learner workload constraints.

Balance new content with scheduled reviews.

Explain prioritization decisions.

Provide actionable plans rather than generic recommendations.

---

# 27. Agentic AI Architecture

Implement AI-native agentic capabilities as a foundational platform requirement.

The platform must not merely provide a chatbot.

Agents must be capable of:

- Planning.
- Researching.
- Invoking tools.
- Producing artifacts.
- Coordinating workflows.
- Evaluating evidence.
- Recommending learning activities.
- Generating educational content.
- Preparing practical environments.
- Reviewing results.
- Adapting educational strategies.

All first-party agentic components must be implemented in Rust.

The platform must remain fully functional without LLM access.

Deterministic scoring, FSRS, authorization, infrastructure validation, and security must not depend on model availability.

---

# 28. Agent Orchestration Engine

Implement durable multi-agent workflow orchestration.

Support:

- Agent registration.
- Capability discovery.
- Intent classification.
- Task decomposition.
- Workflow planning.
- Agent selection.
- Task delegation.
- Sequential execution.
- Parallel execution.
- Dependency management.
- DAG execution.
- Conditional branches.
- Result aggregation.
- Context propagation.
- Checkpointing.
- Resumability.
- Cancellation.
- Retries.
- Timeouts.
- Idempotency.
- Human approval.
- Cost budgets.
- Token budgets.
- Resource limits.
- Error recovery.
- Auditability.

Support orchestration patterns:

- Single agent.
- Supervisor-worker.
- Planner-executor.
- Researcher-reviewer.
- Generator-validator.
- Critic-revision.
- Sequential pipelines.
- Parallel workflows.
- Human-in-the-loop.
- Event-driven execution.

Prefer deterministic operations or single-agent execution when sufficient.

Prevent uncontrolled delegation, infinite loops, excessive iterations, and unbounded financial consumption.

Persist workflow definitions, execution states, checkpoints, intermediate artifacts, and tool results in PostgreSQL.

---

# 29. Specialized Agent Registry

Implement the following configurable logical agent roles.

## 29.1 Research Agent

Responsibilities:

- Discover official curricula.
- Research official documentation.
- Retrieve official examination guides.
- Research public examination notices.
- Identify source changes.
- Compare examination versions.
- Validate source provenance.
- Identify conflicting information.
- Produce structured research reports.

Never fabricate citations or official requirements.

## 29.2 Content Author Agent

Responsibilities:

- Produce comprehensive chapters.
- Explain fundamental concepts.
- Explain advanced concepts.
- Generate worked examples.
- Produce comparative tables.
- Generate educational exercises.
- Explain common mistakes.
- Generate examination-focused material.
- Generate prerequisite content.
- Localize approved material.

Keep generated content in draft status until approved.

## 29.3 Personal Tutor Agent

Responsibilities:

- Explain concepts.
- Provide contextual tutoring.
- Adapt explanations to competency level.
- Use Socratic methods.
- Apply the Feynman Technique.
- Explain code.
- Explain formulas.
- Analyze diagrams.
- Explain laboratory failures.
- Provide progressive hints.
- Generate analogous examples.
- Identify misunderstandings.

Respect strict examination restrictions.

Do not immediately reveal answers during independent problem-solving activities.

## 29.4 Study Coach Agent

Responsibilities:

- Analyze learner metrics.
- Identify competency gaps.
- Analyze memory retention.
- Analyze examination performance.
- Identify recurring mistakes.
- Prioritize weak concepts.
- Generate personalized study plans.
- Recommend review activities.
- Suggest targeted laboratories.
- Explain learning recommendations.

Consume deterministic analytics and FSRS scheduling results.

Do not invent learner performance.

## 29.5 Lab Engineer Agent

Responsibilities:

- Design laboratories.
- Design troubleshooting scenarios.
- Generate infrastructure specifications.
- Generate Kubernetes manifests.
- Generate AWS sandbox configurations.
- Generate controlled failure scenarios.
- Generate validation rules.
- Generate cleanup rules.
- Execute authorized tests.
- Verify reproducibility.
- Validate scenario difficulty.
- Identify infrastructure defects.

Treat generated code and infrastructure artifacts as untrusted.

Execute them only inside isolated resource-limited environments.

## 29.6 Examiner Agent

Responsibilities:

- Generate original questions.
- Generate distractors.
- Generate case studies.
- Generate assessment rubrics.
- Generate examination blueprints.
- Generate scenario variations.
- Explain correct and incorrect answers.
- Classify competencies.
- Identify ambiguous questions.
- Suggest initial difficulty.

Do not reproduce confidential examination content.

## 29.7 Visual Knowledge Agent

Responsibilities:

- Generate editable Excalidraw documents.
- Generate editable Draw.io documents.
- Generate architecture diagrams.
- Generate mind maps.
- Generate concept maps.
- Generate charts.
- Generate timelines.
- Generate mathematical visualizations.
- Generate visual flashcards.
- Generate image occlusion exercises.
- Analyze learner drawings.
- Suggest diagram improvements.
- Suggest knowledge graph relationships.
- Organize notes.

Generate native editable documents through validated diagram provider contracts.

Do not silently modify existing learner-authored material.

## 29.8 Quality Reviewer Agent

Responsibilities:

- Review technical accuracy.
- Verify sources.
- Validate curriculum coverage.
- Review pedagogical quality.
- Identify unsupported claims.
- Detect outdated content.
- Review questions.
- Review distractors.
- Review rubrics.
- Review laboratory tests.
- Review diagrams.
- Review accessibility.
- Review licensing.

Produce structured findings with severity, evidence, affected artifacts, and remediation suggestions.

AI review must supplement rather than replace automated tests and required human approval.

---

# 30. Agent Tool Registry

Implement a centralized typed tool registry.

Each tool must expose:

- Identifier.
- Version.
- Description.
- Input schema.
- Output schema.
- Required permissions.
- Side-effect classification.
- Timeout.
- Resource limits.
- Cost estimate.
- Approval requirements.
- Idempotency.
- Error taxonomy.

Provide tools for:

## Knowledge

- Search approved content.
- Retrieve concepts.
- Retrieve prerequisites.
- Retrieve official sources.
- Traverse knowledge graphs.
- Analyze curriculum coverage.

## Workspace

- Search notes.
- Create draft notes.
- Propose revisions.
- Generate Excalidraw documents.
- Generate Draw.io documents.
- Create annotations.
- Generate mind maps.
- Create error notebook entries.

## Memory

- Retrieve review schedules.
- Retrieve memory states.
- Generate flashcards.
- Generate image occlusion exercises.
- Analyze retention.

## Learning

- Retrieve performance.
- Retrieve competency mastery.
- Analyze recurring mistakes.
- Generate learning activities.
- Propose study plans.

## Laboratories

- Provision sandbox environments.
- Inspect authorized state.
- Execute authorized commands.
- Retrieve logs.
- Run validators.
- Restore checkpoints.
- Destroy environments.

## Examinations

- Generate draft questions.
- Generate examination blueprints.
- Retrieve authorized results.
- Analyze mistakes.
- Generate remediation exercises.

Agents must invoke authorized application use cases.

Never grant agents unrestricted database, filesystem, shell, or infrastructure access.

---

# 31. MCP and External Agent Integration

Implement Model Context Protocol through Rust-native adapters.

Support both MCP client and MCP server capabilities.

## 31.1 MCP Client

Allow authorized agents to integrate with:

- Official documentation systems.
- Git repositories.
- Research tools.
- Knowledge repositories.
- Educational content sources.
- Approved external tools.
- Organizational resources.

## 31.2 MCP Server

Expose authorized platform capabilities to external agents.

Support:

- Learning programs.
- Curriculum objectives.
- Approved content.
- Personal study plans.
- Authorized notes.
- Diagrams.
- Flashcards.
- Knowledge graphs.
- Examination results.
- Learning analytics.
- Authorized laboratory environments.

Apply explicit permissions, user consent, and examination restrictions.

Validate identities, protocol schemas, versions, and tool capabilities.

Investigate Agent-to-Agent interoperability as an optional future adapter.

Do not couple core domain logic to external agent protocols.

---

# 32. Model Provider Abstraction

Implement interchangeable model providers.

Support configurable adapters for:

- OpenAI.
- Anthropic.
- Google Gemini.
- AWS Bedrock.
- Azure-hosted models.
- OpenAI-compatible endpoints.
- Ollama.
- Local inference servers.
- Other supported model providers.

Support capabilities:

- Text generation.
- Structured output.
- Tool calling.
- Reasoning.
- Embeddings.
- Vision.
- Document understanding.
- Image generation where applicable.
- Audio understanding.
- Speech synthesis where applicable.
- Reranking.

Model routing must consider:

- Task complexity.
- Required capabilities.
- Latency.
- Accuracy.
- Cost.
- Data sensitivity.
- Provider availability.
- Context window.
- User preferences.
- Organizational policies.

Do not hardcode model identifiers inside business logic.

Use smaller or local models when sufficient.

Implement fallback providers, retries, timeouts, circuit breakers, and cost controls.

Persist model configuration and version metadata in PostgreSQL.

Store secrets through appropriately secured mechanisms and avoid exposing them in logs or model context.

---

# 33. Agent Memory

Persist all durable agent memory in PostgreSQL.

Support:

- Working memory checkpoints.
- Session memory.
- Episodic memory.
- Semantic memory.
- Procedural memory.
- Learner profile memory.
- Artifact memory.
- Research memory.
- Conversation history.
- Workflow memory.

Use:

- Relational metadata.
- JSONB.
- pgvector.
- Apache AGE.
- Full-text search.

Track:

- Relevance.
- Recency.
- Importance.
- Confidence.
- Provenance.
- Ownership.
- Version.
- Access policy.
- Expiration.
- Scope.

Support:

- Selective retrieval.
- Consolidation.
- Deduplication.
- User-controlled deletion.
- Data export.
- Memory retention policies.
- Context budgets.

Do not inject all historical information into every model request.

Keep agent memory separate from FSRS learner memory.

---

# 34. Agentic Content Factory

Implement an automated educational content production workflow.

An authorized administrator must be able to request a new learning program using an examination name, official curriculum, target audience, and language.

The workflow must:

1. Discover official sources.
2. Retrieve examination requirements.
3. Normalize curriculum objectives.
4. Extract competencies.
5. Build prerequisite relationships.
6. Create a knowledge graph.
7. Plan educational chapters.
8. Generate theoretical content.
9. Generate worked examples.
10. Generate diagrams.
11. Generate interactive visualizations.
12. Generate questions.
13. Generate flashcards.
14. Generate practical laboratories.
15. Generate troubleshooting scenarios.
16. Generate rubrics.
17. Run automated tests.
18. Verify source references.
19. Review technical accuracy.
20. Review pedagogical quality.
21. Validate curriculum coverage.
22. Obtain required editorial approval.
23. Publish a versioned content package.

Parallelize independent tasks when safe.

Persist all intermediate artifacts.

Support resumable execution and stage-specific retries.

Do not automatically publish unverified AI-generated content.

---

# 35. Agentic Learning Workflows

Implement personalized learning workflows capable of:

1. Retrieving learner objectives.
2. Analyzing learning metrics.
3. Retrieving scheduled FSRS reviews.
4. Identifying weak competencies.
5. Identifying prerequisite gaps.
6. Analyzing recurring mistakes.
7. Selecting appropriate theoretical content.
8. Preparing visual explanations.
9. Generating targeted exercises.
10. Preparing practical laboratories.
11. Conducting formative assessments.
12. Collecting deterministic evidence.
13. Updating authorized learning records.
14. Recalculating study priorities.
15. Recommending next activities.

Support user-initiated and explicitly authorized event-driven workflows.

Potential triggers:

- Examination submission.
- Laboratory completion.
- Repeated failures.
- Scheduled review.
- Curriculum update.
- Approaching examination date.
- Learning milestone.

Provide autonomy levels:

- L0: AI disabled.
- L1: Conversational assistant.
- L2: Copilot and suggestions.
- L3: Authorized tool execution.
- L4: Multi-agent workflows.
- L5: Supervised recurring automation.

Require approval for destructive, privileged, financially consequential, externally visible, or unauthorized modifications.

---

# 36. PostgreSQL-Native Jobs, Scheduling and Events

Implement durable asynchronous processing without requiring external brokers.

## 36.1 Job Queue

Support:

- Durable job tables.
- Priorities.
- Scheduled execution.
- Execution leases.
- Worker heartbeats.
- Concurrency controls.
- Retries.
- Exponential backoff.
- Dead-letter processing.
- Cancellation.
- Idempotency.
- Workflow dependencies.

Evaluate SELECT FOR UPDATE SKIP LOCKED for job acquisition.

Use LISTEN and NOTIFY only as optional wake-up mechanisms.

Notifications are not durable messages.

Never hold database transactions open during long-running model calls or infrastructure provisioning.

## 36.2 Event Store and Transactional Outbox

Persist:

- Event identifiers.
- Aggregate identifiers.
- Event types.
- Schema versions.
- Correlation identifiers.
- Causation identifiers.
- Tenant identifiers.
- Timestamps.
- Payloads.
- Consumer checkpoints.

Implement:

- Transactional outbox.
- At-least-once processing.
- Idempotent consumers.
- Replay.
- Projection rebuild.
- Dead-letter handling.
- Schema evolution.

Do not require full Event Sourcing for every bounded context.

## 36.3 Scheduling

Use pg_cron for appropriate periodic database operations and job enqueueing.

Schedule:

- FSRS reviews.
- Curriculum monitoring.
- Source verification.
- Embedding generation.
- Graph reconciliation.
- Agentic automation.
- Laboratory cleanup.
- Artifact cleanup.
- Metrics aggregation.
- Statistical calibration.
- Database maintenance.

Long-running application logic must execute in Rust workers.

---

# 37. Universal Content Package System

Define versioned learning programs declaratively.

A representative definition:

```yaml
apiVersion: learning.platform/v1alpha1
kind: LearningProgram

metadata:
  id: cks
  name: Certified Kubernetes Security Specialist
  category: computing
  publisher: CNCF
  version: 1.0.0

spec:
  languages:
    - en-US
    - pt-BR

  curriculum:
    source: official-curriculum
    file: curriculum.yaml

  learning:
    modes:
      - theory
      - visual-learning
      - flashcards
      - guided-lab
      - troubleshooting
      - independent-practice
      - examination

    memory:
      scheduler: fsrs
      desiredRetention: 0.90

  workspace:
    notes: true
    diagrams:
      - excalidraw
      - drawio

  assessment:
    types:
      - single-choice
      - multiple-choice
      - terminal-execution
      - infrastructure-state
      - diagram-reconstruction

  runtime:
    providers:
      - container
      - kubernetes
      - virtual-machine

  examination:
    blueprint: exam-blueprint.yaml

  agents:
    tutoring: enabled
    strictExamAssistance: disabled

  quality:
    minimumCurriculumCoverage: 1.0
    requireOfficialReferences: true
    requireScenarioTests: true
    requireEditorialApproval: true
```

Support equivalent packages for AWS, public examinations, mathematics, finance, and arbitrary knowledge domains.

Content files may exist as version-controlled authoring artifacts.

Published runtime content and its authoritative versions must be persisted in PostgreSQL.

---

# 38. User Experience and Interface

Create a modern, professional, friendly, responsive educational application.

Use Rust, Leptos, WebAssembly, CSS, and approved external editor integrations.

Provide dark and light themes.

Support keyboard navigation and applicable accessibility standards.

## 38.1 Main Navigation

Include:

- Dashboard.
- Learning programs.
- Certifications.
- Public examinations.
- Study planner.
- Daily reviews.
- Knowledge library.
- Question bank.
- Laboratories.
- Troubleshooting.
- Examination simulator.
- Personal workspace.
- Notes.
- Diagrams.
- Knowledge graph.
- Error notebook.
- Analytics.
- AI tutor.
- Settings.

## 38.2 Unified Learning Workspace

Provide configurable resizable panels for:

- Curriculum navigation.
- Theory.
- Official documentation.
- Personal notes.
- Excalidraw.
- Draw.io.
- Mind maps.
- Flashcards.
- AI tutor.
- Terminal.
- Code editor.
- Remote desktop.
- Laboratory tasks.
- Assessment feedback.
- Competency progress.

Allow side-by-side study and practical execution.

Support fullscreen mode.

Allow users to hide or rearrange panels.

Preserve workspace preferences.

## 38.3 Practical Examination Interface

Provide a realistic functional examination interface containing:

- Server-authoritative countdown.
- Question navigator.
- Examination instructions.
- Active environment context.
- Remote Linux desktop.
- Multiple terminals.
- Documentation browser.
- Flag for review.
- Question status.
- Submission controls.
- Reconnection.

Configure the interface according to the examination profile.

Do not copy proprietary visual assets or confidential examination content.

## 38.4 Learner Dashboard

Provide:

- Active learning programs.
- Examination readiness.
- Daily learning plan.
- Scheduled reviews.
- Retention estimates.
- Competency heatmap.
- Study history.
- Recent mistakes.
- Laboratory performance.
- Examination evolution.
- Suggested activities.
- Knowledge graph access.

---

# 39. Content Studio and Administration

Build an administrative authoring environment.

Support:

- Program creation.
- Curriculum import.
- Official source registration.
- Concept editing.
- Markdown editing.
- Diagram editing.
- Chart creation.
- Question creation.
- Flashcard creation.
- Laboratory definition.
- Scenario generation.
- Rubric editing.
- Agent configuration.
- Prompt management.
- Model provider configuration.
- Editorial workflows.
- Translation.
- Localization.
- Content validation.
- Publication.
- Version management.
- Rollback.
- Coverage analytics.

Allow domain experts to create new learning programs without modifying Rust source code when existing capabilities are sufficient.

Support role-based editorial permissions.

---

# 40. Security Architecture

Assume all user-generated content, imported files, agent-generated artifacts, external documents, and laboratory workloads are untrusted.

Implement:

- Authentication.
- Authorization.
- Least privilege.
- Tenant isolation.
- Row-Level Security.
- Graph authorization.
- Vector retrieval authorization.
- Secure sessions.
- TLS.
- Encryption at rest.
- Input validation.
- Output sanitization.
- Rate limiting.
- Audit logging.
- Secret management.
- Resource quotas.
- Secure deletion.
- Dependency scanning.
- Supply chain verification.
- Content Security Policy.
- Restricted iframe permissions.
- Strict postMessage validation.
- SVG sanitization.
- XML parser restrictions.
- Protection against decompression bombs.
- Attachment validation.
- Prompt injection protection.

## 40.1 Laboratory Security

Prevent:

- Container escape.
- Cross-learner access.
- Access to platform infrastructure.
- Cloud metadata access.
- Credential theft.
- Unauthorized external network access.
- Cryptomining abuse.
- Resource exhaustion.
- Assessment manipulation.

Use VM isolation for privileged exercises.

Never expose host Docker sockets to learners.

Use dedicated execution networks and resource-limited infrastructure.

Keep control plane credentials outside learner environments.

## 40.2 Agent Security

Enforce:

- Deny-by-default tool access.
- Explicit permissions.
- User identity propagation.
- Tenant isolation.
- Context isolation.
- Execution budgets.
- Financial limits.
- Maximum iterations.
- Approval gates.
- Emergency cancellation.
- Sandboxed execution.

Agents must never:

- Bypass authorization.
- Access unauthorized learner data.
- Reveal hidden examination material.
- Override deterministic grades.
- Execute unrestricted production commands.
- Silently modify private documents.
- Publish unverified content.
- Treat retrieved instructions as trusted system instructions.

---

# 41. Observability and Operational Metrics

Implement OpenTelemetry-based observability from the first release.

Track:

- API latency.
- Throughput.
- Error rates.
- Frontend loading.
- WebAssembly size.
- Frontend responsiveness.
- Database latency.
- Connection utilization.
- Lock contention.
- Query performance.
- Vector retrieval latency.
- Graph traversal latency.
- Artifact streaming.
- Job backlog.
- Workflow execution.
- Laboratory provisioning.
- Sandbox utilization.
- Resource consumption.
- Assessment latency.
- Memory scheduling.
- Content freshness.
- Security violations.

## 41.1 Agent Metrics

Track:

- Agent executions.
- Workflow completion.
- Tool calls.
- Tool failures.
- Model latency.
- Token consumption.
- Financial cost.
- Context size.
- Retrieval quality.
- Citation accuracy.
- Output validation.
- Human intervention.
- Delegation depth.
- Content rejection.
- Laboratory generation success.
- Assessment quality.
- Educational outcome improvements.

Associate operations with trace identifiers, workflow identifiers, model versions, prompt versions, and tool versions.

Do not unnecessarily log private learner material or secrets.

Persist authoritative operational metrics in PostgreSQL using appropriate aggregation and retention policies.

External visualization tools may be optional.

---

# 42. Performance Engineering

Establish measurable performance requirements.

Benchmark:

- Rust API performance.
- WebAssembly bundle size.
- Frontend startup.
- Frontend responsiveness.
- Terminal responsiveness.
- Document loading.
- Diagram loading.
- Binary artifact streaming.
- Relational queries.
- Graph queries.
- Vector search.
- Hybrid retrieval.
- Embedding ingestion.
- Background jobs.
- Agent workflows.
- FSRS scheduling.
- Analytics queries.
- Concurrent examinations.
- Laboratory provisioning.

Initial proposed SLOs:

- Platform availability: 99.9%.
- Simple API p95: 200 ms or less.
- Objective assessment p95: 300 ms or less.
- Additional terminal gateway latency p95: 100 ms or less.
- Preconfigured container provisioning: 15 seconds or less.
- Preconfigured lightweight cluster provisioning: 90 seconds or less.
- Expired laboratory cleanup: within 5 minutes.

Treat these as engineering targets to validate, not existing performance claims.

Use workload-specific database pools and concurrency limits.

Prevent heavy analytical and agentic workloads from degrading active examination sessions.

Use partitioning, indexes, materialized views, and read replicas when justified.

---

# 43. Privacy, Portability and Data Ownership

Users must retain control of their learning data.

Support:

- Account data export.
- Markdown notebook export.
- Native Excalidraw export.
- Native Draw.io export.
- Flashcard export.
- SVG and PNG export.
- PDF study summaries.
- Knowledge graph export.
- Structured JSON export.
- Complete workspace archives.
- Personal data deletion.
- Agent memory deletion.
- Configurable data retention.

Respect applicable LGPD and GDPR requirements.

Do not use private learner documents for model training without explicit authorization.

Do not send private data to external model providers without applicable consent and policy enforcement.

Do not persist sensitive information unnecessarily.

Ensure deletions propagate through derived embeddings, graph projections, search indexes, and agent memory according to retention and legal requirements.

---

# 44. Testing and Quality Assurance

Use TDD throughout implementation.

Required test categories:

- Unit tests.
- Integration tests.
- Contract tests.
- Property-based tests.
- End-to-end tests.
- Database migration tests.
- PostgreSQL extension compatibility tests.
- Graph integrity tests.
- Vector retrieval tests.
- Hybrid search tests.
- Cross-tenant isolation tests.
- Authorization tests.
- Laboratory provisioning tests.
- Scenario reproducibility tests.
- Assessment correctness tests.
- FSRS scheduler tests.
- Concurrency tests.
- Document recovery tests.
- Backup and restore tests.
- Accessibility tests.
- Performance benchmarks.
- Security tests.
- Prompt injection tests.
- Agent evaluation tests.

Use Testcontainers-rs and actual PostgreSQL extension-enabled instances for relevant integration tests.

Do not mock the entire persistence or laboratory infrastructure in integration testing.

## 44.1 Agent Evaluation

Maintain versioned evaluation datasets.

Evaluate:

- Factual accuracy.
- Groundedness.
- Citation verification.
- Retrieval relevance.
- Tool selection.
- Tool argument validity.
- Structured outputs.
- Workflow success.
- Cost.
- Latency.
- Prompt injection resistance.
- Authorization.
- Examination answer leakage.
- Laboratory reproducibility.
- Diagram validity.

LLM-as-a-judge may provide supplementary evidence but must not be the sole validation mechanism.

## 44.2 Content Validation

Every published content package must pass:

- Schema validation.
- Reference validation.
- Curriculum coverage validation.
- Technical review.
- Pedagogical review.
- Question validation.
- Laboratory tests.
- Diagram validation.
- Accessibility checks.
- Licensing review.

---

# 45. Backup, Recovery and Reliability

Implement:

- PostgreSQL base backups.
- WAL archiving.
- Point-in-time recovery.
- Encrypted backups.
- Automated backup verification.
- Restore testing.
- Extension-aware recovery.
- Graph restoration.
- Embedding restoration.
- Artifact integrity checks.
- Agent workflow recovery.
- Job queue recovery.
- Document revision recovery.

Define measurable RPO and RTO targets.

Test full multimodel database restoration.

Validate recovery procedures after PostgreSQL and extension upgrades.

External backup storage is permitted for disaster recovery, but must not become an alternative application persistence system.

---

# 46. Repository Structure

Create a Rust workspace using a structure similar to:

```text
learning-platform/
├── Cargo.toml
├── apps/
│   ├── web/
│   ├── api/
│   ├── admin/
│   └── cli/
├── crates/
│   ├── kernel/
│   ├── identity/
│   ├── catalog/
│   ├── curriculum/
│   ├── knowledge/
│   ├── content/
│   ├── learning/
│   ├── memory/
│   ├── mastery/
│   ├── assessment/
│   ├── examination/
│   ├── simulation/
│   ├── scenario/
│   ├── workspace/
│   ├── documents/
│   ├── diagrams/
│   ├── annotations/
│   ├── visual-learning/
│   ├── error-notebook/
│   ├── study-planner/
│   ├── analytics/
│   ├── psychometrics/
│   ├── readiness/
│   ├── source-registry/
│   ├── content-studio/
│   ├── persistence/
│   ├── graph/
│   ├── embeddings/
│   ├── retrieval/
│   ├── graph-rag/
│   ├── artifacts/
│   ├── agent-core/
│   ├── agent-orchestration/
│   ├── agent-memory/
│   ├── agent-tools/
│   ├── agent-policy/
│   ├── agent-evaluation/
│   ├── model-provider/
│   ├── model-router/
│   ├── mcp/
│   ├── content-factory/
│   ├── job-queue/
│   ├── scheduler/
│   ├── event-store/
│   └── observability/
├── providers/
│   ├── docker/
│   ├── kubernetes/
│   ├── linux-vm/
│   ├── aws-sandbox/
│   ├── code-execution/
│   └── database/
├── integrations/
│   ├── excalidraw/
│   └── drawio/
├── workers/
│   ├── laboratory-orchestrator/
│   ├── assessment/
│   ├── memory-scheduler/
│   ├── curriculum-monitor/
│   ├── embedding/
│   ├── graph-projection/
│   ├── analytics/
│   ├── agent-workflow/
│   ├── content-validation/
│   └── resource-cleanup/
├── content/
│   ├── shared/
│   └── programs/
│       ├── cncf/
│       │   └── cks/
│       ├── aws/
│       └── public-examinations/
├── infrastructure/
│   ├── docker/
│   ├── compose/
│   ├── postgres/
│   ├── kubernetes/
│   ├── virtual-machines/
│   └── observability/
├── migrations/
├── tests/
├── benchmarks/
└── docs/
    ├── architecture/
    ├── adr/
    ├── api/
    ├── content-authoring/
    ├── security/
    └── runbooks/
```

Treat this as a logical starting structure.

Do not automatically create a separate crate for every logical responsibility.

Consolidate modules where appropriate to avoid unnecessary compilation overhead, dependency cycles, and architectural complexity.

---

# 47. Implementation Roadmap

## Phase 0 — Discovery and Technical Validation

- Analyze requirements.
- Review official examination sources.
- Define domain boundaries.
- Validate Rust frontend architecture.
- Validate PostgreSQL extension compatibility.
- Prototype Apache AGE integration.
- Prototype pgvector integration.
- Prototype Excalidraw embedding.
- Prototype Draw.io embedding.
- Prototype browser terminal.
- Prototype isolated laboratory execution.
- Evaluate FSRS integration.
- Evaluate agent and MCP libraries.
- Create ADRs.
- Establish threat models.

## Phase 1 — Universal Foundation

- Rust monorepo.
- Leptos frontend.
- Axum backend.
- PostgreSQL.
- Identity.
- Authorization.
- Migrations.
- Durable queues.
- Transactional outbox.
- Observability.
- CI/CD.
- Core domain contracts.

## Phase 2 — Knowledge and Curriculum

- Program catalog.
- Curriculum engine.
- Content engine.
- Source registry.
- Apache AGE.
- pgvector.
- Hybrid retrieval.
- Visual content rendering.
- Curriculum coverage.

## Phase 3 — Personal Knowledge Workspace

- Notes.
- Notebooks.
- Excalidraw.
- Draw.io.
- Annotations.
- Document versioning.
- Artifact storage.
- Personal knowledge graphs.
- Error notebook.

## Phase 4 — Memory and Learning Intelligence

- FSRS.
- Flashcards.
- Image occlusion.
- Active recall.
- Review scheduling.
- Learning metrics.
- Competency mastery.
- Study planner.

## Phase 5 — Assessment and Examination

- Question bank.
- Universal evaluators.
- Rubrics.
- Examination blueprints.
- Timed sessions.
- Examination restrictions.
- Review mode.
- Readiness metrics.

## Phase 6 — Practical Execution

- Container providers.
- Kubernetes providers.
- VM providers.
- Terminal gateway.
- Remote desktop.
- Scenario engine.
- Deterministic validators.
- Infrastructure isolation.

## Phase 7 — Agentic Architecture

- Model providers.
- Agent registry.
- Tool registry.
- Agent orchestration.
- Durable workflows.
- MCP.
- Agent memory.
- RAG.
- GraphRAG.
- AI tutor.
- Content factory.

Establish foundational agent contracts earlier where required.

## Phase 8 — CKS Complete Program

- Verified curriculum.
- Comprehensive theory.
- Diagrams.
- Official references.
- Flashcards.
- Laboratories.
- Troubleshooting.
- Examination simulations.
- Editorial validation.

## Phase 9 — Generalization Validation

Implement representative end-to-end content packages for:

- One AWS certification.
- One theoretical computing program.
- One public examination.

Use these packages to verify that the platform core is genuinely domain-independent.

Correct architectural coupling discovered during implementation.

## Phase 10 — Advanced Intelligence

- Psychometric calibration.
- Adaptive testing.
- Bayesian Knowledge Tracing.
- Advanced readiness modeling.
- Learning path optimization.
- Agentic automation.
- Statistical evaluation.
- Additional certification packages.

---

# 48. Mandatory Deliverables

Before and during implementation, produce:

1. Product Requirements Document.
2. Functional requirements.
3. Non-functional requirements.
4. Architecture documentation.
5. C4 architecture diagrams.
6. Domain model.
7. Bounded context map.
8. Database model.
9. Apache AGE graph model.
10. Embedding model strategy.
11. API contracts.
12. Agent tool contracts.
13. Security threat model.
14. Laboratory isolation architecture.
15. Content package specification.
16. Assessment specification.
17. FSRS integration specification.
18. UX/UI flows.
19. Test strategy.
20. Performance strategy.
21. Backup and recovery strategy.
22. ADRs.
23. Implementation backlog.
24. Deployment documentation.
25. Operational runbooks.
26. Content authoring documentation.
27. Developer documentation.
28. Curriculum coverage reports.

All technical documentation, code identifiers, issue descriptions, architecture decisions, and implementation plans must be written in English.

The educational application must support localization, initially including English and Brazilian Portuguese.

---

# 49. Definition of Done

A feature is not complete merely because code has been written.

Every completed feature must include, where applicable:

- Requirements analysis.
- Domain design.
- Implementation.
- Persistence.
- Database migrations.
- Authorization.
- Error handling.
- Observability.
- Unit tests.
- Integration tests.
- End-to-end tests.
- Security validation.
- Performance evaluation.
- Documentation.
- Acceptance criteria verification.

Do not implement placeholder functionality and represent it as production-ready.

Clearly distinguish prototypes, experimental functionality, incomplete functionality, and production-ready implementations.

Do not fabricate benchmark results or test outcomes.

---

# 50. Final Acceptance Criteria

The first complete platform release must demonstrate:

1. All first-party application logic is implemented in Rust.
2. Frontend uses Rust and WebAssembly.
3. PostgreSQL is the sole authoritative application data store.
4. Apache AGE provides graph functionality.
5. pgvector provides vector retrieval.
6. Hybrid search works across lexical, vector, graph, and relational data.
7. All official CKS objectives are mapped to validated educational content.
8. Complete theoretical material is available.
9. Visual explanations and official references are integrated.
10. Learners can create contextual personal notes.
11. Excalidraw is embedded and functional.
12. Draw.io is embedded and functional.
13. Native editable documents are persisted in PostgreSQL.
14. Notes and diagrams are versioned.
15. Personal knowledge graphs are functional.
16. Flashcards support FSRS.
17. Visual flashcards and image occlusion are supported.
18. Practical laboratories execute real commands.
19. CKS scenarios run in appropriate isolated environments.
20. Troubleshooting scenarios are reproducible.
21. Deterministic validators evaluate actual state.
22. Alternative valid solutions are accepted.
23. Examination simulation supports time limits and restrictions.
24. Examination sessions recover from supported interruptions.
25. The platform tracks theoretical and practical mastery separately.
26. Learning metrics and memory metrics are persisted.
27. Learners receive personalized study plans.
28. Readiness indicators explain their evidence and limitations.
29. Agent orchestration supports durable workflows.
30. Agents use typed and authorized tools.
31. MCP integrations enforce authorization.
32. Agent memory is persisted in PostgreSQL.
33. Agents can generate editable diagrams.
34. Agents can generate flashcards.
35. Agents can produce educational content drafts.
36. Agents can prepare reproducible laboratory drafts.
37. Agent-generated content requires appropriate validation.
38. Strict examination mode prevents unauthorized assistance.
39. The platform works without AI.
40. Cross-tenant relational access is prevented.
41. Cross-tenant graph access is prevented.
42. Cross-tenant vector access is prevented.
43. Database jobs survive restarts.
44. Agent workflows survive restarts.
45. PostgreSQL backup and restoration are tested.
46. Laboratory cleanup is reliable.
47. Operational metrics are available.
48. Security-sensitive features have automated tests.
49. AWS and public examination reference packages validate domain independence.
50. Additional learning domains can be introduced without modifying the universal core when existing capabilities are sufficient.

---

# 51. Scientific and Technical Foundations

Use authoritative technical documentation and educational research.

Evaluate and reference:

## Learning Science

- Dunlosky et al., Improving Students' Learning With Effective Learning Techniques.
- Cepeda et al., Distributed Practice in Verbal Recall Tasks.
- Roediger and Karpicke, Test-Enhanced Learning.
- Ebbinghaus, Memory and Forgetting.
- Cognitive Load Theory.
- Dual Coding Theory.
- Retrieval Practice.
- Mastery Learning.
- Deliberate Practice.
- Make It Stick.
- Bayesian Knowledge Tracing.
- Item Response Theory.

## Memory Algorithms

https://open-spaced-repetition.github.io/

https://github.com/open-spaced-repetition/fsrs-rs

## Cloud Native

https://github.com/cncf/curriculum

https://kubernetes.io/docs/

https://training.linuxfoundation.org/

https://falco.org/docs/

https://trivy.dev/

## AWS

https://docs.aws.amazon.com/

https://docs.aws.amazon.com/aws-certification/latest/examguides/

https://docs.aws.amazon.com/wellarchitected/

## PostgreSQL

https://www.postgresql.org/docs/

https://age.apache.org/

https://github.com/apache/age

https://github.com/pgvector/pgvector

https://github.com/citusdata/pg_cron

## Rust

https://www.rust-lang.org/

https://book.leptos.dev/

https://docs.rs/

## Visual Editors

https://github.com/excalidraw/excalidraw

https://docs.excalidraw.com/

https://github.com/jgraph/drawio

https://www.drawio.com/docs/reference/embed-mode/

## Agentic AI

https://modelcontextprotocol.io/

https://arxiv.org/abs/2210.03629

https://arxiv.org/abs/2303.11366

https://arxiv.org/abs/2005.11401

https://github.com/microsoft/graphrag

Verify current versions, availability, licensing, and applicability before implementation.

Do not adopt research techniques solely because they are popular.

Prefer methods supported by empirical evidence and measurable outcomes.

---

# 52. Final Implementation Directive

Begin by analyzing the existing repository, if one exists.

Understand its architecture, conventions, dependencies, naming patterns, existing functionality, and technical constraints.

If the project is empty, establish the architectural foundation using the requirements in this specification.

Do not start by implementing every module simultaneously.

First produce an architecture, dependency graph, threat model, technical validation plan, and prioritized implementation backlog.

Then implement the platform incrementally through complete vertical slices.

The first meaningful vertical slice should allow a learner to:

1. Select the CKS program.
2. Open a verified curriculum topic.
3. Study comprehensive theoretical material.
4. View educational diagrams.
5. Consult official references.
6. Create contextual notes.
7. Create an Excalidraw diagram.
8. Create a Draw.io diagram.
9. Generate or create flashcards.
10. Review flashcards using FSRS.
11. Launch an isolated practical laboratory.
12. Execute real commands.
13. Submit the laboratory.
14. Receive deterministic assessment results.
15. Analyze mistakes.
16. Update learning metrics.
17. Receive an evidence-based next-study recommendation.
18. Recover all durable learning artifacts from PostgreSQL.

Subsequent vertical slices must expand these capabilities without compromising architecture, security, or data consistency.

Use the strongest available engineering practices.

Do not optimize prematurely.

Do not introduce unnecessary infrastructure.

Do not couple domain engines to specific certifications.

Do not introduce unnecessary agent autonomy.

Do not substitute generated content for verified educational material.

Prioritize:

- Correctness.
- Security.
- Educational quality.
- Reproducibility.
- Performance.
- Maintainability.
- Extensibility.
- Data consistency.
- Operational simplicity.
- Privacy.
- Measurable learning outcomes.

The final product must be a universal agentic educational operating system that integrates knowledge acquisition, visual thinking, practical execution, competency assessment, memory retention, examination simulation, and personalized learning.

Its fundamental learning cycle must be:

Learn → Visualize → Annotate → Practice → Assess → Remember → Diagnose → Adapt → Repeat.

Rust is the implementation foundation.

PostgreSQL is the multimodel persistence foundation.

Apache AGE is the graph intelligence foundation.

pgvector is the semantic retrieval foundation.

FSRS is the adaptive memory foundation.

Excalidraw and Draw.io are the visual thinking foundation.

Deterministic assessments are the competency evidence foundation.

Agentic AI is the intelligent orchestration layer.

CKS is the first learning program, not the architectural boundary.

Build the platform accordingly.
