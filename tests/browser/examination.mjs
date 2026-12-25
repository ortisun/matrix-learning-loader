import assert from "node:assert/strict";
import {createHash} from "node:crypto";
import {execFileSync, spawn} from "node:child_process";

const BLUEPRINT = "90000000-0000-4000-8000-000000000028";
const AUTOMATIC_BLUEPRINT = "90000000-0000-4000-8000-000000000031";
const TITLE = "Simulado teórico de demonstração";
const AUTOMATIC_TITLE = "Simulado automático de demonstração";
const FIRST_FEEDBACK = "O princípio do privilégio mínimo concede apenas as permissões necessárias para a tarefa.";
const SECOND_FEEDBACK = "Um RoleBinding concede as permissões de um papel dentro de um namespace.";
const INCORRECT_FEEDBACK = ["O acesso irrestrito amplia o impacto de credenciais comprometidas.",
  "Um Node representa uma máquina que executa cargas de trabalho."];
const REPLACEMENT_FEEDBACK = "timed-exam-private-replacement-key";

export function privateResponse(response, status = 200) {
  assert.equal(response.status(), status);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
}

function noGradingMaterial(html) {
  for (const feedback of [FIRST_FEEDBACK, SECOND_FEEDBACK, REPLACEMENT_FEEDBACK, ...INCORRECT_FEEDBACK]) {
    assert(!html.includes(feedback), "learner response contains feedback before finalization");
  }
  assert.doesNotMatch(html, /correct_option_id|correct_feedback|incorrect_feedback/);
}

async function privateQuestionResponse(response, status) {
  privateResponse(response, status);
  noGradingMaterial(await response.text());
}

function csrfFor(session, scope) {
  assert(session, "the isolated browser fixture session is required");
  return createHash("sha256").update(`matrix.note.form.v1:${session}${scope}`).digest("hex");
}

export function fixtureSql(query) {
  const container = process.env.ASSESSMENT_TEST_DB;
  assert.match(container ?? "", /^matrix-web-[0-9a-f-]{36}$/,
    "fixture mutation is restricted to the disposable web verification database");
  return execFileSync("docker", ["exec", container, "psql", "-U", "postgres", "-XAtq",
    "-v", "ON_ERROR_STOP=1", "-c", query],
  {encoding: "utf8", timeout: 30000, stdio: "pipe"}).trim();
}

function changeSourceKey(replacement) {
  const [choice, correct, incorrect] = replacement
    ? ["all", REPLACEMENT_FEEDBACK, REPLACEMENT_FEEDBACK]
    : ["least", FIRST_FEEDBACK, INCORRECT_FEEDBACK[0]];
  const changed = fixtureSql(`
    UPDATE assessment.item_key
    SET correct_option_id='${choice}', correct_feedback='${correct}', incorrect_feedback='${incorrect}'
    WHERE program_id='cks' AND curriculum_version='1.37'
      AND objective_id='setup-5' AND item_id='qa-timed-exam-1' AND revision=1 AND locale='pt-BR'
    RETURNING item_id;
  `);
  assert.equal(changed, "qa-timed-exam-1", "only the dedicated synthetic source key must change");
}

export function forceDeadline(attempt, blueprint = BLUEPRINT) {
  assert.match(attempt, /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/);
  assert.match(blueprint, /^[0-9a-f-]{36}$/);
  const changed = fixtureSql(`
      BEGIN;
      ALTER TABLE examination.attempt DISABLE TRIGGER protect_attempt_snapshot;
      UPDATE examination.attempt
      SET started_at=clock_timestamp()-interval '5 minutes',
          deadline_at=clock_timestamp()-interval '1 second'
      WHERE id='${attempt}'::uuid AND blueprint_id='${blueprint}'::uuid
      RETURNING id;
      ALTER TABLE examination.attempt ENABLE TRIGGER protect_attempt_snapshot;
      COMMIT;
    `);
  assert.equal(changed, attempt, "only the exact synthetic examination attempt must expire");
}

