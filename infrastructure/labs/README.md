# Container laboratory discovery

The discovery implementation has two verification paths: a provider-only CLI drill and the durable web/worker flow. Both require a Linux-container Docker engine and the pinned `alpine@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf` image to be present locally. Provisioning never pulls an image.

## Provider drill

Install `jq`, then run the repeatable provider acceptance from the repository root:

```sh
infrastructure/labs/verify.sh
```

For manual inspection, the trusted operator CLI exposes the same provider directly:

```sh
cargo build --locked -p learning-lab
scenario=content/programs/cncf/cks/labs/binary-integrity.json
lab=$(target/debug/learning-lab launch "$scenario" 900)
target/debug/learning-lab connect "$lab"
target/debug/learning-lab assess "$lab" "$scenario"
target/debug/learning-lab destroy "$lab"
```

The CLI process has access to Docker and is not exposed to the learner. `connect` opens a shell as UID 10001 in the attempt's persistent `/work` volume, so a later invocation reconnects to the same files while the container exists.

The first scenario is an unpublished exercise mapped to setup-5. It asks the learner to compare two synthetic release artifacts with a supplied SHA-256 digest. The exercise assumes the reference was delivered through a trusted channel. The external Rust grader reads regular output files through the Docker archive API and compares their content with the scenario's trusted fixture. A hash of the loaded scenario bytes binds provisioning and evaluation to the same definition.

The provider drill checks read-only fixtures, the learner UID, dropped capabilities, no-new-privileges, CPU, memory and PID limits, and the absence of global addresses and a default route. The output directory is an anonymous, size-limited RAM-backed volume that Docker can inspect outside the learner process. The immutable root filesystem contains neither the hidden rubric nor the host control socket.

On ARM64 Docker Engine 29.9.3 the drill observed scores of 0, 70, 100, 30 and 100. A symbolic link failed the file-content criterion. Two different shell approaches produced full credit. A five-second runtime expired and Docker automatically removed it without leaving the launch process active.

## Supervised Kubernetes authorization drill

Use local Docker, Kind 0.33.0 and compatible `kubectl`. The verifier also uses `jq`, OpenSSL and GNU `timeout`. Preload the Kind v1.37.0 node image at the digest pinned in the provider. The verification is opt-in and creates a new disposable cluster on a trusted test host. [Provider decision](../../docs/adr/0011-kubernetes-authorization-laboratory.md)

```sh
cargo build --locked -p kind-rbac-lab
infrastructure/labs/verify-kind-rbac.sh
```

For a single policy, use the scoped-role scenario and a JSON document with `rules`. Each rule names `resources` from `configmaps`, `secrets`, and `pods`, and `verbs` from `get`, `list`, `watch`, and `create`. The operator supplies UTF-8 JSON files. The adapter controls object identity, namespace, API group and subject. [`namespace-configmap-reader.json`](../../content/programs/cncf/cks/labs/namespace-configmap-reader.json)

```json
{"rules":[{"resources":["configmaps"],"verbs":["get","list"]}]}
```

```sh
cargo build --locked -p kind-rbac-lab
target/debug/kind-rbac-lab content/programs/cncf/cks/labs/namespace-configmap-reader.json policy.json
```

