import assert from "node:assert/strict";
import {execFileSync} from "node:child_process";
import {createHash} from "node:crypto";
import {fileURLToPath} from "node:url";
import {setTimeout as delay} from "node:timers/promises";
import {typeCommand, waitForOutputLine} from "./lab-terminal.mjs";

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;
const worker = fileURLToPath(new URL("../../target/debug/lab-worker", import.meta.url));

function fixtureId(name) {
  const value = process.env[name];
  assert.match(value ?? "", UUID, `${name} must identify a version-4 disposable fixture`);
  return value;
}

export function privateResponse(response, status = 200) {
  assert.equal(response.status(), status);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
}

async function formKey(context, scope) {
  const session = (await context.cookies()).find(cookie => cookie.name === "__Host-matrix");
  assert.match(session?.value ?? "", /^[0-9a-f]{64}$/);
  return createHash("sha256").update(`matrix.note.form.v1:${session.value}${scope}`).digest("hex");
}

function fixtureSql(query) {
  const container = process.env.ASSESSMENT_TEST_DB;
  assert.match(container ?? "", /^matrix-web-[0-9a-f-]{36}$/,
    "practical exam mutation is restricted to the disposable web database");
  return execFileSync("docker", ["exec", container, "psql", "-U", "postgres", "-XAtq",
    "-v", "ON_ERROR_STOP=1", "-c", query],
  {encoding: "utf8", timeout: 30_000, stdio: "pipe"}).trim();
}

export function runWorker() {
  assert(process.env.LAB_WORKER_DB, "LAB_WORKER_DB is required for practical examination grading");
  execFileSync(worker, ["--once"], {
    encoding: "utf8",
    timeout: 30_000,
    stdio: "pipe",
    env: {...process.env, DATABASE_URL: process.env.LAB_WORKER_DB},
  });
}

export function state(page, expected) {
  return page.locator(`#practical-exam[data-practical-state="${expected}"], `
    + `#practical-exam [data-practical-state="${expected}"]`);
}

export async function workerUntil(page, expected) {
  const deadline = performance.now() + 10_000;
  do {
    runWorker();
    privateResponse(await page.reload());
    if (await state(page, expected).count() === 1) return;
    await delay(125);
  } while (performance.now() < deadline);
  const observed = await page.locator("[data-practical-state]").first()
    .getAttribute("data-practical-state");
  assert.fail(`practical worker did not reach ${expected}; last state was ${observed}`);
}

function startForm(page, blueprint) {
  return page.locator(`#practical-blueprints form:has(input[name="blueprint"][value="${blueprint}"])`);
}

export async function postNative(page, control, endpoint, expected = 303) {
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.url() === endpoint
      && candidate.request().method() === "POST"),
    control.click(),
  ]);
  privateResponse(response, expected);
  await page.waitForLoadState("domcontentloaded");
  return response;
}

export async function begin(page, base, blueprint) {
  const listUrl = new URL("/pt-BR/exams", base).href;
  const startUrl = new URL("/pt-BR/exams/practical/start", base).href;
  privateResponse(await page.goto(listUrl));
  const form = startForm(page, blueprint);
  await form.waitFor();
  const csrf = await form.locator('[name="csrf"]').inputValue();
  privateResponse(await page.context().request.post(startUrl, {
    form: {blueprint, csrf: "forged"}, maxRedirects: 0,
  }), 403);
  await postNative(page, form.locator('button[type="submit"]'), startUrl);
  await page.waitForURL(url => /^\/pt-BR\/exams\/practical\/[0-9a-f-]{36}$/.test(url.pathname));
  const attemptUrl = page.url();
  const attempt = new URL(attemptUrl).pathname.split("/").pop();
  assert.match(attempt, UUID);
  return {attempt, attemptUrl, blueprint, csrf, listUrl, startUrl};
}

function seconds(page) {
  return page.locator("#exam-countdown").getAttribute("data-seconds")
    .then(value => Number(value));
}

async function verifyRunningTimer(page) {
  const initial = await seconds(page);
  assert(Number.isSafeInteger(initial) && initial > 0,
    "the practical countdown must begin before the authoritative deadline");
  await page.waitForFunction(before => {
    const value = Number(document.querySelector("#exam-countdown")?.getAttribute("data-seconds"));
    return Number.isSafeInteger(value) && value < before;
  }, initial, {timeout: 6_000});
  assert((await seconds(page)) >= 0);
}