function startManualFinalization(attempt, token) {
  assert.match(attempt, /^[0-9a-f-]{36}$/);
  assert.match(token, /^[a-f0-9]{64}$/);
  const container = process.env.ASSESSMENT_TEST_DB;
  assert.match(container ?? "", /^matrix-web-[0-9a-f-]{36}$/);
  const child = spawn("docker", ["exec", "-i", container, "psql", "-U", "postgres",
    "-XAtq", "-v", "ON_ERROR_STOP=1"], {stdio: ["pipe", "pipe", "pipe"]});
  let output = "";
  let failed = false;
  let readySettled = false;
  let resolveReady;
  let rejectReady;
  const ready = new Promise((resolve, reject) => {
    resolveReady = resolve;
    rejectReady = reject;
  });
  const timer = setTimeout(() => {
    if (!readySettled) {
      readySettled = true;
      rejectReady(new Error("timed out waiting for manual examination preparation"));
    }
  }, 4000);
  child.stdout.setEncoding("utf8");
  child.stdout.on("data", chunk => {
    output += chunk;
    if (!readySettled && output.includes("MANUAL_FINALIZATION_READY")) {
      readySettled = true;
      clearTimeout(timer);
      resolveReady();
    }
  });
  child.stderr.on("data", () => { failed = true; });
  child.stdin.on("error", error => {
    failed = true;
    if (!readySettled) {
      readySettled = true;
      clearTimeout(timer);
      rejectReady(error);
    }
  });
  child.once("error", error => {
    failed = true;
    if (!readySettled) {
      readySettled = true;
      clearTimeout(timer);
      rejectReady(error);
    }
  });
  const exited = new Promise(resolve => child.once("close", (code, signal) => {
    if (!readySettled) {
      readySettled = true;
      clearTimeout(timer);
      rejectReady(new Error("manual examination preparation exited before locking"));
    }
    resolve({code, signal});
  }));
  child.stdin.write(`BEGIN;
SELECT 1/(status='ready')::integer AS ready
FROM examination.prepare_submission('${token}','${attempt}'::uuid) \\gset
\\echo MANUAL_FINALIZATION_READY
`);
  return {child, ready, exited, failed: () => failed};
}

async function rollbackManualFinalization(locker) {
  if (locker.child.exitCode === null) locker.child.stdin.end("ROLLBACK;\n\\q\n");
  let outcome = await Promise.race([
    locker.exited,
    new Promise(resolve => setTimeout(() => resolve(null), 5000)),
  ]);
  if (outcome === null) {
    locker.child.kill("SIGTERM");
    outcome = await locker.exited;
  }
  assert.equal(outcome.code, 0, "manual examination preparation did not roll back cleanly");
  assert.equal(locker.failed(), false, "manual examination preparation reported an error");
}

export function runDeadlineWorker() {
  const binary = process.env.EXAM_WORKER_BIN;
  const database = process.env.EXAM_WORKER_DATABASE_URL;
  assert(binary?.startsWith("/"), "EXAM_WORKER_BIN must be an absolute fixture path");
  assert(database, "EXAM_WORKER_DATABASE_URL is required");
  execFileSync(binary, ["--once"], {
    encoding: "utf8",
    timeout: 30000,
    stdio: "pipe",
    env: {...process.env, DATABASE_URL: database},
  });
}

async function answerValues(page) {
  const form = page.locator('form[action$="/answer"]');
  const values = {};
  for (const name of ["ordinal", "revision", "csrf"]) {
    values[name] = await form.locator(`[name="${name}"]`).inputValue();
  }
  return {form, values};
}

export async function clickPost(page, form, button, endpoint) {
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST" && response.url() === endpoint),
    form.getByRole("button", {name: button, exact: true}).click(),
  ]);
  privateResponse(response, 303);
  await page.waitForLoadState("domcontentloaded");
  return response;
}

