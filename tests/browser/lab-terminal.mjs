import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { createConnection } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as pollDelay } from "node:timers/promises";
import { fileURLToPath } from "node:url";

const binary = name => fileURLToPath(new URL(`../../target/debug/${name}`, import.meta.url));
const workerOptions = { encoding: "utf8", timeout: 30_000 };
export const tick = () => execFileSync(binary("lab-worker"), ["--once"], {
  ...workerOptions,
  env: { ...process.env, DATABASE_URL: process.env.LAB_WORKER_DB },
});

const scenarioTitle = "Synthetic practical assessment";
const terminalRoot = "#lab-terminal";
const terminalInput = `${terminalRoot} [data-terminal-input]`;
const terminalOutput = `${terminalRoot} [data-terminal-output]`;

function privateResponse(response, status) {
  assert.equal(response.status(), status);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
}

function assertSameOriginTerminalSocket(route, origin) {
  const socket = new URL(route.url());
  const application = new URL(origin);
  assert.equal(socket.protocol, application.protocol === "https:" ? "wss:" : "ws:");
  assert.equal(socket.host, application.host);
  assert.equal(socket.pathname, "/lab-terminal/ws");
  assert.equal(socket.search, "");
}

export async function workerUntil(page, expected) {
  const deadline = performance.now() + 8_000;
  do {
    tick();
    await page.reload();
    if (await page.locator(`.lab-state[data-state="${expected}"]`).count() === 1) return;
    await pollDelay(125);
  } while (performance.now() < deadline);
  const observed = await page.locator(".lab-state").getAttribute("data-state");
  assert.fail(`lab worker did not reach ${expected}; last state was ${observed}`);
}

export async function typeCommand(page, command) {
  const input = page.locator(terminalInput);
  await input.click();
  assert.equal(await input.evaluate(element => element === document.activeElement), true);
  await page.keyboard.type(command);
  await page.keyboard.press("Enter");
}

export async function waitForOutputLine(page, expected, timeout) {
  await page.waitForFunction(
    ({ selector, expected }) => (document.querySelector(selector)?.textContent ?? "")
      .split(/\r?\n/u)
      .some(line => line.trim() === expected),
    { selector: terminalOutput, expected },
    { timeout },
  );
}

async function hasOutputLine(page, expected) {
  return page.locator(terminalOutput).evaluate((element, line) => (element.textContent ?? "")
    .split(/\r?\n/u)
    .some(candidate => candidate.trim() === line), expected);
}

async function waitForMatchingOutputLine(page, pattern) {
  await page.waitForFunction(
    ({ selector, source }) => (document.querySelector(selector)?.textContent ?? "")
      .split(/\r?\n/u)
      .some(line => new RegExp(source, "u").test(line.trim())),
    { selector: terminalOutput, source: pattern.source },
  );
  return page.locator(terminalOutput).evaluate((element, source) => (element.textContent ?? "")
    .split(/\r?\n/u)
    .map(line => line.trim())
    .find(line => new RegExp(source, "u").test(line)), pattern.source);
}

async function outputLineCount(page, expected) {
  return page.locator(terminalOutput).evaluate((element, line) => (element.textContent ?? "")
    .split(/\r?\n/u)
    .filter(candidate => candidate.trim() === line).length, expected);
}

