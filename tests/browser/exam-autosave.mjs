import assert from "node:assert/strict";
import {randomBytes, randomUUID} from "node:crypto";
import {fixtureSql, forceDeadline, privateResponse, runDeadlineWorker} from "./examination.mjs";

const STRICT_BLUEPRINT = "90000000-0000-4000-8000-000000000029";
const DEADLINE_BLUEPRINT = "90000000-0000-4000-8000-000000000030";
const GRADING_MATERIAL = [
  "O princípio do privilégio mínimo concede apenas as permissões necessárias para a tarefa.",
  "O acesso irrestrito amplia o impacto de credenciais comprometidas.",
  "Um RoleBinding concede as permissões de um papel dentro de um namespace.",
  "Um Node representa uma máquina que executa cargas de trabalho.",
  "correct_option_id", "correct_feedback", "incorrect_feedback",
];

function noGradingMaterial(document) {
  for (const material of GRADING_MATERIAL) {
    assert(!document.includes(material), "an active examination exposed grading material");
  }
}

function autosaveParameters(request) {
  return new URLSearchParams(request.postData() ?? "");
}

function uncheckedFlag(fields) {
  const value = fields.get("flagged");
  return value === null || value === "false";
}

function isAutosave(response, answerUrl, predicate = () => true) {
  const request = response.request();
  return response.url() === answerUrl
    && request.method() === "POST"
    && request.headers()["accept"] === "application/json"
    && predicate(autosaveParameters(request));
}

async function assertAutosaveSuccess(response) {
  privateResponse(response);
  assert.match(response.headers()["content-type"] ?? "", /^application\/json\b/);
  const body = await response.json();
  assert.deepEqual(Object.keys(body), ["revision"], "autosave success must expose only its revision");
  assert(Number.isSafeInteger(body.revision) && body.revision >= 0);
  return body.revision;
}

async function readyForm(page) {
  const form = page.locator("form[data-exam-autosave]");
  await form.waitFor();
  await page.waitForFunction(() =>
    document.querySelector("form[data-exam-autosave]")?.getAttribute("data-autosave-ready") === "true");
  assert.equal(await form.getAttribute("method"), "post");
  assert(await form.getAttribute("action"));
  assert.match(await page.locator("[data-exam-finish-hint]").textContent(),
    /Alterações são salvas automaticamente/u);
  await form.getByRole("button", {name: "Salvar resposta", exact: true}).waitFor();
  return form;
}

async function waitForState(page, state) {
  await page.locator(`[data-exam-autosave-status][data-state="${state}"]`).waitFor();
}

function answerState(attempt) {
  return fixtureSql(`SELECT coalesce(selected_option,'')||'|'||flagged::text||'|'||answer_revision::text
    FROM examination.attempt_item WHERE attempt_id='${attempt}'::uuid AND ordinal=1`);
}

function within(promise, milliseconds, message) {
  let timer;
  return Promise.race([
    promise,
    new Promise((_, reject) => {
      timer = setTimeout(() => reject(new Error(message)), milliseconds);
    }),
  ]).finally(() => clearTimeout(timer));
}

async function startStrict(page, base, blueprint) {
  const listUrl = new URL("/pt-BR/exams", base).href;
  privateResponse(await page.goto(listUrl));
  const start = page.locator(`form:has(input[name="blueprint"][value="${blueprint}"])`);
  await start.getByRole("button", {name: "Iniciar simulado", exact: true}).waitFor();
  const startUrl = new URL("/pt-BR/exams/start", base).href;
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.url() === startUrl
      && candidate.request().method() === "POST"),
    start.getByRole("button", {name: "Iniciar simulado", exact: true}).click(),
  ]);
  privateResponse(response, 303);
  await page.waitForURL(url => /^\/pt-BR\/exams\/[0-9a-f-]{36}$/.test(url.pathname));
  const url = new URL(page.url());
  url.search = "";
  return {attempt: url.pathname.split("/").pop(), attemptUrl: url.href, answerUrl: `${url.href}/answer`};
}

