import assert from "node:assert/strict";
import {createHash} from "node:crypto";

const CAPTURE_LABEL = "Salvar no caderno de erros";
const PRACTICE_FEEDBACK = "incorrect-feedback-sentinel";
const PRACTICE_REFERENCE = "https://kubernetes.io/docs/reference/access-authn-authz/rbac/";
const EXAM_BLUEPRINT = "90000000-0000-4000-8000-000000000031";
const EXAM_FEEDBACK = "O acesso irrestrito amplia o impacto de credenciais comprometidas.";

function privateResponse(response, status = 200) {
  assert.equal(response.status(), status);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
}

function cleanUrl(address) {
  const url = new URL(address);
  url.search = "";
  url.hash = "";
  return url.href;
}

async function csrfFor(context, scope) {
  const session = (await context.cookies()).find(cookie => cookie.name === "__Host-matrix");
  assert.match(session?.value ?? "", /^[a-f0-9]{64}$/, "the synthetic fixture session is required");
  return createHash("sha256").update(`matrix.note.form.v1:${session.value}${scope}`).digest("hex");
}

async function fields(scope, names) {
  const values = {};
  for (const name of names) values[name] = await scope.locator(`[name="${name}"]`).inputValue();
  return values;
}

async function nativePost(page, form, label, endpoint, status = 303) {
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST"
      && new URL(response.url()).pathname === new URL(endpoint).pathname),
    form.getByRole("button", {name: label, exact: true}).click(),
  ]);
  privateResponse(response, status);
  await page.waitForLoadState("domcontentloaded");
  return response;
}

export async function practiceResult(page, lessonUrl, choice, feedback) {
  const listUrl = lessonUrl + "/assessments";
  privateResponse(await page.goto(listUrl));
  const start = page.locator('form:has(input[name="item"][value="qa-practice"])');
  assert.equal(await start.count(), 1);
  assert.equal(await start.locator('[name="revision"]').inputValue(), "1");
  await nativePost(page, start, "Iniciar questão", listUrl);
  await page.waitForURL(url => /\/assessments\/[0-9a-f-]{36}$/.test(url.pathname));
  const attemptUrl = cleanUrl(page.url());
  const pending = await page.goto(attemptUrl);
  privateResponse(pending);
  assert.equal(await page.getByRole("button", {name: CAPTURE_LABEL, exact: true}).count(), 0);
  assert(!(await pending.text()).includes(PRACTICE_FEEDBACK));
  const answer = page.locator('form:has(input[name="choice_id"])');
  await answer.locator(`input[name="choice_id"][value="${choice}"]`).check();
  await nativePost(page, answer, "Enviar resposta", attemptUrl);
  await page.getByText(feedback, {exact: true}).waitFor();
  assert.match(await page.getByRole("status").textContent(), choice === "node" ? /0\s*\/\s*1/ : /1\s*\/\s*1/);
  return attemptUrl;
}

async function capture(page, owner, other, anonymousPage, base, kind, attemptUrl) {
  const attempt = new URL(attemptUrl).pathname.split("/").pop();
  const endpoint = new URL(`/pt-BR/mistakes/${kind}/${attempt}/1`, base).href;
  const form = page.locator(`form[action="${new URL(endpoint).pathname}"]`);
  assert.equal(await form.count(), 1);
  const {csrf} = await fields(form, ["csrf"]);
  privateResponse(await owner.request.post(endpoint, {form: {csrf: "forged"}, maxRedirects: 0}), 403);
  privateResponse(await anonymousPage.request.post(endpoint, {form: {csrf}, maxRedirects: 0}), 401);
  privateResponse(await other.request.post(endpoint, {form: {
    csrf: await csrfFor(other, `mistake-capture/${kind}/${attempt}/1`),
  }, maxRedirects: 0}), 404);
  const [, concurrentReplay] = await Promise.all([
    nativePost(page, form, CAPTURE_LABEL, endpoint),
    owner.request.post(endpoint, {form: {csrf}, maxRedirects: 0}),
  ]);
  privateResponse(concurrentReplay, 303);
  await page.waitForURL(url => /^\/pt-BR\/mistakes\/[0-9a-f-]{36}$/.test(url.pathname));
  const url = cleanUrl(page.url());
  assert.equal(cleanUrl(new URL(concurrentReplay.headers().location, endpoint).href), url);
  const id = new URL(url).pathname.split("/").pop();
  await page.getByRole("heading", {name: "Revisar erro", exact: true, level: 1}).waitFor();
  const replay = await owner.request.post(endpoint, {form: {csrf}, maxRedirects: 0});
  privateResponse(replay, 303);
  assert.equal(cleanUrl(new URL(replay.headers().location, endpoint).href), url);
  privateResponse(await other.request.post(endpoint, {form: {
    csrf: await csrfFor(other, `mistake-capture/${kind}/${attempt}/1`),
  }, maxRedirects: 0}), 404);
  privateResponse(await anonymousPage.request.get(url), 401);
  privateResponse(await other.request.get(url), 404);
  privateResponse(await page.reload());
  return {url, id};
}

