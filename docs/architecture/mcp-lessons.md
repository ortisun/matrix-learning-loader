# Approved lessons through MCP

A learner can grant a local MCP host temporary access to approved lessons in one listed program and one language. The local Rust client and server speak MCP's standard stdio transport. The server exposes `resources/list` and `resources/read`, using `matrix-learning://lessons/{edition_uuid}` resource URIs. The bundled client uses `2026-07-28` discovery. The server also passed a client test using the `2025-11-25` initialization handshake. [MCP resources](https://modelcontextprotocol.io/specification/2026-07-28/server/resources) · [ADR 0008](../adr/0008-local-mcp-lesson-access.md)

Listing uses keyset pagination with up to 20 editions per response. Each URI identifies a current published lesson edition. Reading returns JSON with the edition UUID, program UUID, curriculum version, language, title, body, revision and approved reference URLs. The body is bounded to 60 KiB and each edition can return up to 20 references of 2 KiB each. References and lesson content are returned as data. The adapter can be used with an independent MCP host or the bundled fixed Rust client. Existing receipts, notes, examinations, tool execution and administration do not enter the resource projection.

## Consent and release

The confirmation command requires an active learner session and explicit `--confirm`. PostgreSQL issues a random 256-bit token and stores only the digest with its program, language, issuing session, membership and deadline. The deadline is at most 15 minutes from issuance and is clipped to the issuing session deadline. The command returns the token once. Revocation uses the grant ID and an active session for the exact same membership. It remains available during a strict exam.

Each resource operation reacquires the learner-wide examination lock in shared mode, then verifies the originating session, grant and scope. Strict exam admission uses the matching exclusive lock across memberships. The adapter also obtains a separate release authorization immediately before the stdio flush. That check locks the listed program and validates the editions in the response against current publication. It retains the locks until that flush finishes and terminates the dedicated process if the flush fails or exceeds its budget. New responses stop once a strict attempt starts or the grant or session is revoked. Clients manage bytes they received earlier. The bundled client disables MCP response caching.

Stdio and its environment belong to the local host trust boundary. The runtime process gets a dedicated read role and grant token. The bundled client starts only the same executable in server mode and gives it those two values. The consent role and browser session stay in the management process. The application redacts connection errors and grant values from diagnostics. The database enforces scope independently of Rust. [Stdio authorization guidance](https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization) · [Closed-book examination](timed-examination.md#closed-book-profile)

## Browser management

Open **Assistant access to lessons** from Agent memory, or go to `/{locale}/connections/mcp`. Choose a listed program and lesson language, confirm the access and create the token. The confirmation response shows the token once, with HTTP `201`, `Cache-Control: private, no-store` and no token in the URL. Reloading the page lists the grant without its token. The list shows grants from the last seven days for the exact membership, with their state and deadline, and offers **Revoke** for active ones.

The browser uses the same `consent_mcp_lessons` and `revoke_mcp_lessons` functions as the command line, so the scope, deadline and strict-exam rules are identical. `list_mcp_lesson_grants` returns no token material. Creating a grant and opening the page are study operations and are locked during a closed-book exam. The revoke route bypasses the study gate, because it releases nothing and its function authenticates the exact membership, so a page opened earlier can still revoke during an exam. The web role receives no MCP read function. [Browser drill](../../tests/browser/mcp-connections.mjs)

## Provision and use

Apply migration 0063 and configure separate short-lived database credentials for these roles. Use the ordinary PostgreSQL TLS settings when the database connection crosses a host boundary.

```sql
GRANT USAGE ON SCHEMA agent_tools TO learning_mcp_consent, learning_mcp_runtime;
GRANT EXECUTE ON FUNCTION agent_tools.consent_mcp_lessons(text,uuid,text),
    agent_tools.revoke_mcp_lessons(text,uuid) TO learning_mcp_consent;
GRANT EXECUTE ON FUNCTION agent_tools.list_mcp_lessons(text,uuid),
    agent_tools.read_mcp_lesson(text,uuid),
    agent_tools.authorize_mcp_lesson_delivery(text,uuid[]) TO learning_mcp_runtime;
-- Browser management (migration 0089).
GRANT USAGE ON SCHEMA agent_tools TO learning_web;
GRANT EXECUTE ON FUNCTION agent_tools.consent_mcp_lessons(text,uuid,text),
    agent_tools.revoke_mcp_lessons(text,uuid),
    agent_tools.list_mcp_lesson_grants(text) TO learning_web;
```

Build with `cargo build --locked -p matrix-mcp`. For consent, set `MATRIX_MCP_CONSENT_DATABASE_URL` and `MATRIX_SESSION_TOKEN` in the management process. Run `matrix-mcp consent PROGRAM_UUID pt-BR --confirm`. The JSON response contains the grant ID, token and expiry. Pass the token with `MATRIX_MCP_GRANT_TOKEN` and the scoped runtime connection with `MATRIX_MCP_DATABASE_URL` in the local host's environment.

```text
matrix-mcp serve
matrix-mcp list
matrix-mcp list CURSOR
matrix-mcp read matrix-learning://lessons/EDITION_UUID
```

Configure an external host to run the absolute executable path with argument `serve`. The bundled `list` and `read` commands launch the server automatically and return protocol results as JSON. To withdraw access, use the management environment to run `matrix-mcp revoke GRANT_UUID`.

Run `infrastructure/mcp/verify.sh` with the local PostgreSQL image and Rust executable built. The application restore drill checks the scoped read and the revocation step that follows point-in-time recovery. Streamable HTTP with OAuth, approved connections to outside MCP servers and additional resource types remain separate work. [Stdio drill](../../infrastructure/mcp/verify.sh) · [Application recovery](../../infrastructure/postgres/verify-app.sh)

## Point-in-time recovery

Keep a restored database isolated from MCP traffic until an operator revokes restored grants. A restore point can precede a grant revocation and preserve the earlier authorization. Run the following in the restored primary using the operator role and then reopen access. Learners can issue fresh grants afterward.

```sql
UPDATE agent_tools.mcp_lesson_grant
SET revoked_at=clock_timestamp()
WHERE revoked_at IS NULL;
```