async function verifyUncertainAcknowledgement(page, answerUrl, attempt) {
  let intercepted = false;
  await page.route(answerUrl, async route => {
    if (!intercepted && route.request().method() === "POST"
        && route.request().headers()["accept"] === "application/json") {
      intercepted = true;
      const serverResponse = await route.fetch();
      assert.equal(serverResponse.status(), 200, "the hidden acknowledgement follows a committed save");
      await route.abort("failed");
      return;
    }
    await route.continue();
  });

  const form = await readyForm(page);
  await form.locator('input[name="flagged"]').uncheck();
  await waitForState(page, "retry");
  assert(intercepted, "the synthetic network drop must intercept the autosave acknowledgement");
  const committed = answerState(attempt);
  assert.match(committed, /^all\|false\|\d+$/,
    "the server save must survive a dropped acknowledgement");

  const retry = page.locator("[data-exam-autosave-retry]");
  await retry.waitFor({state: "visible"});
  const replayResponse = page.waitForResponse(response => isAutosave(response, answerUrl,
    fields => fields.get("choice") === "all" && uncheckedFlag(fields)));
  await retry.click();
  const replayRevision = await assertAutosaveSuccess(await replayResponse);
  assert.equal(committed, `all|false|${replayRevision}`,
    "an idempotent retry must acknowledge the already committed revision");
  await waitForState(page, "saved");
  await page.unroute(answerUrl);
  return replayRevision;
}

async function verifyInFlightNavigation(page, answerUrl, attempt, revisionBefore) {
  let unblock;
  const gate = new Promise(resolve => { unblock = resolve; });
  let sawBlockedRequest;
  const blockedRequest = new Promise(resolve => { sawBlockedRequest = resolve; });
  let blocked = false;
  await page.route(answerUrl, async route => {
    const request = route.request();
    if (!blocked && request.method() === "POST"
        && request.headers()["accept"] === "application/json") {
      blocked = true;
      sawBlockedRequest(autosaveParameters(request));
      await gate;
    }
    await route.continue();
  });

  const form = await readyForm(page);
  await form.locator('input[name="choice"][value="least"]').check();
  const first = await within(blockedRequest, 5000, "autosave did not enter the synthetic in-flight gate");
  assert.equal(first.get("revision"), String(revisionBefore));
  assert.equal(first.get("choice"), "least");
  assert(uncheckedFlag(first));
  await waitForState(page, "saving");

  const latestResponse = page.waitForResponse(response => isAutosave(response, answerUrl,
    fields => fields.get("choice") === "least" && fields.get("flagged") === "true"));
  await form.locator('input[name="flagged"]').check();
  const nextUrl = new URL(page.url());
  nextUrl.searchParams.set("question", "2");
  const navigated = page.waitForURL(nextUrl.href).then(() => true);
  const click = page.locator('a[href$="?question=2"]').click();
  assert.equal(await Promise.race([
    navigated,
    new Promise(resolve => setTimeout(() => resolve(false), 150)),
  ]), false, "question navigation must wait for the in-flight answer and its coalesced successor");

  unblock();
  // Navigation can dispose of the response body before Playwright reads it.
  // The last request's expected revision and PostgreSQL prove the transition.
  const acknowledged = await latestResponse;
  privateResponse(acknowledged);
  const latestRevision = Number(autosaveParameters(acknowledged.request()).get("revision")) + 1;
  assert(latestRevision > revisionBefore);
  await navigated;
  await click;
  assert.equal(answerState(attempt), `least|true|${latestRevision}`,
    "navigation must preserve the newest selection and flag, not the in-flight snapshot");
  await page.unroute(answerUrl);
  return latestRevision;
}

async function finishWithPendingAnswer(page, answerUrl, submitUrl, attempt) {
  let unblock;
  const gate = new Promise(resolve => { unblock = resolve; });
  let sawAnswer;
  const answerStarted = new Promise(resolve => { sawAnswer = resolve; });
  let blocked = false;
  await page.route(answerUrl, async route => {
    if (!blocked && route.request().method() === "POST"
        && route.request().headers()["accept"] === "application/json") {
      blocked = true;
      sawAnswer();
      await gate;
    }
    await route.continue();
  });

  let submitStarted = false;
  const observeSubmit = request => {
    if (request.url() === submitUrl && request.method() === "POST") submitStarted = true;
  };
  page.on("request", observeSubmit);
  const form = await readyForm(page);
  await form.locator('input[name="choice"][value="binding"]').check();
  await form.locator('input[name="flagged"]').check();
  const answerResponse = page.waitForResponse(response => isAutosave(response, answerUrl,
    fields => fields.get("choice") === "binding" && fields.get("flagged") === "true"));
  const submitResponse = page.waitForResponse(response => response.url() === submitUrl
    && response.request().method() === "POST");
  const finish = page.locator('form[action$="/submit"]');
  const click = finish.getByRole("button", {name: "Finalizar simulado", exact: true}).click();
  await within(answerStarted, 5000, "finalization did not flush its pending answer");
  assert.equal(submitStarted, false, "finalization must not overtake the pending answer save");
  noGradingMaterial(await page.content());
  unblock();
  const acknowledged = await answerResponse;
  privateResponse(acknowledged);
  const savedRevision = Number(autosaveParameters(acknowledged.request()).get("revision")) + 1;
  assert(Number.isSafeInteger(savedRevision) && savedRevision > 0);
  privateResponse(await submitResponse, 303);
  await click;
  await page.locator(".exam-result").waitFor();
  assert.equal(fixtureSql(`SELECT coalesce(selected_option,'')||'|'||flagged::text||'|'||answer_revision::text
    FROM examination.attempt_item WHERE attempt_id='${attempt}'::uuid AND ordinal=2`),
  `binding|true|${savedRevision}`, "finalization must score the latest pending answer and flag");
  page.off("request", observeSubmit);
  await page.unroute(answerUrl);
}

