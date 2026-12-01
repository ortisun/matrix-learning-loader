import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { setTimeout as pollDelay } from "node:timers/promises";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";
import {typeCommand, waitForOutputLine} from "./lab-terminal.mjs";

const base = process.env.TEST_BASE_URL;
const database = process.env.LAB_TEST_DB;
const workerDatabase = process.env.LAB_WORKER_DB;
const edition = process.env.TEST_TROUBLESHOOTING_EDITION?.toLowerCase();
const scenario = process.env.TEST_TROUBLESHOOTING_SCENARIO?.toLowerCase();
const screenshots = process.env.TEST_CATALOG_SCREENSHOT_DIR;
const uuid = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;
const session = /^[0-9a-f]{64}$/;
const scenarioId = "staging-integrity-troubleshooting";
const scenarioTitle = "Diagnóstico de integridade da versão";
const candidateA = "artefato sintético de lançamento: revisão 1\n";
const candidateB = "artefato sintético de lançamento: revisão 2 aprovada\n";
const digest = value => createHash("sha256").update(value).digest("hex");
const candidateADigest = digest(candidateA);
const publicDigest = digest(candidateB);
const commandOptions = { encoding: "utf8", timeout: 30_000 };
const binary = name => fileURLToPath(new URL(`../../target/debug/${name}`, import.meta.url));

assert(base?.startsWith("http://127.0.0.1:") || base?.startsWith("http://localhost:"));
assert.match(process.env.TEST_SESSION ?? "", session, "TEST_SESSION is required");
assert.match(process.env.TEST_SECOND_SESSION ?? "", session, "TEST_SECOND_SESSION is required");
assert.match(database ?? "", /^matrix-web-[A-Za-z0-9_.-]+$/,
  "LAB_TEST_DB must name a disposable matrix-web-* container");
assert(workerDatabase, "LAB_WORKER_DB is required");
assert.match(edition ?? "", uuid, "TEST_TROUBLESHOOTING_EDITION must be a UUID");
assert.match(scenario ?? "", uuid, "TEST_TROUBLESHOOTING_SCENARIO must be a UUID");

const sql = query => execFileSync("docker", [
  "exec", database, "psql", "-U", "postgres", "-XAtq", "-v", "ON_ERROR_STOP=1", "-c", query,
], commandOptions).trim();
const tick = () => execFileSync(binary("lab-worker"), ["--once"], {
  ...commandOptions,
  env: { ...process.env, DATABASE_URL: workerDatabase },
});
const connect = (attempt, input) => execFileSync(binary("learning-lab"), ["connect", attempt], {
  ...commandOptions,
  input,
});
const containerName = attempt => `matrix-lab-${attempt}`;
const containerExists = attempt => execFileSync("docker", [
  "ps", "-aq", "-f", `name=^/${containerName(attempt)}$`,
], commandOptions).trim() !== "";
const containerId = attempt => execFileSync("docker", [
  "inspect", "-f", "{{.Id}}", containerName(attempt),
], commandOptions).trim();

function privateResponse(response, status) {
  assert.equal(response.status(), status);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
}

async function contextFor(browser, token) {
  const context = await browser.newContext();
  await context.addCookies([{
    name: "__Host-matrix",
    value: token,
    url: `${base.replace("http:", "https:")}/`,
    secure: true,
    httpOnly: true,
    sameSite: "Strict",
  }]);
  return context;
}

async function workerUntil(page, expected) {
  const deadline = performance.now() + 12_000;
  do {
    tick();
    privateResponse(await page.reload(), 200);
    const observed = await page.locator(".lab-state").getAttribute("data-state");
    if (observed === expected) return;
    await pollDelay(125);
  } while (performance.now() < deadline);
  assert.fail(`lab worker did not reach ${expected}`);
}

async function workerUntilCleaned(attempt) {
  const deadline = performance.now() + 12_000;
  do {
    tick();
    if (sql(`SELECT (cleaned_at IS NOT NULL)::text FROM simulation.attempt WHERE id='${attempt}'`) === "true") {
      return;
    }
    await pollDelay(125);
  } while (performance.now() < deadline);
  assert.fail("lab worker did not persist runtime cleanup");
}

function inspectInitialState(attempt) {
  const output = connect(attempt, [
    "set -eu",
    "printf 'release='; sha256sum /work/release | cut -d ' ' -f 1",
    "printf 'checksum='; tr -d '\\n' < /work/checksum; printf '\\n'",
    "printf 'reference='; tr -d '\\n' < /input/reference.sha256; printf '\\n'",
    "printf 'candidate-a='; sha256sum /input/candidate-a | cut -d ' ' -f 1",
    "printf 'candidate-b='; sha256sum /input/candidate-b | cut -d ' ' -f 1",
    "",
  ].join("\n"));
  return Object.fromEntries(output.trim().split("\n").map(line => {
    const separator = line.indexOf("=");
    assert(separator > 0, `unexpected diagnostic output: ${line}`);
    return [line.slice(0, separator), line.slice(separator + 1)];
  }));
}

