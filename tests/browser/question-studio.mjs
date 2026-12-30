import assert from "node:assert/strict";
import {openLesson} from "./courses.mjs";

const ITEM_ID = "zz-browser-studio";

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

async function hiddenFields(scope, names) {
  const values = {};
  for (const name of names) values[name] = await scope.locator(`[name="${name}"]`).inputValue();
  return values;
}

function noAnswers(html, drafts) {
  for (const draft of drafts) {
    assert(!html.includes(draft.correct_feedback), "correct feedback leaked before submission");
    assert(!html.includes(draft.incorrect_feedback), "incorrect feedback leaked before submission");
  }
  assert.doesNotMatch(html, /correct_option_id|correct_feedback|incorrect_feedback/);
}

async function saveQuestion(page, url, draft) {
  privateResponse(await page.goto(url));
  const form = page.locator('form:has([name="stem"])');
  assert.equal(await form.locator('[name="curriculum"]').inputValue(), draft.curriculum);
  for (const name of ["objective", "language", "correct_index"]) {
    await form.locator(`select[name="${name}"]`).selectOption(draft[name]);
  }
  for (const name of ["item_id", "revision"]) {
    const input = form.locator(`[name="${name}"]`);
    if (await input.getAttribute("type") === "hidden") {
      assert.equal(await input.inputValue(), draft[name]);
    } else {
      await input.fill(draft[name]);
    }
  }
  for (const name of ["stem", "correct_feedback", "incorrect_feedback", "references"]) {
    await form.locator(`[name="${name}"]`).fill(draft[name]);
  }
  for (let index = 0; index < 6; index++) {
    await form.locator(`[name="option_${index}"]`).fill(draft[`option_${index}`] ?? "");
  }
  const values = {...draft, ...await hiddenFields(form, ["csrf",
    ...Array.from({length: 6}, (_, index) => `option_id_${index}`)])};
  for (let index = 0; index < 6; index++) values[`option_${index}`] ??= "";
  if (process.env.TEST_CATALOG_SCREENSHOT_DIR && draft.revision === "1") {
    await page.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/question-authoring.png`, fullPage: true});
  }
  const endpoint = new URL(await form.getAttribute("action") || url, url).href;
  const [saved] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST"
      && new URL(response.url()).pathname === new URL(endpoint).pathname),
    form.getByRole("button", {name: "Salvar rascunho", exact: true}).click(),
  ]);
  privateResponse(saved, 303);
  await page.waitForURL(url => /\/questions\/[0-9a-f-]{36}$/.test(url.pathname));
  const detail = cleanUrl(page.url());
  privateResponse(await page.reload());
  assert((await page.content()).includes(draft.correct_feedback));
  assert((await page.content()).includes(draft.incorrect_feedback));
  return {url: detail, id: new URL(detail).pathname.split("/").pop(), endpoint, values};
}

async function approveQuestion(page, reviewer, administrator, url, draft) {
  privateResponse(await page.goto(url));
  const material = await page.content();
  assert(material.includes(draft.correct_feedback));
  assert(material.includes(draft.incorrect_feedback));
  assert.doesNotMatch(material, /catalog-data|\/bootstrap\.js/);
  const values = {...await hiddenFields(page, ["digest", "csrf"]),
    rationale: `Questão original e gabarito conferidos: revisão ${draft.revision}.`};
  const post = (context, form) => context.request.post(url, {form, maxRedirects: 0});
  privateResponse(await post(reviewer, {...values, csrf: "forged"}), 403);
  privateResponse(await post(administrator, values), 403);
  const stale = (values.digest[0] === "0" ? "1" : "0") + values.digest.slice(1);
  privateResponse(await post(reviewer, {...values, digest: stale}), 409);
  await page.locator('[name="rationale"]').fill(values.rationale);
  if (process.env.TEST_CATALOG_SCREENSHOT_DIR && draft.revision === "1") {
    await page.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/question-review.png`, fullPage: true});
  }
  const [approved] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST"
      && new URL(response.url()).pathname === new URL(url).pathname),
    page.getByRole("button", {name: "Aprovar questão", exact: true}).click(),
  ]);
  privateResponse(approved, 303);
  await page.waitForURL(address => address.pathname === new URL(url).pathname
    && address.searchParams.get("saved") === "true");
  privateResponse(await post(reviewer, values), 303);
  privateResponse(await post(reviewer, {...values, rationale: "Uma justificativa alterada."}), 409);
}