async function wrongExam(page, base) {
  const listUrl = new URL("/pt-BR/exams", base).href;
  const startUrl = new URL("/pt-BR/exams/start", base).href;
  privateResponse(await page.goto(listUrl));
  const start = page.locator(`form:has(input[name="blueprint"][value="${EXAM_BLUEPRINT}"])`);
  assert.equal(await start.count(), 1, "use the first learner, whose automatic blueprint has no prior attempt");
  await nativePost(page, start, "Iniciar simulado", startUrl);
  await page.waitForURL(url => /^\/pt-BR\/exams\/[0-9a-f-]{36}$/.test(url.pathname));
  const attemptUrl = cleanUrl(page.url());
  assert.equal(await page.getByRole("button", {name: CAPTURE_LABEL, exact: true}).count(), 0);
  const answer = page.locator('form[action$="/answer"]');
  assert.equal(await answer.locator('[name="ordinal"]').inputValue(), "1");
  await answer.locator('input[name="choice"][value="all"]').check();
  await nativePost(page, answer, "Salvar resposta", attemptUrl + "/answer");
  await nativePost(page, page.locator('form[action$="/submit"]'), "Finalizar simulado", attemptUrl + "/submit");
  await page.getByText(EXAM_FEEDBACK, {exact: true}).waitFor();
  assert.match(await page.locator(".exam-score-summary strong").textContent(), /0\s*\/\s*2/);
  const unanswered = page.locator(".exam-result li").nth(1);
  await unanswered.getByText("Sem resposta", {exact: true}).waitFor();
  assert.equal(await unanswered.getByRole("button", {name: CAPTURE_LABEL, exact: true}).count(), 0);
  assert.equal(await page.getByRole("button", {name: CAPTURE_LABEL, exact: true}).count(), 1);
  return attemptUrl;
}