function repair(attempt) {
  connect(attempt, [
    "set -eu",
    `test "$(sha256sum /input/candidate-b | cut -d ' ' -f 1)" = '${publicDigest}'`,
    "cat /input/candidate-b > /work/release",
    `printf '%s\\n' '${publicDigest}' > /work/checksum`,
    "",
  ].join("\n"));
}

assert.equal(sql(`SELECT (specification->>'id')||'|'||approved::text
  FROM simulation.scenario WHERE id='${scenario}'`), `${scenarioId}|true`);
if (screenshots) mkdirSync(screenshots, { recursive: true });

const browser = await chromium.launch({ executablePath: process.env.CHROME_BINARY || undefined });
let attempt;
try {
  const owner = await contextFor(browser, process.env.TEST_SESSION);
  const foreign = await contextFor(browser, process.env.TEST_SECOND_SESSION);
  const page = await owner.newPage();
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));

  const listUrl = new URL(`/pt-BR/lessons/${edition}/labs`, base).href;
  privateResponse(await page.goto(listUrl), 200);
  const launch = page.locator(`form:has(input[name="scenario"][value="${scenario}"])`);
  assert.equal(await launch.count(), 1);
  await launch.locator("xpath=ancestor::section").getByRole("heading", {
    name: scenarioTitle,
    exact: true,
  }).waitFor();
  const launchFields = Object.fromEntries(await Promise.all(
    ["scenario", "request", "csrf"].map(async name => [
      name,
      await launch.locator(`[name="${name}"]`).inputValue(),
    ]),
  ));
  assert.equal(launchFields.scenario, scenario);
  assert.match(launchFields.request, uuid);

  const [launched] = await Promise.all([
    page.waitForResponse(response => response.url() === listUrl
      && response.request().method() === "POST"),
    launch.getByRole("button", { name: "Iniciar laboratório", exact: true }).click(),
  ]);
  privateResponse(launched, 303);
  await page.waitForURL(url => /^\/pt-BR\/labs\/[0-9a-f-]{36}$/.test(url.pathname));
  attempt = new URL(page.url()).pathname.split("/").at(-1);
  assert.match(attempt, uuid);
  assert.equal(attempt, launchFields.request);
  assert.equal(await page.locator(".lab-state").getAttribute("data-state"), "queued");

  const launchReplay = await owner.request.post(listUrl, { form: launchFields, maxRedirects: 0 });
  privateResponse(launchReplay, 303);
  assert.equal(new URL(launchReplay.headers().location, listUrl).href, page.url());
  assert.equal(sql(`SELECT count(*) FROM simulation.attempt WHERE id='${attempt}'`), "1");

  await workerUntil(page, "ready");
  assert.equal(sql(`SELECT state||'|'||(specification->>'id') FROM simulation.attempt
    WHERE id='${attempt}'`), `ready|${scenarioId}`);
  const originalRecipe = sql(`SELECT specification::text FROM simulation.attempt WHERE id='${attempt}'`);

  const even = BigInt(`0x${attempt.replaceAll("-", "")}`) % 2n === 0n;
  const expectedInitialScore = even ? 30 : 70;
  const initial = inspectInitialState(attempt);
  assert.deepEqual(Object.keys(initial), [
    "release", "checksum", "reference", "candidate-a", "candidate-b",
  ]);
  assert.equal(initial.reference, publicDigest);
  assert.equal(initial["candidate-a"], candidateADigest);
  assert.equal(initial["candidate-b"], publicDigest);
  assert.equal(initial.release, even ? candidateADigest : publicDigest);
  assert.equal(initial.checksum, even ? publicDigest : candidateADigest);
  assert.equal((initial.release === publicDigest ? 70 : 0)
    + (initial.checksum === publicDigest ? 30 : 0), expectedInitialScore);

  if (process.env.TEST_TERMINAL_ORIGIN) {
    assert.equal(new URL(page.url()).origin, process.env.TEST_TERMINAL_ORIGIN);
    await page.waitForLoadState("networkidle");
    await page.locator("#lab-terminal [data-terminal-connect]").click();
    await page.locator('#lab-terminal[data-terminal-state="connected"]').waitFor();
    await typeCommand(page, "cut -c1-12 /work/checksum");
    await waitForOutputLine(page, initial.checksum.slice(0, 12));
    await typeCommand(page, "approved=$(cat /input/reference.sha256); "
      + "test \"$(sha256sum /input/candidate-b | cut -d ' ' -f1)\" = \"$approved\" "
      + "&& cp /input/candidate-b /work/release && printf '%s\\n' \"$approved\" >/work/checksum "
      + "&& printf '%s\\n' 'staging-repaired'");
    await waitForOutputLine(page, "staging-repaired");
    if (screenshots) {
      await page.screenshot({path: join(screenshots, "staging-integrity-terminal-desktop.png"), fullPage: true});
    }
  } else {
    repair(attempt);
  }
  const repaired = inspectInitialState(attempt);
  assert.equal(repaired.release, publicDigest);
  assert.equal(repaired.checksum, publicDigest);

  const originalContainer = containerId(attempt);
  assert.match(originalContainer, /^[0-9a-f]{64}$/);
  // An operator prepares a later recipe. The original attempt keeps its copied
  // material and seed ordering when it reconciles the existing runtime.
  assert.equal(sql(`UPDATE simulation.scenario SET specification=jsonb_set(
    specification,'{troubleshooting,variants}',jsonb_build_array(
        specification#>'{troubleshooting,variants,1}', specification#>'{troubleshooting,variants,0}')
    ) WHERE id='${scenario}' RETURNING specification#>>'{troubleshooting,variants,0,id}'`), "stale-checksum");
  assert.equal(sql(`UPDATE simulation.attempt SET state='provisioning'
    WHERE id='${attempt}' AND state='ready' RETURNING state`), "provisioning");
  await workerUntil(page, "ready");
  assert.equal(sql(`SELECT specification::text FROM simulation.attempt WHERE id='${attempt}'`), originalRecipe);
  assert.equal(containerId(attempt), originalContainer);
  const reconciled = inspectInitialState(attempt);
  assert.equal(reconciled.release, publicDigest);
  assert.equal(reconciled.checksum, publicDigest);

  const submit = page.locator('form:has(button:has-text("Entregar laboratório"))');
  assert.equal(await submit.count(), 1);
  const [submitted] = await Promise.all([
    page.waitForResponse(response => response.url() === page.url()
      && response.request().method() === "POST"),
    submit.getByRole("button", { name: "Entregar laboratório", exact: true }).click(),
  ]);
  privateResponse(submitted, 303);
  await page.locator('.lab-state[data-state="capturing"]').waitFor();
  assert.equal(sql(`SELECT state||'|'||(submission_requested_at IS NOT NULL)::text
    FROM simulation.attempt WHERE id='${attempt}'`), "capturing|true");

  await workerUntil(page, "assessing");
  const evidence = sql(`SELECT evidence::text FROM simulation.submission WHERE attempt_id='${attempt}'`);
  assert.match(evidence, /"scenario": "staging-integrity-troubleshooting"/);
  assert.equal(sql(`SELECT (sealed_at<=accepted_at)::text FROM simulation.submission
    WHERE attempt_id='${attempt}'`), "true");

  assert(containerExists(attempt));
  execFileSync(binary("learning-lab"), ["destroy", attempt], commandOptions);
  assert.equal(containerExists(attempt), false);

  await workerUntil(page, "completed");
  assert.equal(sql(`SELECT state||'|'||(result->>'score')||'|'||(result->>'maximum')
    FROM simulation.attempt WHERE id='${attempt}'`), "completed|100|100");
  assert.equal(sql(`SELECT evidence::text FROM simulation.submission WHERE attempt_id='${attempt}'`), evidence);
  await workerUntilCleaned(attempt);
  assert.equal(containerExists(attempt), false);
  assert.equal(sql(`SELECT state||'|'||(result->>'score')||'|'||(cleaned_at IS NOT NULL)::text
    FROM simulation.attempt WHERE id='${attempt}'`), "completed|100|true");
  assert.equal(sql(`SELECT evidence::text FROM simulation.submission WHERE attempt_id='${attempt}'`), evidence);

  privateResponse(await page.reload(), 200);
  assert.equal(await page.locator(".lab-state").getAttribute("data-state"), "completed");
  assert.equal(await page.locator(".lab-score").textContent(), "100/100");
  assert.deepEqual(await page.locator(".lab-criteria code").allTextContents(), ["release", "checksum"]);
  assert.deepEqual(await page.locator(".lab-criteria strong").allTextContents(), ["70/70", "30/30"]);
  privateResponse(await foreign.request.get(page.url()), 404);
  assert.deepEqual(errors, []);

  if (screenshots) {
    await page.setViewportSize({ width: 390, height: 844 });
    assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    await page.screenshot({
      path: join(screenshots, "staging-integrity-troubleshooting-mobile.png"),
      fullPage: true,
    });
  }

  console.log(`Staging integrity troubleshooting repaired the seeded ${expectedInitialScore}/100 state and graded a durable 100/100 snapshot.`);
} finally {
  if (attempt && containerExists(attempt)) {
    execFileSync(binary("learning-lab"), ["destroy", attempt], commandOptions);
  }
  await browser.close();
}
