import assert from "node:assert/strict";
import {execFileSync, spawn} from "node:child_process";

const PRACTICE_BLUEPRINT = "90000000-0000-4000-8000-000000000028";
const STRICT_BLUEPRINT = "90000000-0000-4000-8000-000000000029";
const EXPIRING_BLUEPRINT = "90000000-0000-4000-8000-000000000030";
const STRICT_TITLE = "Simulado estrito de demonstração";
const EXPIRING_TITLE = "Simulado estrito para expiração";

function privateResponse(response, status = 200) {
  assert.equal(response.status(), status);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
}

async function fields(form, names) {
  return Object.fromEntries(await Promise.all(names.map(async name =>
    [name, await form.locator(`[name="${name}"]`).inputValue()])));
}

async function postForm(page, form, label, endpoint) {
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST"
      && response.url() === endpoint),
    form.getByRole("button", {name: label, exact: true}).click(),
  ]);
  privateResponse(response, 303);
  await page.waitForLoadState("domcontentloaded");
  return response;
}

function fixtureSql(query) {
  const container = process.env.ASSESSMENT_TEST_DB;
  assert.match(container ?? "", /^matrix-web-[0-9a-f-]{36}$/,
    "strict deadline mutation is restricted to the disposable web verification database");
  return execFileSync("docker", ["exec", container, "psql", "-U", "postgres", "-XAtq",
    "-v", "ON_ERROR_STOP=1", "-c", query],
  {encoding: "utf8", timeout: 30000, stdio: "pipe"}).trim();
}

function startAttemptLocker(attempt) {
  assert.match(attempt, /^[0-9a-f-]{36}$/);
  const container = process.env.ASSESSMENT_TEST_DB;
  assert.match(container ?? "", /^matrix-web-[0-9a-f-]{36}$/);
  const application = `strict-browser-locker-${attempt.slice(0, 8)}`;
  const child = spawn("docker", ["exec", "-i", "-e", `PGAPPNAME=${application}`, container,
    "psql", "-U", "postgres", "-XAtq", "-v", "ON_ERROR_STOP=1"],
  {stdio: ["pipe", "pipe", "pipe"]});
  let output = "";
  let errors = "";
  let readySettled = false;
  let resolveReady;
  let rejectReady;
  const ready = new Promise((resolve, reject) => {
    resolveReady = resolve;
    rejectReady = reject;
  });
  const readyTimer = setTimeout(() => {
    if (!readySettled) {
      readySettled = true;
      rejectReady(new Error("timed out waiting for the strict attempt row lock"));
    }
  }, 4000);
  child.stdout.setEncoding("utf8");
  child.stderr.setEncoding("utf8");
  child.stdout.on("data", chunk => {
    output += chunk;
    if (!readySettled && output.includes("STRICT_LOCK_READY")) {
      readySettled = true;
      clearTimeout(readyTimer);
      resolveReady();
    }
  });
  child.stderr.on("data", chunk => { errors += chunk; });
  child.stdin.on("error", error => {
    errors += error.message;
    if (!readySettled) {
      readySettled = true;
      clearTimeout(readyTimer);
      rejectReady(error);
    }
  });
  child.once("error", error => {
    if (!readySettled) {
      readySettled = true;
      clearTimeout(readyTimer);
      rejectReady(error);
    }
  });
  const exited = new Promise(resolve => child.once("close", (code, signal) => {
    if (!readySettled) {
      readySettled = true;
      clearTimeout(readyTimer);
      rejectReady(new Error(`attempt locker exited before acquiring the row: ${errors.trim()}`));
    }
    resolve({code, signal});
  }));
  child.stdin.write(`BEGIN;
SELECT id FROM examination.attempt WHERE id='${attempt}'::uuid FOR UPDATE;
\\echo STRICT_LOCK_READY
`);
  return {application, child, ready, exited, errors: () => errors};
}