function practiceForm(page) {
  return page.locator(`form:has(input[name="item"][value="${ITEM_ID}"])`);
}

async function startAttempt(page, listUrl, draft, drafts) {
  const listing = await page.goto(listUrl);
  privateResponse(listing);
  noAnswers(await listing.text(), drafts);
  const form = practiceForm(page);
  assert.equal(await form.count(), 1);
  assert.equal(await form.locator('[name="revision"]').inputValue(), draft.revision);
  const [started] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST" && response.url() === listUrl),
    form.getByRole("button", {name: "Iniciar questão", exact: true}).click(),
  ]);
  privateResponse(started, 303);
  await page.waitForURL(url => /\/assessments\/[0-9a-f-]{36}$/.test(url.pathname));
  const url = page.url();
  const pending = await page.request.get(url);
  privateResponse(pending);
  const html = await pending.text();
  noAnswers(html, drafts);
  assert(!html.includes(draft.references), "supporting reference leaked before submission");
  await page.getByText(draft.stem, {exact: true}).waitFor();
  return url;
}

async function answerAttempt(page, url, draft, choiceId, otherDraft) {
  privateResponse(await page.goto(url));
  noAnswers(await page.content(), [draft, otherDraft]);
  await page.getByText(draft.stem, {exact: true}).waitFor();
  const csrf = await page.locator('input[name="csrf"]').inputValue();
  await page.locator(`input[name="choice_id"][value="${choiceId}"]`).check();
  const [submitted] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST" && response.url() === url),
    page.getByRole("button", {name: "Enviar resposta", exact: true}).click(),
  ]);
  privateResponse(submitted, 303);
  await page.getByText(draft.correct_feedback, {exact: true}).waitFor();
  assert.match(await page.getByRole("status").textContent(), /1\s*\/\s*1/);
  const result = await page.request.get(url);
  privateResponse(result);
  const html = await result.text();
  assert(html.includes(draft.correct_feedback));
  assert(!html.includes(otherDraft.correct_feedback));
  assert(!html.includes(otherDraft.incorrect_feedback));
  assert.equal(await page.getByRole("link", {name: draft.references, exact: true}).getAttribute("href"), draft.references);
  privateResponse(await page.request.post(url, {form: {csrf, choice_id: choiceId}, maxRedirects: 0}), 303);
}