async function verifyCountdown(learner, url) {
  const page = await learner.newPage();
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  try {
    const response = await page.goto(url);
    privateResponse(response);
    noGradingMaterial(await response.text());
    const timer = page.locator('time[datetime^="PT"]');
    assert.equal(await timer.count(), 1);
    const timestamp = await timer.getAttribute("datetime");
    assert.match(timestamp, /^PT\d+S$/);
    const initial = Number(timestamp.slice(2, -1));
    assert(initial > 0, "the advisory timer must start before the authoritative deadline");
    await page.waitForFunction(seconds => {
      const value = document.querySelector('time[datetime^="PT"]')?.getAttribute("datetime");
      return /^PT\d+S$/.test(value ?? "") && Number(value.slice(2, -1)) < seconds;
    }, initial, {timeout: 6000});
    assert.equal(page.url(), url, "the countdown must update without a navigation");
    noGradingMaterial(await page.content());
    assert.deepEqual(errors, []);
  } finally {
    await page.close();
  }
}

export async function verifyExamination(administrator, learner, anonymousPage, base) {
  const listUrl = new URL("/pt-BR/exams", base).href;
  privateResponse(await anonymousPage.request.get(listUrl), 401);
  const browser = learner.browser();
  assert(browser, "examination verification requires the running browser");
  const context = await browser.newContext({javaScriptEnabled: false});
  try {
    await context.addCookies(await learner.cookies());
    const page = await context.newPage();
    const listing = await page.goto(listUrl);
    privateResponse(listing);
    noGradingMaterial(await listing.text());
    await page.getByText(TITLE, {exact: true}).waitFor();
    const startForm = page.locator(`form:has(input[name="blueprint"][value="${BLUEPRINT}"])`);
    assert.equal(await startForm.locator('[name="blueprint"]').inputValue(), BLUEPRINT);
    const startCsrf = await startForm.locator('[name="csrf"]').inputValue();
    const startUrl = new URL("/pt-BR/exams/start", base).href;
    privateResponse(await learner.request.post(startUrl, {
      form: {blueprint: BLUEPRINT, csrf: "forged"}, maxRedirects: 0,
    }), 403);
    privateResponse(await anonymousPage.request.post(startUrl, {
      form: {blueprint: BLUEPRINT, csrf: startCsrf}, maxRedirects: 0,
    }), 401);
    await clickPost(page, startForm, "Iniciar simulado", startUrl);
    await page.waitForURL(url => /^\/pt-BR\/exams\/[0-9a-f-]{36}$/.test(url.pathname));
    const attemptUrl = new URL(page.url());
    attemptUrl.search = "";
    const attempt = attemptUrl.pathname.split("/").pop();
    assert.notEqual(attempt, BLUEPRINT);
    const answerUrl = attemptUrl.href + "/answer";
    const submitUrl = attemptUrl.href + "/submit";
    const questionUrl = ordinal => `${attemptUrl.href}?question=${ordinal}`;
    const postAnswer = form => learner.request.post(answerUrl, {form, maxRedirects: 0});
    privateResponse(await anonymousPage.request.get(attemptUrl.href), 401);
    privateResponse(await administrator.request.get(attemptUrl.href), 404);

    const firstPage = await page.goto(questionUrl(1));
    privateResponse(firstPage);
    noGradingMaterial(await firstPage.text());
    await page.getByText("Qual princípio limita permissões?", {exact: true}).waitFor();
    assert.equal(await page.locator("[data-exam-finish-hint]").textContent(),
      "Salve a resposta antes de mudar de questão ou finalizar o simulado.");
    const initial = await answerValues(page);
    assert.equal(initial.values.ordinal, "1");
    assert.equal(initial.values.revision, "0");
    // The run must keep its original key even if an operator changes the source.
    changeSourceKey(true);
    const firstAnswer = {...initial.values, choice: "least", flagged: "true"};
    privateResponse(await anonymousPage.request.post(answerUrl, {form: firstAnswer, maxRedirects: 0}), 401);
    privateResponse(await anonymousPage.request.post(submitUrl, {form: {csrf: "forged"}, maxRedirects: 0}), 401);
    privateResponse(await postAnswer({...firstAnswer, csrf: "forged"}), 403);
    await privateQuestionResponse(await postAnswer({...firstAnswer, choice: "nonexistent"}), 422);
    privateResponse(await administrator.request.post(answerUrl, {form: {...firstAnswer,
      csrf: csrfFor(process.env.TEST_CATALOG_SESSION, `exam-answer/${attempt}/1`)}, maxRedirects: 0}), 404);
    privateResponse(await administrator.request.post(submitUrl, {form: {
      csrf: csrfFor(process.env.TEST_CATALOG_SESSION, `exam-submit/${attempt}`)}, maxRedirects: 0}), 404);

    await initial.form.locator('input[name="choice"][value="least"]').check();
    await initial.form.locator('input[name="flagged"]').check();
    await clickPost(page, initial.form, "Salvar resposta", answerUrl);
    privateResponse(await postAnswer(firstAnswer), 303);
    await privateQuestionResponse(await postAnswer({...firstAnswer, choice: "all"}), 409);
    await privateQuestionResponse(await postAnswer({...firstAnswer, flagged: "false"}), 409);

    // Native navigation and reload must retain the saved choice and flag.
    await page.locator('a[href$="?question=2"]').click();
    noGradingMaterial(await page.content());
    await page.getByText("Qual recurso vincula permissões?", {exact: true}).waitFor();
    assert.equal(await page.locator('input[name="choice"]:checked').inputValue(), "");
    await page.getByRole("link", {name: "Questão 1, respondida, marcada", exact: true}).waitFor();
    await page.locator('a[href$="?question=1"]').click();
    privateResponse(await page.reload());
    noGradingMaterial(await page.content());
    const saved = await answerValues(page);
    assert.equal(saved.values.revision, "1");
    assert(await saved.form.locator('input[name="choice"][value="least"]').isChecked());
    assert(await saved.form.locator('input[name="flagged"]').isChecked());

    // An ordinary second save may clear the flag without changing the answer.
    await saved.form.locator('input[name="flagged"]').uncheck();
    await clickPost(page, saved.form, "Salvar resposta", answerUrl);
    privateResponse(await page.goto(questionUrl(1)));
    const updated = await answerValues(page);
    assert.equal(updated.values.revision, "2");
    assert(await updated.form.locator('input[name="choice"][value="least"]').isChecked());
    assert(!(await updated.form.locator('input[name="flagged"]').isChecked()));
    await page.getByRole("link", {name: "Questão 1, respondida", exact: true}).waitFor();
    await privateQuestionResponse(await postAnswer(firstAnswer), 409);
    await page.locator('a[href$="?question=2"]').click();
    const second = await answerValues(page);
    assert.equal(second.values.ordinal, "2");
    assert.equal(second.values.revision, "0");
    noGradingMaterial(await page.content());
    const finish = page.locator('form[action$="/submit"]');
    const finalCsrf = await finish.locator('[name="csrf"]').inputValue();
    privateResponse(await learner.request.post(submitUrl, {
      form: {csrf: "forged"}, maxRedirects: 0,
    }), 403);
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await page.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/examination-active.png`, fullPage: true});
    }

    await verifyCountdown(learner, questionUrl(2));

    forceDeadline(attempt);
    await privateQuestionResponse(await postAnswer({...second.values, choice: "binding", flagged: "false"}), 409);
    await privateQuestionResponse(await postAnswer({...updated.values, choice: "all", flagged: "false"}), 409);
    await clickPost(page, finish, "Finalizar simulado", submitUrl);
    privateResponse(await page.reload());
    const resultHtml = await page.content();
    assert(resultHtml.includes(FIRST_FEEDBACK));
    assert(!resultHtml.includes(SECOND_FEEDBACK), "an unanswered question must not claim answer-dependent feedback");
    assert(!resultHtml.includes(REPLACEMENT_FEEDBACK), "grading must use the original frozen key");
    await page.getByText("Finalizado por você.", {exact: true}).waitFor();
    assert.equal(await page.locator('[data-completion-source="manual"]').count(), 1);
    assert.match(await page.locator(".exam-score-summary strong").textContent(), /1\s*\/\s*2/);
    const unanswered = page.locator(".exam-result li").nth(1);
    await unanswered.getByText("Sem resposta", {exact: true}).waitFor();
    await unanswered.getByText("RoleBinding", {exact: true}).waitFor();
    assert.equal(await page.locator('form[action$="/answer"]').count(), 0);
    const resultText = await page.locator("main").innerText();
    privateResponse(await learner.request.post(submitUrl, {form: {csrf: finalCsrf}, maxRedirects: 0}), 303);
    privateResponse(await page.reload());
    assert.equal(await page.locator("main").innerText(), resultText);
    privateResponse(await postAnswer({...second.values, choice: "binding", flagged: "false"}), 303);
    privateResponse(await page.reload());
    assert.equal(await page.locator("main").innerText(), resultText);
    privateResponse(await administrator.request.get(attemptUrl.href), 404);
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await page.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/examination-result.png`, fullPage: true});
    }
    // The result and an explicit retake coexist on the same exam card.
    privateResponse(await page.goto(listUrl));
    const history = page.locator("#exam-history tbody tr").filter({has: page.locator(`a[href^="/pt-BR/exams/${attempt}"]`)});
    assert.equal(await history.count(), 1, "the finished exam is in the history");
    assert.match(await history.innerText(), /50%/);
    assert.equal(await page.locator(`.exam-index a.exam-primary-link[href^="/pt-BR/exams/${attempt}"]`).innerText(), "Ver correção");
    for (const section of ["Práticos", "Objetivos e teóricos", "Histórico"]) {
      assert.equal(await page.getByRole("navigation", {name: "Tipo de avaliação"}).getByRole("link", {name: section}).count(), 1);
    }
    changeSourceKey(false);
    const retake = {blueprint: BLUEPRINT, previous: attempt,
      csrf: await startForm.locator('[name="csrf"]').inputValue()};
    assert.equal(await startForm.locator('[name="previous"]').inputValue(), attempt);
    const postRetake = form => learner.request.post(startUrl, {form, maxRedirects: 0});
    privateResponse(await postRetake({...retake, csrf: startCsrf}), 403);
    privateResponse(await postRetake({...retake, previous: BLUEPRINT}), 403);
    await clickPost(page, startForm, "Refazer simulado", startUrl);
    const freshUrl = new URL(page.url());
    freshUrl.search = "";
    const fresh = freshUrl.pathname.split("/").pop();
    assert.notEqual(fresh, attempt);
    assert.equal((await answerValues(page)).values.revision, "0");
    assert.equal(await page.locator('input[name="choice"]:checked').inputValue(), "");
    noGradingMaterial(await page.content());
    privateResponse(await administrator.request.get(freshUrl.href), 404);
    const duplicate = await postRetake(retake);
    privateResponse(duplicate, 303);
    assert.equal(new URL(duplicate.headers().location, base).pathname, freshUrl.pathname);
    privateResponse(await page.goto(listUrl));
    assert.equal(await startForm.count(), 0);
    assert.match(await history.innerText(), /50%/);
    privateResponse(await page.goto(freshUrl.href));
    await clickPost(page, finish, "Finalizar simulado", freshUrl.href + "/submit");
    privateResponse(await page.goto(listUrl));
    const secondResult = page.locator(`#exam-history a[href^="/pt-BR/exams/${fresh}"]`);
    assert.equal(await secondResult.count(), 1);
    assert.match(await secondResult.locator("xpath=ancestor::tr").innerText(), /0%/);
    assert.match(await history.innerText(), /50%/);
    const stale = await postRetake(retake);
    privateResponse(stale, 303);
    assert.equal(new URL(stale.headers().location, base).pathname, freshUrl.pathname);
    await history.locator("a").click();
    assert.equal(await page.locator("main").innerText(), resultText);
    console.log("Timed examination ownership, private keys, saved revisions and flags, deadline enforcement and immutable 1/2 result passed.");
  } finally {
    await context.close();
  }
}

