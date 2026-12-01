import assert from "node:assert/strict";
import { createHash, randomUUID } from "node:crypto";
import { execFileSync } from "node:child_process";

export async function verifyTerminalTicket(author, reader, attempt, id, containerId, sql) {
  const endpoint = new URL(`/api/lab-attempts/${id}/terminal-tickets`, attempt).href;
  const state = JSON.parse(await author.locator("#catalog-data").textContent()).LabAttempt;
  if (!process.env.TEST_TERMINAL_ORIGIN) {
    assert.equal(state.terminal_csrf, null);
    assert.equal((await author.request.post(endpoint, { data: { csrf: "disabled" } })).status(), 404);
    return;
  }

  const origin = process.env.TEST_TERMINAL_ORIGIN;
  const headers = { Origin: origin };
  const csrf = state.terminal_csrf;
  assert(/^[0-9a-f]{64}$/.test(csrf));
  const post = (request, data, requestHeaders = headers) =>
    request.post(endpoint, { headers: requestHeaders, data });
  assert.equal((await post(author.request, { csrf }, {})).status(), 403);
  assert.equal((await post(author.request, { csrf }, { Origin: "https://other.example.test" })).status(), 403);
  assert.equal((await post(author.request, { csrf: "invalid" })).status(), 403);
  const foreignCsrf = createHash("sha256")
    .update(`matrix.note.form.v1:${process.env.TEST_SECOND_SESSION}terminal/${id}`)
    .digest("hex");
  assert.equal((await post(reader.request, { csrf: foreignCsrf })).status(), 404);

  const execIds = () => execFileSync("docker", ["inspect", "-f", "{{json .ExecIDs}}", containerId], { encoding: "utf8" });
  const before = execIds();
  assert.equal(new URL(attempt).origin, origin);
  const issued = await author.evaluate(async ({endpoint, csrf}) => {
    const response = await fetch(endpoint, {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ csrf }),
    });
    return { status: response.status, cache: response.headers.get("cache-control"), body: await response.json() };
  }, {endpoint, csrf});
  assert.equal(issued.status, 201);
  assert.match(issued.cache, /no-store/);
  const {body} = issued;
  assert.deepEqual(Object.keys(body).sort(), ["attempt_expires_at", "protocol", "ticket", "ticket_expires_at", "websocket_path"]);
  assert.equal(body.protocol, "matrix-terminal.v1");
  assert.equal(body.websocket_path, "/lab-terminal/ws");
  assert(/^[0-9a-f]{64}$/.test(body.ticket));
  assert(Date.parse(body.ticket_expires_at) <= Date.parse(body.attempt_expires_at));
  const digest = createHash("sha256").update(body.ticket).digest("hex");
  const [host, generation] = sql(`SELECT host_id::text||'|'||generation::text FROM simulation.terminal_runtime WHERE attempt_id='${id}'`).split("|");
  const redeemed = sql(`
    SET ROLE terminal_broker_test;
    SELECT generation::text||'|'||container_id FROM simulation.consume_terminal_ticket(
      decode('${digest}','hex'),'${origin}','${host}','${randomUUID()}'
    );
  `);
  assert.equal(redeemed, `${generation}|${containerId}`);
  assert.equal((await post(author.request, { csrf })).status(), 409);
  assert.equal(execIds(), before);
  console.log("Verified runtime registration, terminal HTTP ticket authorization and broker redemption without a shell.");
}