async function reviewMistakeCard(page, owner, other, anonymousPage, base, entry) {
  const endpoint = new URL(`/pt-BR/mistakes/${entry.id}/cards/new`, base).href;
  const queueUrl = new URL("/pt-BR/reviews", base).href;
  const question = "Relembrar helianto: qual recurso descreve permissões no namespace?";
  const answer = "Memória cobalto: Role descreve permissões; conferir o escopo antes de escolher.";
  privateResponse(await page.goto(entry.url));
  const createLink = page.getByRole("link", {name: "Criar cartão de revisão", exact: true});
  assert.equal(new URL(await createLink.getAttribute("href"), entry.url).href, endpoint);
  privateResponse(await anonymousPage.request.get(endpoint), 401);
  privateResponse(await other.request.get(endpoint), 404);

  const [opened] = await Promise.all([
    page.waitForResponse(response => response.url() === endpoint && response.request().method() === "GET"),
    createLink.click(),
  ]);
  privateResponse(opened);
  const form = page.locator('form:has(textarea[name="question"])');
  const invalidId = await form.locator('[name="id"]').inputValue();
  const invalidAnswer = "Rascunho preservado após validação. " + "📚".repeat(6_000);
  await form.locator('[name="question"]').fill("   ");
  await form.locator('[name="answer"]').fill(invalidAnswer);
  await nativePost(page, form, "Adicionar às revisões", endpoint, 422);
  assert.equal(await form.locator('[name="id"]').inputValue(), invalidId);
  assert.equal(await form.locator('[name="question"]').inputValue(), "   ");
  assert.equal(await form.locator('[name="answer"]').inputValue(), invalidAnswer);
  assert.equal(await form.locator('[name="target"]').inputValue(), "90");

  privateResponse(await page.goto(endpoint));
  const defaults = await fields(form, ["id", "csrf", "question", "answer", "target"]);
  assert.match(defaults.id, /^[a-f0-9-]{36}$/);
  assert.notEqual(defaults.id, invalidId);
  assert.equal(defaults.question, "Qual recurso declara permissões em um namespace?");
  assert(defaults.answer.includes("Role"));
  assert(defaults.answer.includes(PRACTICE_FEEDBACK));
  assert.equal(defaults.target, "90");
  assert.equal(await form.locator('[name="target"]').getAttribute("min"), "70");
  assert.equal(await form.locator('[name="target"]').getAttribute("max"), "99");
  assert.equal(defaults.csrf, await csrfFor(owner, `mistake-card/${entry.id}/${defaults.id}`));
  await form.locator('[name="question"]').fill(question);
  await form.locator('[name="answer"]').fill(answer);
  const payload = await fields(form, ["id", "csrf", "question", "answer", "target"]);
  privateResponse(await owner.request.post(endpoint, {
    form: {...payload, csrf: "forged"}, maxRedirects: 0,
  }), 403);
  privateResponse(await anonymousPage.request.post(endpoint, {form: payload, maxRedirects: 0}), 401);
  const foreignPayload = {...payload, csrf: await csrfFor(other, `mistake-card/${entry.id}/${payload.id}`)};
  privateResponse(await other.request.post(endpoint, {form: foreignPayload, maxRedirects: 0}), 404);
  if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
    await page.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/mistake-card.png`, fullPage: true});
  }

  const [, concurrentReplay] = await Promise.all([
    nativePost(page, form, "Adicionar às revisões", endpoint),
    owner.request.post(endpoint, {form: payload, maxRedirects: 0}),
  ]);
  privateResponse(concurrentReplay, 303);
  assert.equal(new URL(concurrentReplay.headers().location, endpoint).href, queueUrl);
  await page.waitForURL(queueUrl);
  privateResponse(await page.reload());
  await page.getByRole("heading", {name: question, exact: true}).waitFor();
  assert.equal(await page.getByText(answer, {exact: true}).isVisible(), false);
  const origin = page.getByRole("link", {name: "Ver erro de origem", exact: true});
  assert.equal(new URL(await origin.getAttribute("href"), queueUrl).href, entry.url);
  const replay = await owner.request.post(endpoint, {form: payload, maxRedirects: 0});
  privateResponse(replay, 303);
  assert.equal(new URL(replay.headers().location, endpoint).href, queueUrl);
  privateResponse(await owner.request.post(endpoint, {
    form: {...payload, answer: "Texto alterado que não pode substituir o cartão salvo."}, maxRedirects: 0,
  }), 409);
  privateResponse(await other.request.post(endpoint, {form: foreignPayload, maxRedirects: 0}), 404);
  privateResponse(await other.request.get(endpoint), 404);

  await page.getByText("Revelar resposta", {exact: true}).click();
  await page.getByText(answer, {exact: true}).waitFor();
  const reviewForm = page.locator(`form[action="/pt-BR/reviews/${payload.id}"]`);
  assert.equal(await reviewForm.locator('[name="sequence"]').inputValue(), "1");
  await nativePost(page, reviewForm, "Bom", `${queueUrl}/${payload.id}`);
  await page.getByText("Nenhum cartão pendente.", {exact: true}).waitFor();
  privateResponse(await page.reload());
  await page.getByText(/Próxima revisão agendada/).waitFor();
  // Replaying creation after grading must not reset the existing FSRS schedule.
  privateResponse(await owner.request.post(endpoint, {form: payload, maxRedirects: 0}), 303);
  privateResponse(await page.reload());
  await page.getByText("Nenhum cartão pendente.", {exact: true}).waitFor();
  await page.getByRole("link", {name: "Histórico de revisões", exact: true}).click();
  const reviewed = page.getByRole("row").filter({hasText: question});
  assert.equal(await reviewed.count(), 1);
  await reviewed.getByRole("cell", {name: "Primeira revisão", exact: true}).waitFor();
  await reviewed.getByRole("cell", {name: "Bom", exact: true}).waitFor();
  assert.equal(new URL(await reviewed.getByRole("link", {name: "Ver erro de origem", exact: true})
    .getAttribute("href"), page.url()).href, entry.url);
  for (const url of [queueUrl, page.url()]) {
    const response = await other.request.get(url);
    privateResponse(response);
    const html = await response.text();
    for (const secret of [question, answer, entry.id, payload.id]) assert(!html.includes(secret));
  }
}

export async function verifyMistakes(owner, other, anonymousPage, base, lessonUrl) {
  assert(new URL(lessonUrl).pathname.startsWith("/pt-BR/"));
  const browser = owner.browser();
  assert(browser, "mistake notebook verification requires the running browser");
  const context = await browser.newContext({javaScriptEnabled: false});
  try {
    await context.addCookies(await owner.cookies());
    const page = await context.newPage();
    const stale = await context.newPage();
    const indexUrl = new URL("/pt-BR/mistakes", base).href;
    privateResponse(await anonymousPage.request.get(indexUrl), 401);

    const wrong = await practiceResult(page, lessonUrl, "node", PRACTICE_FEEDBACK);
    const entry = await capture(page, owner, other, anonymousPage, base, "practice", wrong);
    await page.getByText(PRACTICE_FEEDBACK, {exact: true}).waitFor();
    const evidence = page.locator(".mistake-evidence");
    await evidence.getByRole("heading", {name: "Sua resposta", exact: true}).waitFor();
    await evidence.getByRole("heading", {name: "Resposta correta", exact: true}).waitFor();
    await evidence.getByText("Node", {exact: true}).waitFor();
    await evidence.getByText("Role", {exact: true}).waitFor();
    assert.equal(await page.getByRole("link", {name: PRACTICE_REFERENCE, exact: true})
      .getAttribute("href"), PRACTICE_REFERENCE);

    await practiceResult(page, lessonUrl, "role", "reviewed-answer-sentinel");
    assert.equal(await page.getByRole("button", {name: CAPTURE_LABEL, exact: true}).count(), 0);
    privateResponse(await page.goto(entry.url));
    privateResponse(await stale.goto(entry.url));
    const edit = page.locator('form:has(textarea[name="note"])');
    const staleEdit = stale.locator('form:has(textarea[name="note"])');
    assert.deepEqual((await edit.locator('select[name="category"] option').evaluateAll(
      options => options.map(option => option.value),
    )).sort(), ["attention", "concept", "interpretation", "other", "procedure", "unclassified"]);
    assert.equal(await edit.locator('[name="category"]').inputValue(), "unclassified");
    assert.equal(await edit.locator('[name="note"]').inputValue(), "");
    const initial = await fields(edit, ["revision", "csrf"]);
    const initialRevision = Number(initial.revision);
    assert(Number.isInteger(initialRevision) && initialRevision >= 0);
    const firstNote = "mistake-owner-private: distinguir a declaração das permissões da identidade vinculada.";
    const staleNote = "mistake-draft-private: ler novamente o recurso solicitado antes de responder.";

    privateResponse(await owner.request.post(entry.url, {form: {
      category: "concept", note: firstNote, revision: initial.revision, csrf: "forged",
    }, maxRedirects: 0}), 403);
    privateResponse(await anonymousPage.request.post(entry.url, {form: {
      category: "concept", note: firstNote, ...initial,
    }, maxRedirects: 0}), 401);
    privateResponse(await other.request.post(entry.url, {form: {
      category: "concept", note: "forbidden foreign edit", revision: initial.revision,
      csrf: await csrfFor(other, `mistake-update/${entry.id}`),
    }, maxRedirects: 0}), 404);

    await edit.locator('[name="category"]').selectOption("concept");
    await edit.locator('[name="note"]').fill(firstNote);
    await nativePost(page, edit, "Salvar anotação", entry.url);
    privateResponse(await page.reload());
    assert.equal(await edit.locator('[name="note"]').inputValue(), firstNote);
    assert.equal(await edit.locator('[name="category"]').inputValue(), "concept");
    assert.equal(Number(await edit.locator('[name="revision"]').inputValue()), initialRevision + 1);

    await staleEdit.locator('[name="category"]').selectOption("attention");
    await staleEdit.locator('[name="note"]').fill(staleNote);
    await nativePost(stale, staleEdit, "Salvar anotação", entry.url, 409);
    await stale.getByRole("alert").getByText("A anotação mudou em outra sessão.", {exact: true}).waitFor();
    await stale.getByRole("heading", {name: "Anotação salva", exact: true}).waitFor();
    await stale.getByText(firstNote, {exact: true}).waitFor();
    assert.equal(await staleEdit.locator('[name="note"]').inputValue(), staleNote);
    assert.equal(await staleEdit.locator('[name="category"]').inputValue(), "attention");
    assert.equal(Number(await staleEdit.locator('[name="revision"]').inputValue()), initialRevision + 1);
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await stale.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/mistakes-conflict.png`, fullPage: true});
    }

    await nativePost(stale, staleEdit, "Salvar anotação", entry.url);
    privateResponse(await page.reload());
    assert.equal(await edit.locator('[name="note"]').inputValue(), staleNote);
    assert.equal(await edit.locator('[name="category"]').inputValue(), "attention");
    assert.equal(Number(await edit.locator('[name="revision"]').inputValue()), initialRevision + 2);
    await page.getByText(PRACTICE_FEEDBACK, {exact: true}).waitFor();
    assert.equal(await page.getByRole("link", {name: PRACTICE_REFERENCE, exact: true})
      .getAttribute("href"), PRACTICE_REFERENCE);
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await page.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/mistakes-notebook.png`, fullPage: true});
    }

    const examAttempt = await wrongExam(page, base);
    const examEntry = await capture(page, owner, other, anonymousPage, base, "exam", examAttempt);
    assert.notEqual(examEntry.id, entry.id);
    await page.getByText(EXAM_FEEDBACK, {exact: true}).waitFor();
    await page.getByText("Qual princípio limita permissões?", {exact: true}).waitFor();
    await evidence.getByText("Acesso irrestrito", {exact: true}).waitFor();
    await evidence.getByText("Privilégio mínimo", {exact: true}).waitFor();
    assert.equal(await page.locator(".mistake-sources").getByRole("link", {
      name: "https://example.invalid/exam", exact: true,
    }).getAttribute("href"), "https://example.invalid/exam");
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await page.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/mistakes-detail.png`, fullPage: true});
    }
    const mobile = await context.newPage();
    try {
      await mobile.setViewportSize({width: 390, height: 844});
      privateResponse(await mobile.goto(examEntry.url));
      assert(await mobile.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    } finally {
      await mobile.close();
    }

    privateResponse(await page.goto(indexUrl));
    await page.getByRole("heading", {name: "Caderno de erros", exact: true, level: 1}).waitFor();
    for (const saved of [entry, examEntry]) {
      const link = page.locator(`a[href="${new URL(saved.url).pathname}"]`);
      assert.equal(await link.count(), 1);
    }
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await page.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/mistakes-index.png`, fullPage: true});
    }
    await page.locator(`a[href="${new URL(entry.url).pathname}"]`).click();
    assert.equal(await edit.locator('[name="note"]').inputValue(), staleNote);
    const otherIndex = await other.request.get(indexUrl);
    privateResponse(otherIndex);
    const otherHtml = await otherIndex.text();
    for (const privateValue of [entry.id, examEntry.id, firstNote, staleNote]) {
      assert(!otherHtml.includes(privateValue), "another learner's notebook material leaked");
    }
    await reviewMistakeCard(page, owner, other, anonymousPage, base, entry);
    console.log("Mistake capture, private notes, stale-edit recovery and a source-linked FSRS review card passed.");
  } finally {
    await context.close();
  }
}