async function waitForContainerFile(attempt, name, expected) {
  assert.match(name, /^[a-z0-9-]+$/);
  const directory = mkdtempSync(join(tmpdir(), "matrix-terminal-reconnect-"));
  const destination = join(directory, name);
  const source = `matrix-lab-${attempt}:/work/${name}`;
  const deadline = performance.now() + 6_000;
  try {
    do {
      let copied = false;
      try {
        execFileSync("docker", ["cp", source, destination], {
          ...workerOptions,
          stdio: ["ignore", "ignore", "ignore"],
          timeout: 2_000,
        });
        copied = true;
      } catch (error) {
        if (performance.now() >= deadline) throw error;
      }
      if (copied) {
        assert.equal(readFileSync(destination, "utf8"), expected);
        return;
      }
      await pollDelay(125);
    } while (performance.now() < deadline);
    assert.fail(`terminal marker ${name} was not created`);
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
}

function destroyTerminalTunnel(controlPath) {
  assert(controlPath.startsWith("/"), "the terminal control socket must be an absolute path");
  return new Promise((resolve, reject) => {
    let reply = "";
    const socket = createConnection(controlPath);
    socket.setEncoding("utf8");
    socket.setTimeout(2_000, () => socket.destroy(new Error("terminal control timed out")));
    socket.on("data", chunk => { reply += chunk; });
    socket.on("end", () => resolve(reply));
    socket.on("error", reject);
  });
}

export async function verifyLabTerminal(author, reader, lesson) {
  assert(process.env.TEST_TERMINAL_ORIGIN, "the terminal browser drill requires its same-origin gateway");
  assert(process.env.TEST_TERMINAL_CONTROL_SOCKET,
    "the terminal browser drill requires its private proxy control socket");
  assert(process.env.LAB_WORKER_DB, "the terminal browser drill requires the lab worker database role");

  await author.goto(lesson);
  await author.getByRole("link", { name: "Laboratórios", exact: true }).click();
  const scenario = author.locator("section").filter({
    has: author.getByRole("heading", { name: scenarioTitle, exact: true }),
  });
  assert.equal(await scenario.count(), 1);
  await scenario.getByRole("button", { name: "Iniciar laboratório", exact: true }).click();
  await author.locator('.lab-state[data-state="queued"]').waitFor();

  const attempt = author.url();
  const id = new URL(attempt).pathname.split("/").pop();
  assert.match(id, /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
  assert.equal(new URL(attempt).origin, process.env.TEST_TERMINAL_ORIGIN);
  assert.equal((await reader.request.get(attempt)).status(), 404);

  await workerUntil(author, "ready");
  const state = JSON.parse(await author.locator("#catalog-data").textContent()).LabAttempt;
  assert.match(state.terminal_csrf, /^[0-9a-f]{64}$/);
  const ticketEndpoint = new URL(`/api/lab-attempts/${id}/terminal-tickets`, attempt).href;
  privateResponse(await author.request.post(ticketEndpoint, {
    headers: { Origin: "https://other.example.test" },
    data: { csrf: state.terminal_csrf },
  }), 403);
  assert.match(process.env.TEST_SECOND_SESSION, /^[0-9a-f]{64}$/);
  const foreignCsrf = createHash("sha256")
    .update(`matrix.note.form.v1:${process.env.TEST_SECOND_SESSION}terminal/${id}`)
    .digest("hex");
  privateResponse(await reader.request.post(ticketEndpoint, {
    headers: { Origin: process.env.TEST_TERMINAL_ORIGIN },
    data: { csrf: foreignCsrf },
  }), 404);

  const terminal = author.locator(terminalRoot);
  await terminal.waitFor();
  await author.waitForLoadState("networkidle");
  const sockets = [];
  author.on("websocket", socket => {
    if (new URL(socket.url()).pathname === "/lab-terminal/ws") sockets.push(socket);
  });
  assert.equal(await terminal.getAttribute("data-terminal-state"), "disconnected");
  await terminal.locator("[data-terminal-connect]").click();
  await author.locator(`${terminalRoot}[data-terminal-state="connected"]`).waitFor();
  assert.equal(await terminal.getAttribute("data-terminal-state"), "connected");
  assert.equal(sockets.length, 1);
  assertSameOriginTerminalSocket(sockets[0], process.env.TEST_TERMINAL_ORIGIN);
  privateResponse(await author.request.post(ticketEndpoint, {
    headers: { Origin: process.env.TEST_TERMINAL_ORIGIN },
    data: { csrf: state.terminal_csrf },
  }), 409);

  await terminal.getByLabel("Colunas", { exact: true }).fill("100");
  await terminal.getByLabel("Linhas", { exact: true }).fill("30");
  await terminal.getByRole("button", { name: "Aplicar tamanho", exact: true }).click();
  await typeCommand(author, "stty size");
  await waitForOutputLine(author, "30 100");

  const sentinel = '<b data-terminal-sentinel="safe">terminal-browser-safe</b>';
  await typeCommand(author, `printf '%s\\n' '${sentinel}'`);
  await waitForOutputLine(author, sentinel);
  assert.equal(await author.locator("[data-terminal-sentinel]").count(), 0);
  await typeCommand(author, "cat /input/candidate-b > /work/release");
  await typeCommand(author, "sha256sum /work/release | cut -d ' ' -f 1 > /work/checksum");
  await typeCommand(author, "printf '%s\\n' 'terminal-browser-ready'");
  await waitForOutputLine(author, "terminal-browser-ready");

  const reconnectValue = "same-shell-after-reconnect";
  await typeCommand(author,
    `export MATRIX_RECONNECT_VALUE=${reconnectValue};printf 'shell-before=%s\\n' "$$"`);
  const before = await waitForMatchingOutputLine(author, /^shell-before=[0-9]+$/u);
  const shellPid = before.slice("shell-before=".length);
  const delayed = "delayed-while-terminal-disconnected";
  const detachedMarker = "reconnect-after-detached";
  const detachedMarkerValue = "stdout-emitted-before-marker\n";
  await typeCommand(author,
    `(sleep 2;printf '\\n%s\\n' '${delayed}';printf '%s\\n' 'stdout-emitted-before-marker' > /work/${detachedMarker})&printf '%s\\n' 'reconnect-delay-armed'`);
  await waitForOutputLine(author, "reconnect-delay-armed");

  let releaseRetry;
  const retryGate = new Promise(resolve => { releaseRetry = resolve; });
  await author.route(ticketEndpoint, async route => {
    await retryGate;
    await route.continue();
  }, { times: 1 });
  const automaticRetry = author.waitForRequest(request => request.url() === ticketEndpoint
    && request.method() === "POST");
  const retryResponse = author.waitForResponse(response => response.url() === ticketEndpoint
    && response.request().method() === "POST");

  // The private test-proxy control destroys the physical tunnel. No product Disconnect,
  // navigation or client close frame participates in this transient failure.
  const firstClosed = sockets[0].waitForEvent("close", { timeout: 3_000 });
  const [controlReply] = await Promise.all([
    destroyTerminalTunnel(process.env.TEST_TERMINAL_CONTROL_SOCKET),
    firstClosed,
  ]);
  assert.equal(controlReply, "1\n");
  assert.equal(sockets[0].isClosed(), true);
  const retryRequest = await automaticRetry;
  assert.equal(retryRequest.method(), "POST");
  assert.equal(sockets.length, 1);
  try {
    await waitForContainerFile(id, detachedMarker, detachedMarkerValue);
    assert.notEqual(await terminal.getAttribute("data-terminal-state"), "connected");
    assert.equal(await hasOutputLine(author, delayed), false);
  } finally {
    releaseRetry();
  }
  const freshTicket = await retryResponse;
  privateResponse(freshTicket, 201);
  await author.locator(`${terminalRoot}[data-terminal-state="connected"]`).waitFor();
  assert.equal(sockets.length, 2);
  assert.notEqual(sockets[1], sockets[0]);
  assertSameOriginTerminalSocket(sockets[1], process.env.TEST_TERMINAL_ORIGIN);
  try {
    await waitForOutputLine(author, delayed, 8_000);
  } catch (error) {
    const status = await terminal.locator("[data-terminal-status]").textContent();
    throw new Error(`Detached output was missing after reconnect. Terminal status was "${status}".`, {
      cause: error,
    });
  }
  assert.equal(await outputLineCount(author, delayed), 1);
  const after = `shell-after=${shellPid}|${reconnectValue}`;
  await typeCommand(author,
    `printf 'shell-after=%s|%s\\n' "$$" "$MATRIX_RECONNECT_VALUE"`);
  await waitForOutputLine(author, after);

  await terminal.getByLabel("Colunas", { exact: true }).fill("80");
  await terminal.getByLabel("Linhas", { exact: true }).fill("24");
  await terminal.getByRole("button", { name: "Aplicar tamanho", exact: true }).click();
  await typeCommand(author, "stty size");
  await waitForOutputLine(author, "24 80");

  if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
    await author.screenshot({
      path: process.env.TEST_CATALOG_SCREENSHOT_DIR + "/lab-terminal-connected.png",
      fullPage: true,
    });
  }
  const submitter = await author.context().newPage();
  try {
    await submitter.goto(attempt);
    await submitter.locator('.lab-state[data-state="ready"]').waitFor();
    const submit = submitter.getByRole("button", { name: "Entregar laboratório", exact: true });
    const [submitted] = await Promise.all([
      submitter.waitForResponse(response => response.url() === attempt
        && response.request().method() === "POST"),
      submit.click(),
    ]);
    privateResponse(submitted, 303);
    assert.equal(await terminal.getAttribute("data-terminal-state"), "connected");

    // The native submit committed in the second tab, while this first tab still owns the old
    // WebSocket. Its real keyboard event must not mutate the runtime after that authority change.
    await author.bringToFront();
    const lateOutput = "late-terminal-command-ran";
    await typeCommand(author, `echo late-overwrite>/work/checksum;echo ${lateOutput}`);
    await author.locator([
      `${terminalRoot}[data-terminal-state="closed"]`,
      `${terminalRoot}[data-terminal-state="error"]`,
      `${terminalRoot}[data-terminal-state="disconnected"]`,
    ].join(",")).waitFor({ timeout: 8_000 });
    assert.notEqual(await terminal.getAttribute("data-terminal-state"), "connected");
    assert.equal(await hasOutputLine(author, lateOutput), false);

    await submitter.locator('.lab-state[data-state="capturing"]').waitFor();
    await workerUntil(submitter, "completed");
    assert.equal(await submitter.locator(".lab-score").textContent(), "100/100");
    assert.deepEqual(await submitter.locator(".lab-criteria code").allTextContents(), ["release", "checksum"]);
    assert.deepEqual(await submitter.locator(".lab-criteria strong").allTextContents(), ["70/70", "30/30"]);
  } finally {
    await submitter.close();
  }
  assert.equal((await reader.request.get(attempt)).status(), 404);

  tick();
  assert.equal(execFileSync("docker", [
    "ps", "-aq", "--filter", "name=^/matrix-lab-" + id + "$",
  ], workerOptions).trim(), "");
  console.log("Verified same-shell terminal reconnect, resize, inert output, post-submit denial and a 100-point lab.");
}