export async function verifyQuestionStudio(administrator, reviewer, learner, anonymousPage, base) {
  const browser = administrator.browser();
  assert(browser, "question studio verification needs the running browser");
  const contexts = [];
  try {
    for (const original of [administrator, reviewer, learner]) {
      const context = await browser.newContext({javaScriptEnabled: false});
      contexts.push(context);
      await context.addCookies(await original.cookies());
    }
    const [author, editor, student] = await Promise.all(contexts.map(context => context.newPage()));
    privateResponse(await author.goto(new URL("/pt-BR/admin/programs", base).href));
    const programUrl = new URL(await author.getByRole("link", {
      name: "Certified Kubernetes Security Specialist", exact: true,
    }).getAttribute("href"), base).href;
    const programId = new URL(programUrl).pathname.split("/").pop();
    const bankUrl = programUrl + "/questions";
    const queueUrl = new URL("/pt-BR/review/questions", base).href;
    const reviewUrl = item => new URL(`/pt-BR/review/programs/${programId}/questions/${item}`, base).href;
    privateResponse(await author.goto(programUrl));
    await author.getByRole("link", {name: "Banco de questões", exact: true}).click();
    assert.equal(author.url(), bankUrl);
    const newQuestion = new URL(await author.getByRole("link", {name: "Nova questão", exact: true})
      .getAttribute("href"), bankUrl).href;
    assert.equal(new URL(newQuestion).searchParams.get("curriculum"), "1.37");
    for (const url of [bankUrl, newQuestion, queueUrl]) {
      privateResponse(await anonymousPage.request.get(url), 401);
      privateResponse(await learner.request.get(url), 403);
    }
    privateResponse(await reviewer.request.get(bankUrl), 403);
    privateResponse(await administrator.request.get(queueUrl), 403);

    const firstDraft = {
      curriculum: "1.37", objective: "cluster-hardening-1", item_id: ITEM_ID, revision: "1", language: "pt-BR",
      stem: "Questão do estúdio: qual objeto declara as permissões de uma identidade?",
      option_0: "Role", option_1: "RoleBinding", correct_index: "0",
      correct_feedback: "studio-private-v1-correct: A Role declara as permissões permitidas.",
      incorrect_feedback: "studio-private-v1-incorrect: A vinculação associa a identidade às permissões.",
      references: "https://kubernetes.io/docs/reference/access-authn-authz/rbac/",
    };
    const secondDraft = {...firstDraft, revision: "2", correct_index: "1",
      stem: "Questão do estúdio, revisão 2: qual objeto associa uma identidade às permissões?",
      correct_feedback: "studio-private-v2-correct: A RoleBinding associa a identidade à função.",
      incorrect_feedback: "studio-private-v2-incorrect: A declaração das permissões não cria a associação.",
    };
    const drafts = [firstDraft, secondDraft];
    const first = await saveQuestion(author, newQuestion, firstDraft);
    for (const url of [first.url, reviewUrl(first.id)]) {
      privateResponse(await anonymousPage.request.get(url), 401);
      privateResponse(await learner.request.get(url), 403);
    }
    privateResponse(await administrator.request.get(reviewUrl(first.id)), 403);
    privateResponse(await reviewer.request.get(first.url), 403);
    const replay = await administrator.request.post(first.endpoint, {form: first.values, maxRedirects: 0});
    privateResponse(replay, 303);
    assert.equal(cleanUrl(new URL(replay.headers().location, first.endpoint).href), first.url);
    privateResponse(await administrator.request.post(first.endpoint, {form: {...first.values,
      correct_feedback: "A alteração do gabarito exige outra revisão."}, maxRedirects: 0}), 409);

    assert.equal((await student.goto(new URL(`/pt-BR/programs/${programId}`, base).href)).status(), 200);
    await openLesson(student, "Synthetic reading fixture");
    const practiceUrl = student.url() + "/assessments";
    const unavailable = await student.goto(practiceUrl);
    privateResponse(unavailable);
    const unavailableHtml = await unavailable.text();
    noAnswers(unavailableHtml, drafts);
    assert(!unavailableHtml.includes(firstDraft.stem));
    assert.equal(await practiceForm(student).count(), 0);

    // The imported package fills many pages of the program's queue; the
    // editor narrows the queue to the program and pages until the draft.
    privateResponse(await editor.goto(`${queueUrl}?program=${programId}`));
    const draftLink = editor.locator(`a[href="${new URL(reviewUrl(first.id)).pathname}"]`);
    for (let page = 1; !(await draftLink.count()); page += 1) {
      assert(page < 100, "the draft is reachable from the queue");
      await editor.locator('.question-queue-pages a[rel="next"]').click();
      await editor.waitForURL(new RegExp(`page=${page + 1}`));
    }
    await draftLink.click();
    await approveQuestion(editor, reviewer, administrator, reviewUrl(first.id), firstDraft);
    const firstAttempt = await startAttempt(student, practiceUrl, firstDraft, drafts);
    privateResponse(await administrator.request.get(firstAttempt), 404);
    privateResponse(await reviewer.request.get(firstAttempt), 404);

    privateResponse(await author.goto(first.url));
    const revisionUrl = new URL(await author.locator('a[href*="/questions/new?from="]')
      .getAttribute("href"), first.url).href;
    const second = await saveQuestion(author, revisionUrl, secondDraft);
    assert.notEqual(first.id, second.id);
    const stillFirst = await student.request.get(practiceUrl);
    privateResponse(stillFirst);
    const stillFirstHtml = await stillFirst.text();
    noAnswers(stillFirstHtml, drafts);
    assert(stillFirstHtml.includes(firstDraft.stem));
    assert(!stillFirstHtml.includes(secondDraft.stem));
    await approveQuestion(editor, reviewer, administrator, reviewUrl(second.id), secondDraft);

    await answerAttempt(student, firstAttempt, firstDraft, first.values.option_id_0, secondDraft);
    const secondAttempt = await startAttempt(student, practiceUrl, secondDraft, drafts);
    assert.notEqual(firstAttempt, secondAttempt);
    await answerAttempt(student, secondAttempt, secondDraft, second.values.option_id_1, firstDraft);
    privateResponse(await student.goto(firstAttempt));
    await student.getByText(firstDraft.correct_feedback, {exact: true}).waitFor();
    assert(!(await student.content()).includes(secondDraft.correct_feedback));
    console.log("Question authoring and independent review, private keys, exact retry conflicts and two pinned learner results passed.");
  } finally {
    await Promise.all(contexts.map(context => context.close()));
  }
}
