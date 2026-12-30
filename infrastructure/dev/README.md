# Local development environment

Run the whole platform on one machine with persistent data.

```sh
infrastructure/dev/up.sh            # build, migrate, refresh content, start everything
infrastructure/dev/up.sh --resume   reuse previously loaded program packages
infrastructure/dev/up.sh --reset    # delete the local database first
```

Open <http://localhost:3330/dev/login> and choose a persona:

| Persona | Role |
|---|---|
| `aluno` | Learner |
| `gestor` | Catalog manager, also a learner |
| `revisor` | Independent content reviewer |

Requirements: Docker, Rust with the `wasm32-unknown-unknown` target, `wasm-bindgen-cli` 0.2.130, Node.js, `jq`, `lsof` and `openssl`. The script builds the PostgreSQL image if it is missing.

Install Poppler with `pdftotext` on the server PATH to import text PDFs. Markdown, plain text and chart CSV work without it. See [personal tracks](../../docs/architecture/tracks.md#personal-subjects).

## Run a second instance

Choose seven consecutive free TCP ports. For example, to keep an existing development server running, start the second one from its own worktree with

```sh
MATRIX_DEV_INSTANCE_PORT=3350 infrastructure/dev/up.sh
```

Open <http://localhost:3350/dev/login> in a separate browser profile or private window. Browsers share cookies across ports on `localhost`, so signing in on a second port can replace the first session.

The base port (1024–65529) sets the proxy, followed by the application, terminal gateway, Excalidraw, Draw.io, BPMN and PostgreSQL in that order. This setting takes precedence over individual port overrides. In the example, Docker resources use the prefix `matrix-dev-3350-` and credentials and logs live in `infrastructure/dev/.state/instances/3350/`. The database volume records its owning directory. Restart with the same variable and worktree to keep studying. Only pass `--reset` with that same variable if you intend to delete that instance’s database. Omitting the variable selects the original environment.

For a faster restart after the first import, run `MATRIX_DEV_INSTANCE_PORT=3350 infrastructure/dev/up.sh --resume`. This still builds the application, checks migration digests, applies new migrations and loads missing programs. It skips reimporting lessons, questions, decks and blueprints for programs already loaded. Omit `--resume` after changing those files.

Run `infrastructure/dev/verify-instance.sh` to test port and resource selection without starting Docker.

## What the script does

- Starts PostgreSQL 17 in the `matrix-dev-postgres` container with the `matrix-dev-data` volume on `127.0.0.1:55432`. Ctrl+C stops the processes and keeps the data.
- Applies only new migrations and records their digests in `dev.applied_migration`. An edited migration stops the script; use `--reset`.
- Creates the `matrix_dev_app` and `matrix_dev_reviewer` logins with every application privilege. They are not superusers, so row-level security applies, but they are **not least privilege**. Use them only locally.
- Creates the `dev` schema with the personas and `dev.issue_session`. Migrations never create it, so the sign-in cannot work against another database.
- Seeds once: the certification packages registered in `up.sh`, including AWS Cloud Practitioner, Security, Data Engineering and Machine Learning Engineering, approved by the reviewer login with the rationale "Local development seed - not editorially reviewed", the two CKS container labs with terminal access and a 20-minute practical exam.
- Adds [three LFCS scenarios](../../content/programs/linux-foundation/lfcs/README.md) to new and existing development databases. They appear in the corresponding lessons and as 20-minute timed practice in each language. Start the browser terminal through the public proxy URL printed by the script.
- Seeds each prerequisite graph revision in `content/programs/*/*/prerequisites/` once: the catalog manager persona drafts it and the reviewer persona approves it with the same rationale, so the knowledge map draws the edges and "Depends on".
- Starts the three drawing editors in containers on their own origin, so sketches and diagrams open in the notebook and lessons: Excalidraw on `127.0.0.1:3340`, Draw.io on `127.0.0.1:3341` and the BPMN 2.0 modeler on `127.0.0.1:3342` (`MATRIX_DEV_EXCALIDRAW_PORT`, `MATRIX_DEV_DRAWIO_PORT` and `MATRIX_DEV_BPMN_PORT` change them). The first start builds the Excalidraw and BPMN images. Ctrl+C removes the containers.
- Starts the server, terminal broker and gateway, laboratory and qualification workers, examination deadline worker and a same-origin proxy. With `MATRIX_AI_API_KEY` set, it also registers the pinned OpenAI snapshot for laboratory drafts, marked as not evaluated, and starts its worker.

The sign-in page exists only when the server runs with `MATRIX_DEV_LOGIN=1` on a loopback address. It sets the normal `__Host-matrix` session cookie, which browsers accept on `http://localhost`. Use `localhost`, not `127.0.0.1`, so the terminal origin matches. Opening any page without a session leads to the sign-in page, which returns to that page afterwards. Requests that do not ask for HTML still receive a 401.

Logs are in `infrastructure/dev/.state/logs/`. Change the public port with `MATRIX_DEV_PORT`.