The operator command submits the policy to a real Kubernetes Role and queries the authorizer as the assigned service account. The report includes exact input digests, object revisions, observed permissions and a grade. It publishes the report after the fixture cluster is removed. The scope of this drill is the authorized actions in its matrix. Admission and running workloads require separate checks. [Authorization review API](https://kubernetes.io/docs/reference/kubernetes-api/definitions/subject-access-review-v1-authorization/)

The administrative kubeconfig belongs to the operator process. The discovery CLI runs without learner credentials, learner shell access or durable attempts. The Kind host and its Docker network require separate qualification for learner workloads. Durable placement, host-loss cleanup, browser admission and full scenario approval remain open.

On 2026-11-30, Docker on ARM64 ran Kind 0.33.0 with Kubernetes 1.37.0. The empty policy earned 0/100, get-only earned 50/100, grouped and split get/list policies each earned 100/100, and adding watch or Secret reads reduced the grade to 80/100. Returning to the empty policy removed every grant in the exercise matrix. The harness matched all 24 observations per policy, confirmed the loopback API binding and verified removal of the exact cluster and node. It also kept the supplied sentinel kubeconfig unchanged. A separate injected `kubectl` failure after launch removed the named cluster and left the grade output empty.

### Durable supervised capture and grading

Apply migration `0081_supervised_kubernetes_attempts.sql` and roll ordinary lab workers forward before admitting supervised attempts. Use a PostgreSQL database with an approved lesson edition and the compatible `kubernetes-scoped-role/v1` scenario saved as a draft for that edition's objective. Enable the exact draft revision through the operator profile. Provision separate database logins for request, capture and grade. The operator request needs the learner's scoped session token. Capture runs on the trusted Kind host. The grade worker needs a PostgreSQL connection and the compiled Rust evaluator.

As the database owner, record the profile for the reviewed supervised fixture. The digest binds this operator decision to the canonical JSONB representation of the revision.

```sql
INSERT INTO simulation.supervised_kubernetes_profile(scenario_id,scenario_fingerprint)
SELECT id,public.digest(specification::text,'sha256')
FROM simulation.scenario WHERE id=:'scenario_uuid'::uuid;
```

```sql
GRANT USAGE ON SCHEMA simulation TO supervised_request, supervised_capture, supervised_grade;
GRANT EXECUTE ON FUNCTION simulation.request_supervised_kubernetes_lab(text,uuid,uuid,uuid,jsonb)
    TO supervised_request;
GRANT EXECUTE ON FUNCTION simulation.claim_supervised_kubernetes_capture(),
    simulation.seal_supervised_kubernetes_lab(uuid,uuid,jsonb),
    simulation.defer_supervised_kubernetes_capture(uuid,uuid) TO supervised_capture;
GRANT EXECUTE ON FUNCTION simulation.claim_supervised_kubernetes_grade(),
    simulation.complete_supervised_kubernetes_lab(uuid,uuid,jsonb),
    simulation.defer_supervised_kubernetes_grade(uuid,uuid) TO supervised_grade;
```

Set `DATABASE_URL` to the matching login for each invocation. Set `MATRIX_SESSION_TOKEN` for the request process. Use the same attempt UUID and policy for an exact retry.

```sh
cargo build --locked -p lab-worker
target/debug/lab-worker --request-kubernetes "$ATTEMPT_UUID" "$EDITION_UUID" "$SCENARIO_UUID" policy.json
target/debug/lab-worker --kubernetes-capture-once
target/debug/lab-worker --kubernetes-grade-once
```

Use `--kubernetes-capture-loop` and `--kubernetes-grade-loop` for supervised polling. Only the capture process has Docker access. Persisted evidence can be graded after expiration when capture was accepted before the deadline. Capture with unconfirmed runtime cleanup leaves the strict-exam fence in place for operator investigation. Host-loss recovery and public learner admission require separate qualification. [Practical submissions](../../docs/architecture/lab-submissions.md#supervised-kubernetes-policy-attempts)

Run the integration drill with the PostgreSQL 17.12 image, `psql` and the Kind prerequisites above.

```sh
infrastructure/labs/verify-kind-durable.sh
```

On 2026-11-30, separate restricted logins registered an owned attempt, captured 24 authorization observations in real Kind and sealed the evidence after verifying cluster removal. The harness expired the attempt after sealing and restarted PostgreSQL on the same volume. A fresh grade worker with an empty executable search path scored the stored result 100/100. Evidence and result remained unchanged on retry. A foreign learner could not read the result, and an expired capture lease could not acknowledge work.

The provider foreign key and submission guard rejected direct Kubernetes writes from a legacy insert-only role. The container browser regression verified that the same class of restricted role could still submit container evidence.

## Seeded integrity troubleshooting

The CKS staging-integrity draft places two files in the learner's writable `/work` before admitting the attempt. In one variant the release bytes are stale and the recorded digest is current. In the other the bytes are current and the digest is stale. The read-only inputs provide synthetic candidates and an independent trusted digest. The learner diagnoses the inconsistency and repairs both regular files. The existing artifact-integrity rubric checks the resulting state. [Scenario draft](../../content/programs/cncf/cks/labs/staging-integrity-troubleshooting.json)

An optional `troubleshooting.variants` declaration lists two to eight ordered variants. Each variant names only rubric paths and known input fixtures. The supported material transformations are `bytes` and `sha256`, with the digest written as lowercase hexadecimal and a newline. The loader uses the existing evaluator to validate the prescribed starting score and rejects equivalent initial states and full-score starting states. Unassigned rubric paths start absent. The attempt UUID interpreted as an unsigned 128-bit number selects the variant by modulo over the authored order. The copied attempt specification preserves that order for replay.

The provider writes staged files as learner UID 10001. It verifies the scratch write digest before atomically replacing each entry, then checks the actual staged state through the bounded Docker archive reader. A protected marker binds readiness to the exact attempt, specification and selected variant. Publication of the marker and staged-file replacement use the same guest filesystem lock. A delayed initializer checks the marker under that lock before replacing a file. The learner can write in `/work`. The provider UID owns the lock and marker in `/input`. A later reconciliation leaves repaired files in place.

Run both fixed-seed variations, alternatives, partial and incorrect results, and runtime and volume cleanup with the pinned local image:

```sh
infrastructure/labs/verify-troubleshooting.sh
cargo test --locked -p learning-lab tests::real_engine_recovers_seed_and_blocks_a_late_initialization_write -- --ignored --exact
VERIFY_TROUBLESHOOTING=1 infrastructure/web/verify.sh
VERIFY_TROUBLESHOOTING=1 VERIFY_LAB_TERMINAL=1 infrastructure/web/verify.sh
```

The provider CLI accepts an optional `ATTEMPT_UUID` after the launch TTL for reproduction on the operator's isolated engine. The browser harness uses separate fixture review and publication gates in a disposable database. The terminal flag also registers the exact scenario fingerprint and routes the repair through the browser terminal. The authored exercise remains a draft pending independent editorial review and deployment qualification.

On 2026-11-30, the Docker drill checked initial scores of 30 and 70, a wrong solution at 0, two valid solutions at 100, and removal of each runtime and volume. The real-engine recovery check held the guest lock during an incomplete initialization and confirmed that the runtime remained available for a successful retry. It then checked that a delayed staging write left a completed repair intact. Chromium diagnosed the 70-point variant through the integrated terminal, recovered the same runtime and recipe after a catalog edit, and showed the durable 100-point result after runtime removal. [Browser fixture](../../tests/browser/troubleshooting.mjs)

## Qualify a scenario revision

Import a scenario package with the catalog CLI to create pending drafts and enqueue their tests. Run `infrastructure/labs/verify-scenario-package.sh` with the pinned PostgreSQL fixture image, the local Alpine lab image, jq and Node to verify both CKS integrity exercises through import, grading and independent review. The drill uses separate database logins and a disposable database. [Package import](../../docs/content-authoring/import.md#import-a-laboratory-scenario-package)

Use legacy adoption for an existing artifact-integrity scenario that needs to retain its UUID and existing attempts. Adoption temporarily suspends new starts until qualification and a new editorial review. Run `infrastructure/labs/verify-legacy-scenario-adoption.sh` to exercise existing-attempt replay, concurrent admission, Docker qualification and release under restricted roles. [Legacy adoption](../../docs/content-authoring/import.md#adopt-a-legacy-laboratory-scenario)

Build `lab-worker` on the execution host after applying migrations `0078_scenario_qualification.sql` and `0079_scenario_qualification_queue.sql`. Use the same pinned Docker image as the learner provider and keep the laboratory reaper active. Give the qualification login schema usage and execution on the three worker functions.

```sql
GRANT USAGE ON SCHEMA simulation TO scenario_qualification_worker;
GRANT EXECUTE ON FUNCTION simulation.claim_scenario_qualification(uuid),
    simulation.finish_scenario_qualification(uuid,uuid,jsonb),
    simulation.fail_scenario_qualification(uuid,uuid,text) TO scenario_qualification_worker;
```

Set `DATABASE_URL` to this login's connection string. Run the qualification worker under the host supervisor so it starts again after a database connection failure.

```sh
cargo build --locked -p lab-worker
target/debug/lab-worker --qualification-loop
```

Saving a new draft enqueues it. `--qualification-once` polls once, and `--qualify-scenario REVISION_UUID` can claim a specific available job using the same lease. The migration removes explicit grants on the previous direct qualification functions. The database also rejects unleased results from non-owner sessions. Roll the worker credentials and binary forward together. The loop handles SIGTERM with or without metrics export.

Each case provisions a fresh runtime. A passing report records initial and wrong outcomes, partial credit where the rubric supports it, reference and alternative success, isolation, and verified container and volume cleanup. The execution deadline is five minutes. A second worker can recover the job when its six-minute lease expires. Automatic attempts are capped at three. The host reaper handles containers left behind when a process stops. The qualification credential belongs on the execution host. Keep it separate from web, reviewer, terminal and learner-attempt roles.

A `kubernetes-task/v1` revision is qualified differently ([ADR 0018](../../docs/adr/0018-kubernetes-task-attempts-on-kind.md)). The worker runs the same verification as `kind-task-lab verify`: a disposable kind cluster with the pinned node image, the setup scoring below 50, the reference solution scoring 100, and the cluster always deleted. The execution host therefore also needs kind v0.33.0 and the pinned node image. The run budget is 14 minutes and the lease 15 minutes. PostgreSQL accepts the report only when its checks, points and scores agree with the stored document.

After resolving an environmental failure, an operator can requeue the same eligible revision through a privileged PostgreSQL connection. The worker login has no grant for this recovery operation.

```sql
SELECT simulation.retry_scenario_qualification(:'revision_uuid'::uuid);
```

An independent reviewer must approve a new revision after qualification. A previously approved browser revision placed on hold by the migration regains its earlier availability after the worker qualifies it. Setting `simulation.scenario.approved` to false while the revision is held cancels the hold and keeps it withdrawn. [Scenario studio](../../docs/architecture/scenario-studio.md)

## Kubernetes task attempts

Learner attempts of `kubernetes-task/v1` laboratories run on one kind cluster each ([ADR 0018](../../docs/adr/0018-kubernetes-task-attempts-on-kind.md)). Run them in a separate process on the execution host, next to the container worker:

```sh
docker build -t matrix-kubectl:1.37.0 infrastructure/labs/kubectl
DATABASE_URL=... LAB_HOST_ID=... target/debug/lab-worker --kubernetes-tasks-loop
```

The host needs Docker, kind v0.33.0 and the pinned node image. `MATRIX_KIND_CLUSTER_LIMIT` (default 4) caps concurrent clusters; each one-node cluster uses roughly 600 MB of memory. `MATRIX_KIND_TRUSTED_LEARNERS=1` allows tasks with `access: cluster-admin`, which give the learner control of the cluster's nodes. Set it only where learners are trusted. The terminal joins only the attempt's Docker network, so publish host services on loopback only. `lab-reaper` also removes expired `matrix-kterm-` terminals; the worker removes clusters and networks.

Run `infrastructure/labs/verify-kubernetes-task.sh` to verify import, kind qualification, review, a learner attempt solved through the terminal, grading and cleanup.

## Durable attempt workflow

Migration `0011_laboratories.sql` adds approved scenarios and PostgreSQL-backed attempts. Each attempt stores its tenant and learner, an immutable copy of the scenario specification, lifecycle state, deadline, retry schedule, criterion result and cleanup timestamp. Database-scoped views expose only the current tenant and learner. Launch uses a request UUID for safe form retries and enforces at most two unexpired active attempts for that owner.

The lab worker claims one attempt at a time with a PostgreSQL advisory lock. For a queued or interrupted provisioning attempt, it reconciles the deterministic `matrix-lab-<attempt UUID>` container. If the container already exists with the matching scenario fingerprint, the worker reuses it instead of creating a second runtime. Provisioning and assessment failures use bounded exponential delay; repeated terminal-operation failures mark the attempt failed. A worker crash releases its advisory lock, and a later worker resumes from the stored state.

The authenticated lesson UI lists approved labs and the owner's latest attempts. Submission is accepted only for that owner, from a ready and unexpired attempt; retries while assessing or after completion are idempotent. The submit request moves the attempt to `capturing`. The worker pauses the container, records a bounded evidence manifest and atomically transitions to `assessing`. A later worker grades the immutable PostgreSQL submission even after runtime deletion or expiry. A later worker tick removes completed, failed or expired containers and records `cleaned_at`; failed cleanup remains eligible for retry.

An operator can also connect to a worker-provisioned attempt using its UUID:

```sh
target/debug/learning-lab connect ATTEMPT_UUID
```

## Browser and recovery acceptance

First complete the browser build prerequisites in [the web experiment runbook](../web/README.md). The harness also needs Docker access and the pinned Alpine image. Run the full lab path with:

```sh
VERIFY_LABS=1 infrastructure/web/verify.sh
```

This opt-in path builds `learning-lab` and `lab-worker`, installs an approved synthetic scenario in the temporary database, and runs `tests/browser/labs.mjs`. The test launches through the Portuguese learner UI, repeats the launch request without duplicating the attempt, proves a second owner receives 404, and advances the worker one durable step at a time. It then simulates a crash checkpoint by returning a ready attempt to `provisioning`, verifies reconciliation keeps the same Docker container, writes a partial solution through `learning-lab connect`, submits through the browser, and verifies a sealed score of 70/100, persisted completion and container cleanup.

The provider remains a discovery implementation. Learner release requires fleet-wide admission control and resource accounting, deployed isolation and network-policy qualification, guest process cleanup verification, and operational metrics with alerting.

### Submission recovery and host cleanup

Migration `0013_lab_evidence.sql` stores an insert-only manifest for each accepted submission. The browser drill deletes the runtime after the capture transaction commits, advances the deadline into the past and runs the assessor again. The learner receives the same 70/100 from PostgreSQL. A submission still in the capture queue can expire before the worker seals it.

New provider containers carry immutable labels for the attempt UUID and absolute deadline. The host-side reaper uses Docker on the execution host, independently of the database and lab worker. Run the reaper under a host supervisor, including on machines where the worker and Docker Engine restart independently. Older containers need to drain before relying on label-based cleanup. Host or engine downtime delays physical cleanup until recovery.

Run `infrastructure/labs/verify-reaper.sh` on a test Docker daemon to exercise absolute expiry with no worker or PostgreSQL connection. The fixture checks the paused container, its anonymous volume, an unexpired attempt, a deliberately misnamed container and an idempotent second sweep. Set `LAB_REAPER_TEST_DOCKER_CONTEXT` to select a dedicated test context.

The [systemd service](systemd/matrix-lab-reaper.service) and [timer](systemd/matrix-lab-reaper.timer) are deployment samples for a Linux execution host. The service runs `lab-reaper --once` against the local Docker socket. Build the binary with `cargo build --release --locked -p learning-lab --bin lab-reaper`. Place it at the path in `ExecStart` when deploying those units. Check the service exit status and alert on failed or missed timer runs.

### Terminal registration and tickets

The lab worker can register a verified runtime before marking it ready. Set
`LAB_TERMINAL_REGISTRATION_ENABLED=true` and give the worker a stable UUID in
`LAB_HOST_ID`. Grant the worker execute permission on
`simulation.register_terminal_runtime(uuid,uuid,text,bytea)`. A deployment
administrator selects eligible exact scenario fingerprints in
`simulation.terminal_profile`. The worker validates the real Docker runtime
before registration. A retry preserves the registered generation for the same
host and immutable container ID.

For a local drill, build the lab worker and web application and run
`VERIFY_TERMINAL_TICKETS=1 infrastructure/web/verify.sh`. The harness enables
the HTTP ticket route separately using `LAB_TERMINAL_TICKETS_ENABLED=true`
and an exact configured origin. It enables loopback HTTP explicitly via
`LAB_TERMINAL_ALLOW_LOOPBACK_HTTP=true`. A deployed HTTPS origin uses
`LAB_TERMINAL_ORIGIN`. The HTTP role needs execute permission on
`simulation.issue_terminal_ticket(text,uuid,bytea,text)` and has no runtime
registration grant.

### Browser terminal discovery

The opt-in terminal uses two Rust processes. The gateway upgrades a browser WebSocket and forwards bounded frames over a local Unix socket. It requires an exact configured origin and validates the broker's operating-system UID before sending the ticket. The broker checks the gateway UID, consumes the single-use capability in PostgreSQL and opens a fixed non-root shell in the registered runtime. The broker renews the database writer lease while attached. The learner's web session cookie stays on application requests.

Build the native and WebAssembly assets and run the discovery gate. It starts PostgreSQL, the web application, gateway and broker, and routes requests through one loopback origin.

```sh
cargo build --locked -p learning-server -p catalog-check
cargo build --release --locked -p learning-web --target wasm32-unknown-unknown --features hydrate
wasm-bindgen --target web --remove-name-section --out-dir target/site/pkg target/wasm32-unknown-unknown/release/learning_web.wasm
VERIFY_LAB_TERMINAL=1 infrastructure/web/verify.sh
```

On 2026-11-30, Chromium 159.0.8154.6 on macOS ARM64 drove the Portuguese lab interface, entered the solution through the terminal and received 100/100. Markup from standard output rendered as plain text. The same run checked cross-origin and foreign-owner ticket denial, active-writer exclusion and runtime cleanup. The Docker Engine 29.9.3 PTY drill separately confirmed UID and GID 10001, the `/work` directory, resize to 100 columns by 30 rows and closed-transport rejection. The release WASM module measured 4,611,743 bytes uncompressed and 600,122 with local gzip. [Browser test](../../tests/browser/lab-terminal.mjs)

The reconnection drill cut the live tunnel and held the automatic ticket request until a detached process produced output. After the new ticket was issued, Chromium replayed the output exactly once and confirmed the original shell process ID and exported variable. Submission in another tab still blocked a late terminal write and preserved the 100/100 grade. The release WASM module for this run measured 4,617,793 bytes uncompressed and 608,361 with local gzip. [Reconnection drill](../../tests/browser/lab-terminal.mjs)

With `VERIFY_TERMINAL_METRICS=1`, the same drill verified PostgreSQL observations from the gateway and broker after graceful shutdown. The broker reported one fresh attachment and one retained-shell resume. The gateway reported 575 input and 134 output forwards. Both local forwarding p95 bounds were 5 ms in this run. Deployed end-to-end latency and active socket utilization remain to be measured. [Terminal metrics](../telemetry/README.md#laboratory-terminal)

```sh
cargo test --locked -p learning-lab pty::tests::real_engine_fixed_shell_smoke -- --ignored --exact
```

| Process | Terminal configuration |
| --- | --- |
| Web application | `LAB_TERMINAL_TICKETS_ENABLED=true`, `LAB_TERMINAL_BROWSER_ENABLED=true` and `LAB_TERMINAL_ORIGIN` set to the exact public HTTPS origin. Grant ticket issuance to its login. |
| Lab worker | Existing runtime registration, one stable `LAB_HOST_ID` per execution host and the runtime-registration grant. |
| Gateway | Same exact `LAB_TERMINAL_ORIGIN`, loopback `LAB_TERMINAL_GATEWAY_ADDR`, absolute `LAB_TERMINAL_BROKER_SOCKET` and expected `LAB_TERMINAL_BROKER_UID`. |
| Broker | Same exact origin and socket, expected `LAB_TERMINAL_GATEWAY_UID`, the worker's `LAB_HOST_ID`, and `LAB_TERMINAL_BROKER_DATABASE_URL` for a dedicated login. Apply migrations through 0054. Grant schema usage and execute on `simulation.consume_terminal_ticket(bytea,text,uuid,uuid)`, `simulation.renew_terminal_lease(uuid,uuid,uuid)`, `simulation.admit_terminal_io(uuid,uuid,uuid)`, `simulation.read_terminal_retention(bytea,uuid,uuid,uuid)` and `simulation.release_terminal_lease(uuid,uuid,uuid)`. |

Route only `/lab-terminal/ws` to the gateway and strip cookies and internal authorization headers there. Use separate OS accounts and a broker-owned socket directory with an operator-controlled group that can connect and cannot replace the socket. Give Docker engine access to the broker and the existing worker. The browser harness runs both terminal processes under the current developer UID and uses `LAB_TERMINAL_ALLOW_LOOPBACK_HTTP=true`. Deployment must qualify these boundaries under separate identities and TLS.

Drain old terminal connections and stop the old broker before applying migration 0053. Upgrade the lab worker before enabling the new broker with the additional grant. Each terminal operation now checks PostgreSQL. A committed submission prevents further operations, and the worker waits for any recorded operation deadline before pausing the container. Run `infrastructure/labs/verify-terminal-submission-race.sh` to verify both database commit orders, capture after the deadline and cleanup of an expired attempt with a stale deadline. Keep synchronous commits enabled for the broker login. Verify authority time behavior and per-operation database cost on the target fleet before enabling learner traffic. [Terminal architecture](../../docs/architecture/lab-terminal.md)

An unexpected transport loss can preserve the shell on the same broker for up to 30 seconds, bounded by the original session and attempt deadlines. The reconnect uses a new ticket and replays available output from the last rendered byte offset. It never resends terminal input. A reconnect after the window or broker restart can start a fresh shell while retaining the working files of a ready attempt. Keep routing an attempt to its registered host and broker. Keep consumed ticket records while their registered attempt can still have a live shell. Docker exec transport closure can leave a guest process running until its limits, the lab seal or container expiry stop it. Host outage handling and load qualification remain release work.
