# Browser terminal for the integrity lab

The discovery implementation connects the Rust/WASM renderer to a loopback WebSocket gateway and a separate Docker broker. PostgreSQL owns admission of terminal operations and the transition to capture. The broker can hold a detached shell in memory for a brief reconnect on the same host. A new connection still obtains a new ticket and writer lease. [Discovery runbook](../../infrastructure/labs/README.md#browser-terminal-discovery) · [Boundary decision](../adr/0003-lab-terminal-boundaries.md)

## Scope and existing behavior

Expose one authenticated, reconnectable POSIX shell for the existing synthetic binary-integrity exercise. Keep the current pinned container image, no network, unprivileged learner UID, read-only root and external Rust grader. No root shell, SSH server, port forwarding, arbitrary runtime selection, file transfer, package installation, multiple terminals or privileged CKS environment is included. Those need separate provider and isolation decisions; the container boundary is not a claim of isolation equivalent to a disposable VM.

The [provider](../../providers/container/src/pty.rs) starts `/bin/sh` as `10001:10001` in `/work`. The [lab migration](../../migrations/0011_laboratories.sql) defines owned attempts, a two-active-attempt limit and a fixed `expires_at`. The [worker](../../workers/lab/src/main.rs) retries provisioning, pauses the container before grading, records results and cleans up. The [terminal browser drill](../../tests/browser/lab-terminal.mjs) exercises the learner's terminal input and grader separately from the operator CLI fixture.

The first-party controller, gateway, broker and terminal core remain Rust; the client runs in the existing Leptos/WASM application. PostgreSQL remains the only durable authority. These choices follow [the foundation](foundation.md) and [the master requirements](../MASTER_PROMPT.md), sections 3.1, 20 and 42.

## Trust boundaries

```mermaid
flowchart LR
    Browser[Leptos Rust/WASM terminal] -->|HTTPS session + CSRF| API[Axum application]
    Browser -->|Same-origin WSS + single-use ticket| Gateway[Unprivileged Rust gateway]
    API --> PG[(PostgreSQL authority)]
    Gateway -->|Narrow authenticated RPC| Control[Terminal authorization service]
    Control --> PG
    Gateway -->|Leased PTY stream| Broker[Trusted scoped runtime broker]
    Worker[Lab worker] --> PG
    Worker --> Broker
    Broker -->|Local engine API| Engine[Docker engine]
    Engine --> Guest[No-network learner container]
```

Route a dedicated path on the application origin to a separate gateway process. Same origin simplifies browser policy and keeps operating-system privileges separate. Scope the Docker socket, Docker group membership, host execution, grader credentials and scenario rubrics to their owning services. The gateway's runtime links are limited to the authorization service and broker. Use mutually authenticated TLS, or local Unix sockets with peer credentials and explicit filesystem permissions for a single-host drill. The optional database login is scoped to aggregate telemetry ingestion.

Only the trusted broker/provider side can contact the engine. Its terminal interface accepts an opaque authorized handle and bounded input/resize/detach operations. It never accepts a container name, engine URL, command, UID, mount, environment map or Docker option from the browser or gateway. Resolve attempt to runtime inside the broker, verify provider ownership, scenario fingerprint and runtime generation, and execute the fixed `/bin/sh`, UID and working directory. A new runtime generation invalidates all existing terminal handles even if an attempt UUID is reused operationally.

Use a typed engine exec/resize interface behind the provider rather than feeding terminal bytes into a host command string. The PTY sits in the learner container; the gateway does not run a host shell. Keep management transport outside the guest network namespace. Creating a terminal must not add a network interface, publish a port or mount a control socket into the guest.

## Authorization and public contract

Opening the lab page does not create a shell. The learner activates **Connect terminal**, then the Rust client requests a capability using the existing authenticated session. All responses below, including errors, are `Cache-Control: private, no-store`.

| Interface | Input | Output and behavior |
|---|---|---|
| `POST /api/lab-attempts/{attempt_id}/terminal-tickets` | JSON `{ "csrf": "…" }`; existing session cookie | `201` with `{ "ticket": "…", "ticket_expires_at": "RFC3339 UTC", "attempt_expires_at": "RFC3339 UTC", "websocket_path": "/lab-terminal/ws", "protocol": "matrix-terminal.v1" }`. No runtime identifier is returned. |
| `GET /lab-terminal/ws` | WebSocket upgrade with exact permitted `Origin`, protocol `matrix-terminal.v1` | An unauthenticated socket only. First bounded frame must authenticate within five seconds; no PTY exists before success. |
| First socket frame | `{ "type": "authenticate", "ticket": "…", "resume": null }`; optional resume cursor described below | Atomically consume the ticket and obtain the only writer lease for this attempt, or close without attaching. Reply `attached` with a new connection ID, terminal generation and absolute expiry. |
| Attached socket | Input bytes, bounded resize or explicit detach | Output bytes and typed status frames; no arbitrary RPC or browser-selected operation. |

Use a cryptographically random 256-bit opaque ticket and store only its hash. Ticket lifetime is at most 30 seconds and is additionally bounded by the session and attempt deadlines. Store the owning tenant, learner, session reference, attempt, runtime generation, capability generation, permitted origin, issue/expiry times and consumed/revoked times. The session reference stays internal; it is not the raw session token. The new database functions must check the still-live session and membership without granting gateway or application roles access to session token hashes.

Issue and consume through narrow database functions with explicit grants and a fixed `search_path`. Resolve the caller from the current session as `notebook::scoped` does; never accept tenant or learner IDs from request data. Both issuance and consumption require the owned attempt to be `ready`, unexpired and backed by the registered runtime generation. Serialize ticket consumption, writer allocation and generation revocation per attempt. A replayed ticket must fail even on a different gateway instance. A failed/lost handshake needs a fresh ticket.

After attachment, the authorization service renews a ten-second writer lease every five seconds. Each renewal checks the original session, membership, attempt state, generation and all deadlines. The broker checks the lease before each input/resize operation and receives prompt revocation notifications; notifications accelerate denial but are not the sole correctness mechanism. Failure to renew closes input and detaches the connection by the existing lease deadline. Known session and attempt expiry must be enforced at their deadline, without waiting for the next poll. Derive conservative local monotonic deadlines from authority time, accounting for measured transport delay and permitted clock skew; refuse admission if the deadline cannot be established safely. Explicit revocation is enforced within ten seconds even if a notification is lost. Never continue under a cached authorization decision after that bound.

For HTTP errors use one typed envelope, `{ "error": { "code": "…", "message": "…" } }`. Return `400` for malformed requests, `401` for no live session, `403` for origin/CSRF failure, `404` for absent or foreign attempts, `409` for an owned attempt that is not ready or already has an attached writer, `429` for quota/rate limits and `503` for authority/runtime unavailability. Do not reveal foreign attempt state or engine errors. After upgrade use typed close reasons with no secrets: authorization failure (`4401`), unavailable/not-ready (`4409`), attempt expiry (`4410`), invalid frame (`1008`) and temporary service failure (`1011`). Clients must not depend on error prose.

## Origin, CSRF and transport

Require HTTPS/WSS in deployed environments. The session cookie must remain host-only, `Secure`, `HttpOnly` and `SameSite`; use the existing `__Host-matrix` name with `Path=/`. Test loopback HTTP only through an explicit development configuration that cannot become a production wildcard.

Protect ticket creation with a constant-time comparison against a session-derived CSRF value scoped to `terminal/{attempt_id}`. Require `application/json`, enforce a small body limit and compare the request `Origin` to an explicitly configured application origin, including scheme and port. The WebSocket gateway independently performs the same exact-origin check before upgrading; reject missing, `null`, suffix-matched and unconfigured origins. Do not derive the allowed origin from untrusted `Host` or forwarded headers. Configure proxy trust explicitly and strip client-supplied internal authorization headers.

Browser WebSockets require application-level origin validation; ordinary CORS configuration does not authorize a socket. Origin can be forged by a non-browser client, so it supplements the ticket rather than authenticating the caller. These distinctions follow the [WebSocket protocol](https://www.rfc-editor.org/rfc/rfc6455.html#section-10.2) and [MDN server guidance](https://developer.mozilla.org/en-US/docs/Web/API/WebSockets_API/Writing_WebSocket_servers).

Send the capability only in the first socket frame. Never put it in a URL, query string, WebSocket subprotocol, access log, HTML bootstrap state or browser storage. Strip cookies before the reverse proxy forwards the WebSocket request to the gateway; the gateway uses the capability instead of the application's session cookie. Reject redirects and caller-provided socket destinations. Disable WebSocket compression initially and do not log handshake or frame bodies.

## Attempt and connection states

Retain the existing attempt vocabulary; terminal connectivity is a separate state machine.

| Attempt state | Terminal rule | Transition owner |
|---|---|---|
| `queued`, `provisioning` | No ticket and no PTY | Worker provisions and records `ready`, or records `failed`/`expired`. |
| `ready` | At most one attached writer; short disconnected grace is allowed | Current owner may request submission; fixed deadline may expire. |
| `capturing` | Revoke tickets and writer leases and close the input gate | Worker freezes the runtime, captures evidence and commits the snapshot. |
| `assessing` | No attachment. The captured snapshot is durable. | Worker grades the PostgreSQL snapshot. |
| `completed` | No attachment; show stored result | Worker cleans the runtime idempotently. |
| `expired`, `failed` | No attachment; explain state | Reaper/worker removes runtime and terminal resources idempotently. |

Migration 0053 requires a fresh PostgreSQL admission for each PTY attachment, input frame and resize. The admission uses the existing attempt row lock and eligibility checks and records the latest operation deadline on the attempt. Each single-use admission lasts at most one second and is bounded by the known authority deadlines. The broker measures elapsed time on a monotonic clock sampled before the query and stops on denial or timeout. The database transaction ends before the provider call. [Admission and capture constraint](../../migrations/0053_terminal_submission_gate.sql) · [PostgreSQL row locks](https://www.postgresql.org/docs/17/explicit-locking.html#LOCKING-ROWS)

The submit transaction acquires the same row lock, changes `ready` to `capturing` and revokes the ticket and writer lease. The committed transition prevents an old connection from obtaining another admission. The latest admitted deadline remains durable after revocation. The worker waits for it before pausing Docker, including on a fresh process, and checks the deadline again before recording sealed evidence. The evidence insert rejects a seal timestamp earlier than the recorded deadline. An idle connection can remain visible in another tab until its renewal detects the transition. This delay grants no additional terminal operations. [Race verification](../../infrastructure/labs/verify-terminal-submission-race.sh) · [Docker pause](https://docs.docker.com/reference/cli/docker/container/pause/)

Submission means the files frozen when the seal completes. It does not promise a snapshot at the instant the learner clicks Submit: an already accepted command or background process may run until the container freezes. The interface must disable input immediately after the submit response and display **Preparing submission** before the sealed evidence commits. A retry reuses the same sealed attempt and cannot unpause it or produce a second result. If sealing cannot be confirmed, do not grade live files. Terminal closure alone is insufficient because background processes may still write.

Keep `expires_at` fixed from attempt creation. Ticket renewal, reconnect and activity share that ceiling. The existing label-based host reaper removes overdue runtimes, including paused containers. Capture must confirm the seal before expiry. Once the snapshot commits and the attempt reaches `assessing`, grading can finish from PostgreSQL after runtime expiry. [Submission recovery](lab-submissions.md)

Connection states are `disconnected → requesting_ticket → connecting → attached → disconnected`, with `closed` for submission, session loss, expiry or terminal failure. A connection closed because the attempt is no longer ready never reconnects. Normal shell exit stops automatic retries; the learner can request a fresh shell while the attempt is still ready. Issued tickets separately become `consumed`, `expired` or `revoked`; none become valid again. The broker owns a PTY across short network loss, while writer leases identify individual connections and prevent two tabs or stale gateways from sending concurrently.

## Rust/WASM client and reconnect behavior

Add a small terminal module beside the existing Leptos page components. Rust owns ticket fetch, typed frames, socket lifecycle, authorization status, expiry display, backoff and cleanup. Use `web-sys` for browser APIs behind the existing `hydrate` feature; SSR renders instructions, deadline and connection controls without opening a socket. Keep a Rust terminal core and WASM-compatible renderer. Choose the exact dependency only after a spike proves licensing, WASM compilation, bounded parsing, Unicode, keyboard input, resize and accessibility; this proposal does not invent a verified renderer dependency or require a frontend framework rewrite.

The first exercise requires an interactive `/bin/sh` PTY with echo, Enter, backspace, Ctrl-C, Ctrl-D, arrows, UTF-8 and resize. Full-screen editors and the larger workspace toolset remain outside this increment. Frame types are explicit: client `authenticate`, `input`, `resize`, `detach`; server `attached`, `output`, `state`, `reset`, `closed`. Binary frames carry typed input/output bytes; bounded JSON carries controls. Reject unknown types, duplicate authentication and input before attachment. Keep dimensions between 20–240 columns and 5–80 rows; apply changes through the broker. Engine resize requires a TTY exec instance, as specified by the [Docker API](https://docs.docker.com/reference/api/engine/version/v1.57/operations/ExecResize/); negotiate the supported API with the deployed engine during implementation.

On transient disconnect, disable input and show the interruption. Retry after approximately 1, 2, 4 and then at most 10 seconds with jitter, requesting a new ticket each time; honor `Retry-After` on `429` within the same retry deadline. Stop automatic retries after 60 seconds, on authentication loss or when the attempt is no longer ready. An existing writer lease may delay attachment for at most ten seconds. Do not steal a live connection from another tab; show **Terminal already connected**.

The broker retains an unexpectedly disconnected PTY for at most 30 seconds, bounded by the session and attempt deadlines. A detached shell holds at most 256 KiB of output in memory. The broker stops accepting input from the old transport before publishing its detached slot and releasing its exact writer lease. The next connection presents a fresh ticket. It can attach to the retained shell only if its session scope, attempt, runtime registration and host match. Migration 0054 derives an internal session scope from the consumed ticket and rechecks the original session during retention. This scope does not leave the broker. [Retention authority](../../migrations/0054_terminal_retention.sql)

Output frames carry the shell generation and an absolute byte offset. The Rust/WASM client retains the last rendered offset in memory and sends it in `resume: { "terminal_generation": "…", "next_output_offset": 123 }` on a fresh connection. When that cursor is available, the broker replays subsequent output while preserving the renderer. An unavailable cursor causes an explicit display reset before replaying the available tail. Output remains plain text, including content with partial escape sequences. The client discards pending input when its connection fails. [Shared terminal protocol](../../crates/terminal-protocol/src/lib.rs)

When grace expires, the broker closes its provider transport and drops the output buffer. The attempt's permitted `/work` files remain available until runtime cleanup. Seal and expiry stop remaining guest processes. A broker restart can discard the retained shell and its transient output. In that case a valid reconnect starts a fresh shell in the existing runtime and reports the restart. If the runtime is missing, attachment fails and the worker retains authority over its lifecycle. PostgreSQL stores authorization and grading evidence. Shell environment, process state and scrollback live only in memory or the guest. Confirming guest process exit after transport loss remains a provider qualification.

Provide localized English/Portuguese status and connection controls, visible focus, keyboard access, a way to leave terminal focus, and a screen-reader mode. Resize must not move focus. Clipboard paste requires a user action; make multiline paste reviewable. Disable terminal-initiated clipboard access, hyperlinks, file downloads and page-title updates. Treat terminal bytes as untrusted data and never insert them as HTML. A terminal surface needs a minimal script context and strict CSP; the risks are described in the [terminal integration security guidance](https://xtermjs.org/docs/guides/security/), cited for threat considerations rather than a selected dependency.

## Resource limits, retention and observability

Preserve the existing runtime limits: 64 MiB memory/no additional swap, 0.5 CPU, 32 PIDs, 128 open files, 8 MiB RAM-backed `/work`, no network, dropped capabilities and `no-new-privileges`. Terminal implementation must not weaken them. Bound broker and gateway resources independently so excessive output cannot consume the application process.

Initial proposed terminal limits, to validate in the drill:

| Resource | Limit or policy |
|---|---|
| Writers | One per attempt; existing two-active-attempt limit per learner remains. |
| Ticket creation | Six per minute per learner, burst three; at most one unconsumed ticket per session/attempt. |
| Unauthenticated sockets | Five-second authentication deadline; finite global/IP admission caps at the proxy and gateway. |
| Input | At most 4 KiB per frame, 16 KiB/second sustained and 32 KiB burst per connection. |
| Output | At most 16 KiB per frame; at most 256 KiB queued/replay bytes per attempt. |
| Slow consumers | Apply bounded backpressure; detach after five seconds of a full output queue. Never grow buffers without limit. |
| Resize | At most five updates per second; coalesce to the newest valid dimensions. |
| Idle | Detach after five minutes without learner input; heartbeats/output do not reset idle time. The lab deadline still applies. |
| Service capacity | Configure global and tenant runtime/connection caps before enabling access; reject excess admission with `429`, never queue unbounded sockets. |

Disable transport/frame tracing, shell history persistence and terminal recording by default. Never send commands, output or keystrokes to analytics or a model. Keep tickets only in client memory and hashed authorization records; remove expired ticket records after a short operational retention window. Keep replay only in broker memory and destroy it on expiry, submission, session revocation or shell replacement. Bound browser scrollback and clear it on logout/navigation. If learners later request saved output, design that as a separate explicit private artifact operation with retention and deletion policy.

The gateway and broker emit aggregate OpenTelemetry histograms for attachment, transport and frame forwarding phases. The telemetry login is restricted to fixed-label ingestion in PostgreSQL. Keep only phase and outcome labels, timestamps and aggregate measurements in these windows. Queue pressure, service byte accounting, cleanup correlation and scoped trace identifiers remain deployment work. Verify log and proxy redaction with recognizable sentinel secrets. Measure additional gateway round-trip latency against the proposed p95 target of 100 ms and expired-runtime cleanup against the proposed five-minute ceiling on the deployment. [Terminal reports](../../infrastructure/telemetry/README.md#laboratory-terminal)

## Implementation sequence and acceptance evidence

1. **Contract and renderer spike.** Define Rust frame/error types and provider attachment interfaces. Build the renderer spike against the actual pinned toolchain; record dependency/license and supported terminal behavior. Keep the feature unavailable if it cannot meet the bounded parser, keyboard and accessibility criteria.
2. **Authority migration.** Add hashed tickets, runtime/capability generations, writer leases and narrow database functions. Couple submit/expiry with revocation. Verify cross-tenant/learner denial, expired/revoked sessions, ticket replay, concurrent consumption and single-writer allocation against PostgreSQL.
3. **Scoped broker.** Implement fixed-shell PTY attachment, resize, bounded output, lease enforcement, disconnect grace and sealing coordination. Reuse the independent deadline reaper for runtime expiry. Verify that neither raw Docker access nor runtime selection can pass through the terminal API.
4. **Gateway and client.** Add the same-origin WebSocket route, exact-origin checks, first-frame authentication, bounded protocol and Rust/WASM controls. Keep an explicit feature flag off by default until the end-to-end drill passes. SSR and existing lab launch/submit flows must still function when the terminal feature is disabled.
5. **Failure and browser drill.** Use two learners in two tenants and real isolated runtimes. Drive the valid and partial integrity solutions through the browser, not an operator command injection. Exercise reconnect, seal, expiry and cleanup while collecting redacted evidence.

Required release criteria:

- A legitimate learner completes the existing integrity task in both locales; grader scores match the CLI fixtures for two valid approaches and a partial solution. Terminal display/input never reads hidden rubric content.
- Foreign attempt UUIDs, forged CSRF, cross-origin/missing-origin sockets, reused/expired tickets, altered dimensions, malformed frames and two simultaneous consumers are rejected without starting an unauthorized process. Valid-origin spoofing alone never grants access.
- Session revocation closes input within ten seconds; exact session/attempt expiry closes it by the known deadline. Authority outage fails closed by lease expiry. A stale connection cannot write after its lease or capability generation changes.
- A dropped browser connection resumes the same shell within grace when available; after grace/broker restart it clearly starts a new shell and retains only existing working files. No input is resent, output loss is announced and a lost runtime is never silently reset.
- Submit while typing, a writing background process, duplicate submit, worker restart and broker restart produce one confirmed frozen state or an explicit failure/expiry. No command changes files after the seal. Grading never reads a moving target and no attempt is reopened for terminal access.
- Lab expiry still removes a paused runtime after gateway/worker termination. Orphan PTYs, volumes and leases are reclaimed. A restart/reconciliation drill proves the cleanup deadline rather than relying on an in-guest sleep.
- Guest network, UID, filesystem, capability and CPU/memory/PID checks from the existing provider drill continue to pass. The gateway process cannot open the engine socket, contact metadata/control services or obtain a general database session.
- Flooded output, stalled reads, excessive sockets, resize storms and oversized paste stay within measured memory/CPU/connection budgets; healthy sessions remain responsive. Unicode, control keys and repeated resize work without parser panic or unbounded state.
- Terminal output containing HTML, escape sequences, clipboard requests, links and sentinel secrets causes no script execution, navigation, clipboard change, credential exposure or transcript in logs/storage. Browser keyboard and screen-reader checks cover both locales.

Publish the implementation's actual commands, versions, measured limits and outcomes in the lab discovery record when those checks run. Until then, this document is a proposed boundary and implementation plan, not a production-readiness report.
