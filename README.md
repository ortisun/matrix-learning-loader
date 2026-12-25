# Matrix Learning Loader

Study a subject from your own notes or follow a published curriculum. Personal tracks turn cited passages into cards for spaced review. Certification tracks combine bilingual lessons, practice questions, timed exams and graded Kubernetes and Linux laboratories. The daily planner uses recent mistakes and due reviews to suggest what to do next.

## Run locally

`infrastructure/dev/up.sh` builds and starts the platform with persistent data, then prints the sign-in URL (<http://localhost:3330/dev/login>). [Local environment](infrastructure/dev/README.md)

## Study guides

- [Do primeiro documento à revisão · trilhas pessoais, cartões e prática LFCS](docs/study/estudo-pessoal.md)
- [AWS · segurança, dados e machine learning, com prática em Kubernetes e finanças](docs/study/aws.md)
- [CNPI da APIMEC Brasil · análise de investimentos](docs/study/cnpi-apimec.md)
- [Golden Kubestronaut · Kubernetes, cloud native e Linux](docs/study/golden-kubestronaut.md)

## Start here

- [Product requirements and release acceptance criteria](docs/MASTER_PROMPT.md)
- [System architecture, domain ownership and dependency graph](docs/architecture/foundation.md)
- [Architectural decision](docs/adr/0001-foundation.md)
- [Threat model and isolation tests](docs/security/threat-model.md)
- [Validation plan and prioritized backlog](docs/discovery/delivery.md)
- [Container laboratory workflow and verification](infrastructure/labs/README.md)
- [Browser terminal architecture and authority](docs/architecture/lab-terminal.md)
- [Learner interface and responsive browser checks](docs/architecture/learner-interface.md)
- [Flashcards and FSRS scheduling](docs/architecture/memory.md)
- [Theoretical practice and editorial workflow](docs/architecture/theoretical-assessment.md)
- [Practical evidence and next study activity](docs/architecture/practical-record.md)
- [Learner dashboard and recurring mistakes](docs/architecture/learner-evidence.md)
- [Daily study plans and bounded FSRS reviews](docs/architecture/study-plan.md)
- [Self-hosted Excalidraw and Draw.io editors](infrastructure/editors/README.md)
- [Bilingual web application and session isolation experiment](infrastructure/web/README.md)
- [Authorized retrieval architecture](docs/adr/0004-authorized-retrieval.md)
- [PostgreSQL image and recovery drills](infrastructure/postgres/README.md)
- [Import curricula and draft lessons](docs/content-authoring/import.md)
- [CKS source review and coverage status](content/programs/cncf/cks/README.md)

## Run the inventory check

With a Rust toolchain supporting edition 2024, run from the repository root:

```sh
cargo test --workspace --locked
cargo run --locked -p catalog-check -- content/programs/cncf/cks/coverage.json
```

The checker reads a local authoring file and counts structurally valid competency mappings. Use the authoring workflow to import a draft and record its editorial approval before readers can open it.