async function releaseAttemptLocker(locker) {
  if (locker.child.exitCode === null) {
    locker.child.stdin.end("ROLLBACK;\n\\q\n");
  }
  let outcome = await Promise.race([
    locker.exited,
    new Promise(resolve => setTimeout(() => resolve(null), 5000)),
  ]);
  if (outcome === null) {
    locker.child.kill("SIGTERM");
    outcome = await locker.exited;
  }
  assert.equal(outcome.code, 0, `attempt locker failed: ${locker.errors().trim()}`);
}

async function waitForSaveLock(application) {
  const observed = `SELECT EXISTS(
    SELECT FROM pg_stat_activity waiting
    JOIN pg_stat_activity blocker ON blocker.application_name='${application}'
    WHERE waiting.datname=current_database() AND waiting.state='active'
      AND waiting.wait_event_type='Lock'
      AND waiting.query LIKE '%examination.save_answer%'
      AND blocker.pid=ANY(pg_blocking_pids(waiting.pid))
  )`;
  const deadline = Date.now() + 2500;
  while (Date.now() < deadline) {
    if (fixtureSql(observed) === "t") return;
    await new Promise(resolve => setTimeout(resolve, 25));
  }
  throw new Error("the changed answer did not enter the expected PostgreSQL lock wait");
}

function forceDeadline(attempt, blueprint) {
  for (const id of [attempt, blueprint]) assert.match(id, /^[0-9a-f-]{36}$/);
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
  assert.equal(changed, attempt, "only the exact strict fixture attempt must expire");
}

async function start(page, blueprint, title, listUrl, startUrl) {
  privateResponse(await page.goto(listUrl));
  const form = page.locator(`form:has(input[name="blueprint"][value="${blueprint}"])`);
  await form.getByRole("button", {name: "Iniciar simulado", exact: true}).waitFor();
  if (blueprint !== PRACTICE_BLUEPRINT) {
    await form.locator("xpath=ancestor::li").getByText("Modo estrito", {exact: true}).waitFor();
    await form.locator("xpath=ancestor::li").getByText(title, {exact: true}).waitFor();
  }
  await postForm(page, form, "Iniciar simulado", startUrl);
  await page.waitForURL(url => /^\/pt-BR\/exams\/[0-9a-f-]{36}$/.test(url.pathname));
  return page.url();
}

async function lockedHtml(response, attempt) {
  privateResponse(response, 423);
  const html = await response.text();
  assert.match(html, /Indisponível durante esta prova/);
  if (attempt) {
    assert(html.includes(`/pt-BR/exams/${attempt}`), "owner lock page must link to the active exam");
  }
  return html;
}

async function verifyStatic(request, base) {
  for (const path of [
    "/style.css",
    "/bootstrap.js",
    "/pkg/learning_web.js",
  ]) {
    assert.equal((await request.get(new URL(path, base).href)).status(), 200, `${path} stays available`);
  }
}