function withdraw(blueprint, available) {
  assert.match(blueprint, UUID);
  const changed = fixtureSql(`UPDATE examination.practical_blueprint
    SET available=${available ? "true" : "false"}
    WHERE id='${blueprint}'::uuid RETURNING id`);
  assert.equal(changed, blueprint);
}

async function verifyManualGrade(ownerContext, otherContext, base, blueprint) {
  const page = await ownerContext.newPage();
  try {
    const started = await begin(page, base, blueprint);
    privateResponse(await otherContext.request.get(started.attemptUrl), 404);

    // Starting the same released recipe is an idempotent resume of the exact membership attempt.
    const replay = await ownerContext.request.post(started.startUrl, {
      form: {blueprint, csrf: started.csrf}, maxRedirects: 0,
    });
    privateResponse(replay, 303);
    assert.equal(new URL(replay.headers().location, base).href, started.attemptUrl);

    // Availability controls discovery only. The owner keeps the durable attempt and can resume it.
    withdraw(blueprint, false);
    privateResponse(await page.goto(started.listUrl));
    const resumed = page.locator(`#practical-blueprints a[href$="/${started.attempt}"]`);
    await resumed.waitFor();
    const otherList = await otherContext.request.get(started.listUrl);
    privateResponse(otherList);
    assert(!(await otherList.text()).includes(blueprint));
    withdraw(blueprint, true);
    privateResponse(await page.goto(started.attemptUrl));

    await workerUntil(page, "ready");
    await page.locator("#practical-exam").waitFor();
    assert.equal(await page.locator('[data-practical-result="durable"]').count(), 0);
    const activeBootstrap = await page.locator("#catalog-data").textContent();
    assert.doesNotMatch(activeBootstrap, /"(?:result|score|maximum|criteria)"\s*:/,
      "active hydration data must not expose practical grading fields");
    const portugueseRemaining = await seconds(page);
    const englishUrl = new URL(started.attemptUrl);
    englishUrl.pathname = englishUrl.pathname.replace("/pt-BR/", "/en-US/");
    privateResponse(await page.goto(englishUrl.href));
    assert.equal(new URL(page.url()).pathname.split("/").pop(), started.attempt);
    assert.equal(await state(page, "ready").count(), 1);
    assert((await seconds(page)) <= portugueseRemaining,
      "localized reload must retain the canonical attempt and authoritative deadline");
    assert.equal(await page.locator('[data-practical-result="durable"]').count(), 0);
    privateResponse(await page.goto(started.attemptUrl));
    await page.locator("#lab-terminal").waitFor();
    const timer = verifyRunningTimer(page);
    const terminal = page.locator("#lab-terminal");
    assert.equal(await terminal.getAttribute("data-terminal-state"), "disconnected");
    await terminal.locator("[data-terminal-connect]").click();
    await page.locator('#lab-terminal[data-terminal-state="connected"]').waitFor();

    // This is the existing defensive integrity exercise: copy data and record its digest.
    await typeCommand(page, "cat /input/candidate-b > /work/release");
    await typeCommand(page, "sha256sum /work/release | cut -d ' ' -f 1 > /work/checksum");
    await typeCommand(page, "printf '%s\\n' 'practical-exam-ready'");
    await waitForOutputLine(page, "practical-exam-ready", 5_000);
    await timer;
    assert.equal(await state(page, "ready").count(), 1,
      "the timer and writable terminal must coexist on the owned attempt page");
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await page.screenshot({
        path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/practical-examination-active.png`,
        fullPage: true,
      });
    }

    const submit = page.locator('#practical-exam-submit button[type="submit"]');
    const submitUrl = started.attemptUrl;
    const submitCsrf = await page.locator('#practical-exam-submit [name="csrf"]').inputValue();
    privateResponse(await ownerContext.request.post(submitUrl, {
      form: {csrf: "forged"}, maxRedirects: 0,
    }), 403);
    const foreignCsrf = await formKey(otherContext, `practical-exam-submit/${started.attempt}`);
    privateResponse(await otherContext.request.post(submitUrl, {
      form: {csrf: foreignCsrf}, maxRedirects: 0,
    }), 404);
    await postNative(page, submit, submitUrl);
    await state(page, "capturing").waitFor();
    assert.equal(await page.locator("#lab-terminal").count(), 0,
      "manual submission must remove terminal authority immediately");

    await workerUntil(page, "completed");
    await page.locator(".practical-score").waitFor();
    assert.match(await page.locator(".practical-score").textContent(), /100\s*\/\s*100/);
    assert.equal(await page.locator('[data-practical-result="durable"]').count(), 1);
    assert.deepEqual(await page.locator(".practical-criteria code").allTextContents(), ["release", "checksum"]);
    assert.deepEqual(await page.locator(".practical-criteria strong").allTextContents(), ["70/70", "30/30"]);
    const result = await page.locator("#practical-exam").innerText();
    privateResponse(await ownerContext.request.post(submitUrl, {
      form: {csrf: submitCsrf}, maxRedirects: 0,
    }), 303);
    privateResponse(await page.reload());
    assert.equal(await page.locator("#practical-exam").innerText(), result);
    privateResponse(await otherContext.request.get(submitUrl), 404);
    privateResponse(await page.goto(started.listUrl));
    const retake = startForm(page, blueprint);
    assert.equal(await retake.locator('[name="previous"]').inputValue(), started.attempt);
    assert.equal(await retake.getByRole("button", {name: "Refazer prova prática"}).count(), 1);
    const grade = page.locator(`#exam-history a[href^="/pt-BR/exams/practical/${started.attempt}"]`);
    assert.match(await grade.locator("xpath=ancestor::tr").innerText(), /100%/);
    await grade.click();
    assert.equal(await page.locator("#practical-exam").innerText(), result);
    runWorker();
    assert.equal(execFileSync("docker", [
      "ps", "-aq", "--filter", `name=^/matrix-lab-${started.attempt}$`,
    ], {encoding: "utf8", timeout: 30_000}).trim(), "",
    "the completed practical runtime must be cleaned up");

    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await page.setViewportSize({width: 320, height: 900});
      await page.screenshot({
        path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/practical-examination-result-mobile.png`,
        fullPage: true,
      });
      assert.equal(await page.evaluate(() => document.documentElement.scrollWidth
        <= document.documentElement.clientWidth), true,
      "the practical result must not overflow a narrow viewport");
    }
  } finally {
    await page.close();
  }
}

async function verifyUnsealedExpiry(ownerContext, otherContext, base, blueprint) {
  const page = await ownerContext.newPage();
  try {
    const started = await begin(page, base, blueprint);
    privateResponse(await otherContext.request.get(started.attemptUrl), 404);
    const validCsrf = await formKey(ownerContext, `practical-exam-submit/${started.attempt}`);
    const initial = await seconds(page);
    assert(initial > 0 && initial <= 5,
      "the disposable short fixture must exercise its real near-term deadline");
    const deadline = performance.now() + 8_000;
    do {
      await delay(200);
      privateResponse(await page.reload());
      if (await state(page, "expired").count() === 1) break;
    } while (performance.now() < deadline);
    await state(page, "expired").waitFor();
    assert.equal(await page.locator("#lab-terminal").count(), 0);
    assert.equal(await page.locator(".practical-score").count(), 0,
      "an unsealed expiry is not a zero score");
    await page.getByText("Nenhuma pontuação foi registrada", {exact: false}).waitFor();
    privateResponse(await ownerContext.request.post(started.attemptUrl, {
      form: {csrf: validCsrf},
      maxRedirects: 0,
    }), 409);
    assert.equal(fixtureSql(`SELECT (result IS NULL AND NOT EXISTS(
      SELECT FROM simulation.submission s WHERE s.attempt_id=a.id))::text
      FROM simulation.attempt a WHERE a.id='${started.attempt}'::uuid`), "true");
    runWorker();
    privateResponse(await page.reload());
    await state(page, "expired").waitFor();
    assert.equal(await page.locator(".practical-score").count(), 0);
    assert.equal(fixtureSql(`SELECT (result IS NULL AND NOT EXISTS(
      SELECT FROM simulation.submission s WHERE s.attempt_id=a.id))::text
      FROM simulation.attempt a WHERE a.id='${started.attempt}'::uuid`), "true");
  } finally {
    await page.close();
  }
}

export async function verifyPracticalExamination(ownerContext, otherContext, base) {
  assert(process.env.TEST_TERMINAL_ORIGIN,
    "the practical exam browser drill requires the same-origin terminal gateway");
  const blueprint = fixtureId("TEST_PRACTICAL_BLUEPRINT");
  const shortBlueprint = fixtureId("TEST_PRACTICAL_SHORT_BLUEPRINT");
  await verifyManualGrade(ownerContext, otherContext, base, blueprint);
  await verifyUnsealedExpiry(ownerContext, otherContext, base, shortBlueprint);
  console.log("Practical exam timer, terminal, replay, manual grade, expiry and ownership passed.");
}
