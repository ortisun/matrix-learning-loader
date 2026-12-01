import assert from "node:assert/strict";
import {execFileSync} from "node:child_process";

function privateResponse(response, status = 200) {
  assert(response, "the request must return an HTTP response");
  assert.equal(response.status(), status);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
}

function fixtureSql(query) {
  const container = process.env.ASSESSMENT_TEST_DB;
  assert.match(container ?? "", /^matrix-web-[0-9a-f-]{36}$/,
    "MCP fixture reads are restricted to the disposable web database");
  return execFileSync("docker", ["exec", container, "psql", "-U", "postgres", "-XAtq",
    "-v", "ON_ERROR_STOP=1", "-c", query], {encoding: "utf8", timeout: 30_000}).trim();
}

// A learner grants a local MCP assistant lesson access in the browser, sees the
// token once, and revokes it. Another learner can neither see nor revoke it.
export async function verifyMcpConnections(ownerContext, otherContext, base) {
  const page = await ownerContext.newPage();
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  const url = new URL("/pt-BR/connections/mcp", base).href;
  try {
    privateResponse(await page.goto(url));
    const form = page.locator("#mcp-grant");
    const program = await form.locator("select[name='program'] option",
      {hasText: "Certified Kubernetes Security Specialist"}).getAttribute("value");
    await form.locator("select[name='program']").selectOption(program);
    await form.locator("select[name='language']").selectOption("pt-BR");

    const csrf = await form.locator("[name='csrf']").inputValue();
    privateResponse(await ownerContext.request.post(url, {
      form: {csrf, program, language: "pt-BR"}, maxRedirects: 0,
    }), 422);

    await form.locator("input[name='confirm']").check();
    const [created] = await Promise.all([
      page.waitForResponse(response => response.url() === url && response.request().method() === "POST"),
      form.getByRole("button", {name: "Criar token de acesso", exact: true}).click(),
    ]);
    privateResponse(created, 201);
    await page.waitForLoadState("domcontentloaded");
    assert.equal(new URL(page.url()).search, "", "the token must never travel in a URL");
    const token = (await page.locator("#mcp-token").textContent()).trim();
    assert.match(token, /^[0-9a-f]{64}$/);
    const grant = fixtureSql(`SELECT grant_id FROM agent_tools.mcp_lesson_grant
      WHERE token_hash=digest('${token}','sha256') AND revoked_at IS NULL AND locale='pt-BR'`);
    assert.match(grant, /^[0-9a-f-]{36}$/);

    privateResponse(await page.goto(url));
    assert.equal(await page.locator("#mcp-token").count(), 0, "the token is shown only once");
    assert(!(await page.content()).includes(token));
    const row = page.locator(`#mcp-grant-list li[data-grant="${grant}"]`);
    assert.equal(await row.getAttribute("data-active"), "true");

    const other = await otherContext.request.get(url);
    privateResponse(other);
    assert(!(await other.text()).includes(grant), "another learner saw the grant");
    const revokeUrl = new URL(`/pt-BR/connections/mcp/${grant}/revoke`, base).href;
    const revokeCsrf = await row.locator("[name='csrf']").inputValue();
    privateResponse(await otherContext.request.post(revokeUrl, {
      form: {csrf: revokeCsrf}, maxRedirects: 0,
    }), 403);

    await Promise.all([
      page.waitForURL(target => target.searchParams.get("notice") === "revoked"),
      row.getByRole("button", {name: "Revogar", exact: true}).click(),
    ]);
    await page.getByText("Acesso revogado.", {exact: true}).waitFor();
    assert.equal(await row.getAttribute("data-active"), "false");
    assert.equal(fixtureSql(`SELECT (revoked_at IS NOT NULL)::text FROM agent_tools.mcp_lesson_grant
      WHERE grant_id='${grant}'::uuid`), "true");
    assert.deepEqual(errors, []);
  } finally {
    await page.close();
  }
  console.log("Browser MCP grant, one-time token display, isolation and revocation passed.");
}