export async function verifyStrictExamination(
  administrator,
  alternate,
  secondTenant,
  unrelated,
  anonymousPage,
  base,
  lessonUrl,
) {
  assert.match(process.env.TEST_STRICT_SECOND_TENANT_SESSION ?? "", /^[a-f0-9]{64}$/);
  const page = await administrator.newPage();
  const alternatePage = await alternate.newPage();
  const listUrl = new URL("/pt-BR/exams", base).href;
  const otherListUrl = new URL("/en-US/exams", base).href;
  const startUrl = new URL("/pt-BR/exams/start", base).href;
  const searchUrl = new URL("/api/search", base).href;
  const evidenceCollection = new URL("/api/retrieval/evidence-sets", base).href;
  const evidenceId = "48480000-0000-4000-8000-000000000001";
  const evidenceUrl = evidenceCollection + "/" + evidenceId;
  const evidenceContextUrl = evidenceUrl + "/context";
  const evidencePassagesUrl = evidenceUrl + "/passages";
  const generationUrl = evidenceUrl + "/generations";
  const libraryUrl = new URL("/pt-BR/library", base).href;
  const savedLibraryUrl = `${libraryUrl}/evidence/${evidenceId}`;
  const notesUrl = new URL("/api/notes", base).href;
  const sessionUrl = new URL("/api/session", base).href;
  const reviewsUrl = new URL("/pt-BR/reviews", base).href;
  const editorialUrl = new URL("/pt-BR/review", base).href;
  const noteUrl = lessonUrl + "/note";
  const searchBody = {data: {query: "Synthetic paragraph", locale: "pt-BR", limit: 1}};
  try {
    // Establish an owned ordinary-practice result so strict ingress must reject
    // a real, otherwise-readable attempt rather than a foreign 404 path.
    const practiceUrl = await start(page, PRACTICE_BLUEPRINT, "", listUrl, startUrl);
    const practiceSubmit = page.locator('form[action$="/submit"]');
    const practiceSubmitUrl = practiceUrl + "/submit";
    await postForm(page, practiceSubmit, "Finalizar simulado", practiceSubmitUrl);
    privateResponse(await page.reload());
    await page.locator(".exam-score-summary").waitFor();

    // Capture the second strict form before admission hides all other recipes.
    privateResponse(await page.goto(listUrl));
    const expiringForm = page.locator(`form:has(input[name="blueprint"][value="${EXPIRING_BLUEPRINT}"])`);
    const expiringStart = await fields(expiringForm, ["blueprint", "csrf"]);
    await expiringForm.locator("xpath=ancestor::li").getByText("Modo estrito", {exact: true}).waitFor();
    await expiringForm.locator("xpath=ancestor::li").getByText(EXPIRING_TITLE, {exact: true}).waitFor();

    const strictUrl = await start(page, STRICT_BLUEPRINT, STRICT_TITLE, listUrl, startUrl);
    const strictAttempt = new URL(strictUrl).pathname.split("/").pop();
    const strictAnswerUrl = strictUrl + "/answer";
    const strictSubmitUrl = strictUrl + "/submit";
    assert.match(strictAttempt, /^[0-9a-f-]{36}$/);
    await page.getByText("Modo estrito", {exact: true}).waitFor();

    const answerForm = page.locator('form[action$="/answer"]');
    const answer = {...await fields(answerForm, ["ordinal", "revision", "csrf"]),
      choice: "least", flagged: "true"};
    privateResponse(await administrator.request.post(strictAnswerUrl, {
      form: answer, maxRedirects: 0,
    }), 303);
    privateResponse(await administrator.request.post(strictAnswerUrl, {
      form: answer, maxRedirects: 0,
    }), 303);
    privateResponse(await page.reload());
    assert(await page.locator('input[name="choice"][value="least"]').isChecked());
    assert(await page.locator('input[name="flagged"]').isChecked());

    // A disconnected request must not leave an unbounded SQL statement behind.
    // Lock the exact fixture row, observe the changed save waiting in PostgreSQL,
    // abort its client, and prove a second valid save reaches the database bound.
    const changedAnswer = {...await fields(page.locator('form[action$="/answer"]'),
      ["ordinal", "revision", "csrf"]), choice: "all", flagged: "false"};
    assert.equal(changedAnswer.revision, "1");
    privateResponse(await alternatePage.goto(
      new URL(`/pt-BR/exams/${strictAttempt}?question=1`, base).href));
    const alternateChangedAnswer = {...await fields(
      alternatePage.locator('form[action$="/answer"]'), ["ordinal", "revision", "csrf"]),
    choice: "all", flagged: "false"};
    assert.equal(alternateChangedAnswer.revision, "1");
    const session = (await administrator.cookies()).find(cookie => cookie.name === "__Host-matrix");
    assert.match(session?.value ?? "", /^[a-f0-9]{64}$/);
    const locker = startAttemptLocker(strictAttempt);
    const controller = new AbortController();
    let canceledPost;
    try {
      await locker.ready;
      canceledPost = fetch(strictAnswerUrl, {
        method: "POST",
        headers: {
          "content-type": "application/x-www-form-urlencoded",
          cookie: `__Host-matrix=${session.value}`,
        },
        body: new URLSearchParams(changedAnswer),
        redirect: "manual",
        signal: controller.signal,
      }).then(response => ({status: response.status}), error => ({error: error.name}));
      await waitForSaveLock(locker.application);
      controller.abort();
      assert.deepEqual(await canceledPost, {error: "AbortError"});

      const secondStarted = Date.now();
      const bounded = await alternate.request.post(strictAnswerUrl, {
        form: alternateChangedAnswer, maxRedirects: 0, timeout: 7000,
      });
      const elapsed = Date.now() - secondStarted;
      privateResponse(bounded, 503);
      assert(elapsed >= 2500 && elapsed <= 6500,
        `locked save returned outside the database timeout margin: ${elapsed}ms`);
    } finally {
      controller.abort();
      if (canceledPost) await canceledPost;
      await releaseAttemptLocker(locker);
    }
    assert.equal(fixtureSql(`SELECT selected_option||'|'||flagged::text||'|'||answer_revision::text
      FROM examination.attempt_item WHERE attempt_id='${strictAttempt}'::uuid AND ordinal=1`),
    "least|true|1");
    privateResponse(await page.reload());
    assert.equal(await page.locator('form[action$="/answer"] [name="revision"]').inputValue(), "1");
    assert(await page.locator('input[name="choice"][value="least"]').isChecked());
    assert(await page.locator('input[name="flagged"]').isChecked());

    const evidenceStateBefore = fixtureSql(`SELECT
      (SELECT count(*) FROM retrieval.evidence_set)::text||'|'||
      (SELECT count(*) FROM retrieval.evidence_item)::text`);
    const blocked = [
      ["lesson", () => administrator.request.get(lessonUrl)],
      ["lesson note", () => administrator.request.get(noteUrl)],
      ["personal sources", () => administrator.request.get(new URL(`/pt-BR/topics/${strictAttempt}`, base).href)],
      ["new personal track", () => administrator.request.post(new URL("/pt-BR/topics", base).href, {form:{}})],
      ["knowledge map", () => administrator.request.get(new URL("/pt-BR/knowledge-map", base).href)],
      ["error notebook", () => administrator.request.get(new URL("/pt-BR/mistakes", base).href)],
      ["dashboard", () => administrator.request.get(new URL("/pt-BR/dashboard", base).href)],
      ["readiness", () => administrator.request.get(new URL("/pt-BR/readiness", base).href)],
      ["study plan", () => administrator.request.get(new URL("/pt-BR/study-plan", base).href)],
      ["study calendar", () => administrator.request.get(new URL("/pt-BR/study-plan/calendar", base).href)],
      ["library", () => administrator.request.get(libraryUrl)],
      ["saved library evidence", () => administrator.request.get(savedLibraryUrl)],
      ["library draft compose", () => administrator.request.get(`${savedLibraryUrl}/generate`)],
      ["library draft receipt", () => administrator.request.get(`${savedLibraryUrl}/generations/${evidenceId}`)],
      ["library draft submit", () => administrator.request.post(`${savedLibraryUrl}/generate`, {
        form: {request_id: evidenceId, question: "Synthetic paragraph", csrf: "blocked", consent: "yes"},
      })],
      ["library search", () => administrator.request.post(libraryUrl, {
        form: {question: "Synthetic paragraph", request_id: evidenceId, csrf: "blocked"},
      })],
      ["search", () => administrator.request.post(searchUrl, searchBody)],
      ["capture retrieval evidence", () => administrator.request.post(evidenceCollection, {
        data: {request_id: evidenceId, search: searchBody.data},
      })],
      ["read retrieval evidence", () => administrator.request.get(evidenceUrl)],
      ["read retrieval evidence context", () => administrator.request.get(evidenceContextUrl)],
      ["read retrieval evidence passages", () => administrator.request.post(evidencePassagesUrl, {
        data: {question: "Synthetic paragraph"},
      })],
      ["enqueue generation", () => administrator.request.post(generationUrl, {
        data: {request_id: evidenceId, question: "Synthetic paragraph", consent: true},
      })],
      ["read a generation", () => administrator.request.get(`${generationUrl}/${evidenceId}`)],
      ["delete retrieval evidence", () => administrator.request.delete(evidenceUrl)],
      ["reviews", () => administrator.request.get(reviewsUrl)],
      ["editorial", () => administrator.request.get(editorialUrl)],
      ["notes API", () => administrator.request.get(notesUrl)],
      ["ordinary practice result", () => administrator.request.get(practiceUrl)],
    ];
    for (const [label, request] of blocked) {
      const response = await request();
      privateResponse(response, 423);
      if (["lesson", "lesson note", "knowledge map", "dashboard", "readiness", "study plan", "library", "saved library evidence", "reviews", "editorial", "ordinary practice result"].includes(label)) {
        const html = await response.text();
        assert(html.includes(strictAttempt), `${label} lock page must expose only the owner's resume target`);
      }
    }
    assert.equal(fixtureSql(`SELECT
      (SELECT count(*) FROM retrieval.evidence_set)::text||'|'||
      (SELECT count(*) FROM retrieval.evidence_item)::text`), evidenceStateBefore,
    "strict retrieval denials must not change evidence state");
    privateResponse(await administrator.request.post(startUrl, {
      form: expiringStart, maxRedirects: 0,
    }), 423);
    if (process.env.TEST_TERMINAL_ORIGIN) {
      const ticketUrl = new URL("/api/lab-attempts/00000000-0000-4000-8000-000000000001/terminal-tickets", base).href;
      privateResponse(await administrator.request.post(ticketUrl, {
        headers: {Origin: process.env.TEST_TERMINAL_ORIGIN}, data: {csrf: "blocked"},
      }), 423);
    }
    await verifyStatic(administrator.request, base);
    for (const context of [administrator, alternate, secondTenant]) {
      privateResponse(await context.request.get(sessionUrl));
    }

    // A second cookie for the exact tenant and learner inherits both the lock
    // and the right to resume the single active attempt in either UI locale.
    const alternateLock = await alternate.request.get(lessonUrl);
    assert((await lockedHtml(alternateLock, strictAttempt)).includes("Voltar à prova"));
    privateResponse(await alternatePage.goto(otherListUrl));
    assert.equal(await alternatePage.locator(".exam-index li").count(), 1);
    const resume = alternatePage.getByRole("link", {name: "Resume exam", exact: true});
    assert.equal(await resume.getAttribute("href"), `/en-US/exams/${strictAttempt}?question=1`);
    privateResponse(await alternate.request.get(new URL(`/en-US/exams/${strictAttempt}?question=1`, base).href));

    // The same user in another tenant is restricted without learning the
    // owning tenant's attempt identifier. Unrelated learners remain usable.
    for (const url of [lessonUrl, listUrl, new URL("/pt-BR/readiness", base).href]) {
      const response = await secondTenant.request.get(url);
      privateResponse(response, 423);
      assert(!(await response.text()).includes(strictAttempt), "cross-tenant lock must not disclose attempt ID");
    }
    const crossTenantApi = await secondTenant.request.get(notesUrl);
    privateResponse(crossTenantApi, 423);
    assert(!(await crossTenantApi.text()).includes(strictAttempt));
    privateResponse(await unrelated.request.get(lessonUrl));
    privateResponse(await unrelated.request.post(searchUrl, searchBody));
    privateResponse(await unrelated.request.get(sessionUrl));
    assert.equal((await anonymousPage.request.get(lessonUrl)).status(), 401);

    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await page.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/strict-examination-active.png`, fullPage: true});
      privateResponse(await page.goto(lessonUrl), 423);
      await page.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/strict-examination-locked.png`, fullPage: true});
      privateResponse(await page.goto(strictUrl));
    }

    const submitCsrf = await page.locator('form[action$="/submit"] [name="csrf"]').inputValue();
    privateResponse(await administrator.request.post(strictSubmitUrl, {
      form: {csrf: submitCsrf}, maxRedirects: 0,
    }), 303);
    privateResponse(await page.goto(strictUrl));
    const strictResult = await page.locator("main").innerText();
    privateResponse(await administrator.request.post(strictSubmitUrl, {
      form: {csrf: submitCsrf}, maxRedirects: 0,
    }), 303);
    privateResponse(await page.reload());
    assert.equal(await page.locator("main").innerText(), strictResult);
    privateResponse(await administrator.request.get(lessonUrl));
    privateResponse(await administrator.request.post(searchUrl, searchBody));
    privateResponse(await administrator.request.get(practiceUrl));

    // A second strict attempt proves the absolute deadline releases navigation
    // without relying on client time, while the expired attempt still permits
    // finalization of its saved snapshot.
    // A canceled handler can retain its study-exclusion permit until it expires.
    const retryDeadline = performance.now() + 14000;
    let admission;
    do {
      admission = await administrator.request.post(startUrl, {
        form: expiringStart, maxRedirects: 0, timeout: 5000,
      });
      if (admission.status() !== 409) break;
      privateResponse(admission, 409);
      assert.match(await admission.text(), /Outra atividade está em andamento/);
      await new Promise(resolve => setTimeout(resolve, 200));
    } while (performance.now() < retryDeadline);
    privateResponse(admission, 303);
    const expiringUrl = new URL(admission.headers().location, base).href;
    privateResponse(await page.goto(expiringUrl));
    const expiringAttempt = new URL(expiringUrl).pathname.split("/").pop();
    const expiringAnswerUrl = expiringUrl + "/answer";
    const expiringSubmitUrl = expiringUrl + "/submit";
    const expiringAnswerForm = page.locator('form[action$="/answer"]');
    const expiringAnswer = {...await fields(expiringAnswerForm, ["ordinal", "revision", "csrf"]),
      choice: "least", flagged: "false"};
    privateResponse(await administrator.request.post(expiringAnswerUrl, {
      form: expiringAnswer, maxRedirects: 0,
    }), 303);
    for (const previous of [practiceUrl, strictUrl]) {
      privateResponse(await administrator.request.get(previous), 423);
    }
    forceDeadline(expiringAttempt, EXPIRING_BLUEPRINT);
    privateResponse(await administrator.request.get(lessonUrl));
    privateResponse(await administrator.request.get(strictUrl));
    privateResponse(await administrator.request.post(expiringAnswerUrl, {
      form: expiringAnswer, maxRedirects: 0,
    }), 409);
    privateResponse(await page.goto(expiringUrl));
    await page.getByText("Aguardando pontuação automática", {exact: true}).waitFor();
    const expiredSubmitCsrf = await page.locator('form[action$="/submit"] [name="csrf"]').inputValue();
    privateResponse(await administrator.request.post(expiringSubmitUrl, {
      form: {csrf: expiredSubmitCsrf}, maxRedirects: 0,
    }), 303);
    privateResponse(await administrator.request.post(expiringSubmitUrl, {
      form: {csrf: expiredSubmitCsrf}, maxRedirects: 0,
    }), 303);
    privateResponse(await administrator.request.get(lessonUrl));
    console.log("Strict exam admission, tenant-aware locks, canceled-save isolation and deadline/finalization release passed.");
  } finally {
    await Promise.all([page.close(), alternatePage.close()]);
  }
}