export async function verifyAutomaticExamination(learner, base) {
  const browser = learner.browser();
  assert(browser, "automatic examination verification requires the running browser");
  const context = await browser.newContext({javaScriptEnabled: false});
  await context.addCookies(await learner.cookies());
  const page = await context.newPage();
  const listUrl = new URL("/pt-BR/exams", base).href;
  const startUrl = new URL("/pt-BR/exams/start", base).href;
  try {
    privateResponse(await page.goto(listUrl));
    const startForm = page.locator(
      `form:has(input[name="blueprint"][value="${AUTOMATIC_BLUEPRINT}"])`,
    );
    await startForm.getByRole("button", {name: "Iniciar simulado", exact: true}).waitFor();
    await startForm.locator("xpath=ancestor::li").getByText(AUTOMATIC_TITLE, {exact: true}).waitFor();
    await clickPost(page, startForm, "Iniciar simulado", startUrl);
    await page.waitForURL(url => /^\/pt-BR\/exams\/[0-9a-f-]{36}$/.test(url.pathname));
    const attemptUrl = new URL(page.url());
    attemptUrl.search = "";
    const attempt = attemptUrl.pathname.split("/").pop();
    const answerUrl = attemptUrl.href + "/answer";
    const submitUrl = attemptUrl.href + "/submit";

    await page.locator('a[href$="?question=2"]').click();
    const second = await answerValues(page);
    assert.equal(second.values.ordinal, "2");
    await second.form.locator('input[name="choice"][value="binding"]').check();
    await clickPost(page, second.form, "Salvar resposta", answerUrl);
    privateResponse(await page.reload());
    assert.equal(await page.locator('form[action$="/answer"] [name="revision"]').inputValue(), "1");

    forceDeadline(attempt, AUTOMATIC_BLUEPRINT);
    const expired = await page.goto(attemptUrl.href);
    privateResponse(expired);
    noGradingMaterial(await expired.text());
    await page.getByRole("heading", {name: "Aguardando pontuação automática", exact: true}).waitFor();
    await page.getByRole("link", {name: "Verificar resultado", exact: true}).waitFor();
    assert.equal(await page.locator(".exam-score-summary").count(), 0);
    const fallbackCsrf = await page.locator('form[action$="/submit"] [name="csrf"]').inputValue();
    const session = (await learner.cookies()).find(cookie => cookie.name === "__Host-matrix");
    assert.match(session?.value ?? "", /^[a-f0-9]{64}$/);
    assert.equal(fixtureSql(`SELECT count(*) FROM examination.attempt
      WHERE state='active' AND deadline_at<=clock_timestamp()
        AND deadline_finalization_status IN ('pending','deferred')
        AND id<>'${attempt}'::uuid`), "0",
    "the disposable automatic-scoring fixture must be the only due candidate");

    // A manual finalization that already owns the exact row wins the lock.
    // The worker must skip it without exposing or modifying the grading inputs.
    const locker = startManualFinalization(attempt, session.value);
    try {
      await locker.ready;
      runDeadlineWorker();
      assert.equal(fixtureSql(`SELECT state||'|'||deadline_finalization_status||'|'||
        coalesce(completion_source,'') FROM examination.attempt WHERE id='${attempt}'::uuid`),
      "active|pending|");
    } finally {
      await rollbackManualFinalization(locker);
    }

    // A fresh worker invocation recovers the still-pending row after rollback.
    runDeadlineWorker();
    privateResponse(await page.reload());
    await page.getByText("Pontuado automaticamente após o prazo.", {exact: true}).waitFor();
    assert.equal(await page.locator('[data-completion-source="deadline"]').count(), 1);
    assert.match(await page.locator(".exam-score-summary strong").textContent(), /1\s*\/\s*2/);
    await page.locator(".exam-result li").nth(0).getByText("Sem resposta", {exact: true}).waitFor();
    await page.locator(".exam-result li").nth(1).getByText("RoleBinding", {exact: true}).first().waitFor();
    const resultText = await page.locator("main").innerText();
    assert.equal(fixtureSql(`SELECT state||'|'||completion_source||'|'||deadline_finalization_status
      FROM examination.attempt WHERE id='${attempt}'::uuid`), "submitted|deadline|completed");
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await page.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/examination-automatic-result.png`, fullPage: true});
    }

    // Restart and the learner's old manual fallback are both immutable replays.
    runDeadlineWorker();
    privateResponse(await page.reload());
    assert.equal(await page.locator("main").innerText(), resultText);
    privateResponse(await learner.request.post(submitUrl, {
      form: {csrf: fallbackCsrf}, maxRedirects: 0,
    }), 303);
    privateResponse(await page.reload());
    assert.equal(await page.locator("main").innerText(), resultText);
    console.log("Automatic deadline scoring, worker restart and manual replay passed.");
  } finally {
    await context.close();
  }
}