async function verifyDeadline(page, context, base) {
  const {attempt, attemptUrl, answerUrl} = await startStrict(page, base, DEADLINE_BLUEPRINT);
  const form = await readyForm(page);
  noGradingMaterial(await page.content());
  const firstSave = page.waitForResponse(response => isAutosave(response, answerUrl,
    fields => fields.get("choice") === "least" && fields.get("flagged") === "true"));
  await form.locator('input[name="choice"][value="least"]').check();
  await form.locator('input[name="flagged"]').check();
  const savedRevision = await assertAutosaveSuccess(await firstSave);
  await waitForState(page, "saved");

  const answerCsrf = await form.locator('[name="csrf"]').inputValue();
  forceDeadline(attempt, DEADLINE_BLUEPRINT);
  const rejectedSave = page.waitForResponse(response => isAutosave(response, answerUrl,
    fields => fields.get("choice") === "all"));
  await form.locator('input[name="choice"][value="all"]').check();
  const closed = await rejectedSave;
  privateResponse(closed, 409);
  noGradingMaterial(await closed.text());
  await waitForState(page, "closed");
  assert.equal(answerState(attempt), `least|true|${savedRevision}`,
    "the authoritative deadline must reject a later browser save");

  const studyUrl = new URL("/pt-BR/readiness", base).href;
  privateResponse(await context.request.get(studyUrl), 200);
  const late = await context.request.post(answerUrl, {
    headers: {Accept: "application/json"},
    form: {ordinal: "1", revision: String(savedRevision), choice: "all", flagged: "true", csrf: answerCsrf},
    maxRedirects: 0,
  });
  privateResponse(late, 409);
  noGradingMaterial(await late.text());

  privateResponse(await page.reload());
  assert.equal(await page.locator("form[data-exam-autosave]").count(), 0);
  assert.equal(await page.locator(".exam-readonly").count(), 1);
  noGradingMaterial(await page.content());
  runDeadlineWorker();
  privateResponse(await page.goto(attemptUrl));
  await page.locator('[data-completion-source="deadline"]').waitFor();
  assert.equal(await page.locator("form[data-exam-autosave]").count(), 0);
}

export async function verifyExamAutosave(browser, base) {
  assert(browser, "exam autosave verification requires the running Chromium browser");
  const tenant = randomUUID();
  const learner = randomUUID();
  const token = randomBytes(32).toString("hex");
  const inserted = fixtureSql(`WITH member AS (
      INSERT INTO identity.membership(tenant_id,user_id)
      VALUES ('${tenant}'::uuid,'${learner}'::uuid) RETURNING *
    )
    INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at)
    SELECT digest('${token}','sha256'),tenant_id,user_id,clock_timestamp()+interval '30 minutes'
    FROM member RETURNING user_id`);
  assert.equal(inserted, learner, "the isolated autosave learner must be created exactly once");

  const context = await browser.newContext();
  await context.addCookies([{
    name: "__Host-matrix", value: token,
    url: new URL("/", base).href.replace(/^http:/, "https:"),
    secure: true, httpOnly: true, sameSite: "Strict",
  }]);
  const page = await context.newPage();
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  try {
    const {attempt, attemptUrl, answerUrl} = await startStrict(page, base, STRICT_BLUEPRINT);
    const submitUrl = `${attemptUrl}/submit`;
    let form = await readyForm(page);
    noGradingMaterial(await page.content());

    const initialSave = page.waitForResponse(response => isAutosave(response, answerUrl,
      fields => fields.get("choice") === "least" && fields.get("flagged") === "true"));
    await form.locator('input[name="choice"][value="least"]').check();
    await form.locator('input[name="flagged"]').check();
    const initialRevision = await assertAutosaveSuccess(await initialSave);
    await waitForState(page, "saved");
    assert.equal(await form.locator('[name="revision"]').inputValue(), String(initialRevision));
    const questionLink = page.getByRole("link", {name: "Questão 1, respondida, marcada", exact: true});
    assert.equal(await questionLink.getAttribute("aria-current"), "step");
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await page.screenshot({
        path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/exam-autosave-saved.png`,
        fullPage: true,
      });
    }
    const desktopViewport = page.viewportSize();
    assert(desktopViewport);
    await page.setViewportSize({width: 390, height: 844});
    assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    assert(await page.locator('[data-exam-autosave-status][data-state="saved"]').isVisible());
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await page.screenshot({
        path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/exam-autosave-mobile.png`,
        fullPage: true,
      });
    }
    await page.setViewportSize(desktopViewport);

    // Progressive enhancement is additive: an ordinary form replay remains a native redirect.
    const csrf = await form.locator('[name="csrf"]').inputValue();
    privateResponse(await context.request.post(answerUrl, {
      form: {ordinal: "1", revision: String(initialRevision), choice: "least", flagged: "true", csrf},
      maxRedirects: 0,
    }), 303);
    privateResponse(await page.reload());
    form = await readyForm(page);
    assert(await form.locator('input[name="choice"][value="least"]').isChecked());
    assert(await form.locator('input[name="flagged"]').isChecked());
    assert.equal(await form.locator('[name="revision"]').inputValue(), String(initialRevision));

    // Two independent tabs surface an optimistic conflict without overwriting saved data.
    const stale = await context.newPage();
    try {
      privateResponse(await stale.goto(`${attemptUrl}?question=1`));
      const staleForm = await readyForm(stale);
      const primarySave = page.waitForResponse(response => isAutosave(response, answerUrl,
        fields => fields.get("choice") === "all" && fields.get("flagged") === "true"));
      await form.locator('input[name="choice"][value="all"]').check();
      const primaryRevision = await assertAutosaveSuccess(await primarySave);
      await waitForState(page, "saved");

      const conflictResponse = stale.waitForResponse(response => isAutosave(response, answerUrl,
        fields => fields.get("choice") === "least" && uncheckedFlag(fields)));
      await staleForm.locator('input[name="flagged"]').uncheck();
      const conflict = await conflictResponse;
      privateResponse(conflict, 409);
      noGradingMaterial(await conflict.text());
      await waitForState(stale, "conflict");
      assert.equal(answerState(attempt), `all|true|${primaryRevision}`,
        "a stale tab must not overwrite the saved answer");
      const reload = stale.locator("[data-exam-autosave-reload]");
      await reload.waitFor({state: "visible"});
      await Promise.all([stale.waitForNavigation(), reload.click()]);
      const reloaded = await readyForm(stale);
      assert(await reloaded.locator('input[name="choice"][value="all"]').isChecked());
      assert(await reloaded.locator('input[name="flagged"]').isChecked());
    } finally {
      await stale.close();
    }

    const acknowledgedRevision = await verifyUncertainAcknowledgement(page, answerUrl, attempt);
    await verifyInFlightNavigation(page, answerUrl, attempt, acknowledgedRevision);
    noGradingMaterial(await page.content());

    const strictStudyUrl = new URL("/pt-BR/readiness", base).href;
    privateResponse(await context.request.get(strictStudyUrl), 423);
    await finishWithPendingAnswer(page, answerUrl, submitUrl, attempt);
    assert.equal(await page.locator('[data-completion-source="manual"]').count(), 1);
    privateResponse(await context.request.get(strictStudyUrl));

    await verifyDeadline(page, context, base);
    assert.deepEqual(errors, []);
    console.log("Exam autosave coalescing, retry, conflict, navigation, finalization and deadline behavior passed.");
  } finally {
    await context.close();
    const removed = fixtureSql(`DELETE FROM identity.membership
      WHERE tenant_id='${tenant}'::uuid AND user_id='${learner}'::uuid RETURNING user_id`);
    assert.equal(removed, learner, "the isolated autosave learner must be removed exactly once");
  }
}
