import assert from "node:assert/strict";
import {createHash, randomUUID} from "node:crypto";
import {mkdir, writeFile} from "node:fs/promises";
import {join} from "node:path";
import {chromium} from "playwright";
import {verifyGeneratedDiagrams} from "./generated-diagrams.mjs";
import {verifyGeneratedLessonDrafts} from "./generated-lesson-drafts.mjs";
import {verifyAgentMemory} from "./agent-memory.mjs";

// The disposable generation harness owns fixtures, worker execution and cleanup.
// This browser run leaves exactly one queued job and creates no evidence sets.
const base = process.env.TEST_BASE_URL;
assert(base, "TEST_BASE_URL is required");
const origin = new URL(base).origin;
assert(["127.0.0.1", "localhost", "[::1]"].includes(new URL(base).hostname),
  "generation browser verification requires the local fixture server");
const evidenceId = "48480000-0000-4000-8000-000000000049";
const lessonId = "48480000-0000-4000-8000-000000000048";
const englishEvidenceId = process.env.TEST_ENGLISH_EVIDENCE_ID;
const completedId = process.env.TEST_COMPLETED_GENERATION_RECEIPT;
const uuid = /^[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}$/;
assert.match(englishEvidenceId ?? "", uuid, "TEST_ENGLISH_EVIDENCE_ID is required");
assert.match(completedId ?? "", uuid, "TEST_COMPLETED_GENERATION_RECEIPT is required");
const question = "Qual é o conteúdo complementar?";
const composePath = (locale = "pt-BR", evidence = evidenceId) =>
  `/${locale}/library/evidence/${evidence}/generate`;
const receiptPath = id => `/pt-BR/library/evidence/${evidenceId}/generations/${id}`;
const apiPath = id => `/api/retrieval/evidence-sets/${evidenceId}/generations/${id}`;
const address = path => new URL(path, base).href;
const headers = {Origin: origin, "Sec-Fetch-Site": "same-origin"};
const cardPath = locale => `/${locale}/library/evidence/${evidenceId}/generations/${completedId}/cards/1`;

function privateResponse(response, status = 200) {
  assert(response, "expected an HTTP response");
  assert.equal(response.status(), status);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
}

function privatePageResponse(response, status = 200) {
  privateResponse(response, status);
  assert.equal(response.headers()["referrer-policy"], "no-referrer");
}

function opaqueUrl(actual, path) {
  const url = new URL(actual, base);
  assert.equal(url.origin, origin);
  assert.equal(url.pathname, path);
  assert.equal(url.search, "", "the private question must not enter the URL");
  assert.equal(url.hash, "");
}

function formKey(token, requestId) {
  const hash = createHash("sha256");
  for (const part of ["matrix.authoring.v1", "library-generation", "pt-BR",
    `${evidenceId}/${requestId}`, token]) {
    const bytes = Buffer.from(part);
    const length = Buffer.alloc(8);
    length.writeBigUInt64BE(BigInt(bytes.length));
    hash.update(length).update(bytes);
  }
  return hash.digest("hex");
}

async function formValues(page) {
  const form = page.locator("form.generation-form");
  assert.equal((await form.getAttribute("method")).toLowerCase(), "post");
  const fields = {
    csrf: await form.locator('input[name="csrf"]').inputValue(),
    request_id: await form.locator('input[name="request_id"]').inputValue(),
  };
  assert.match(fields.request_id, uuid);
  assert.match(fields.csrf, /^[a-f0-9]{64}$/);
  return fields;
}

async function noHorizontalOverflow(page, selector = ".generation-sheet") {
  assert(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth + 1),
    "generation pages must fit the mobile viewport without horizontal scrolling");
  const box = await page.locator(selector).boundingBox();
  assert(box && box.x >= -1 && box.x + box.width <= page.viewportSize().width + 1);
}

async function screenshot(page, filename) {
  const directory = process.env.TEST_GENERATION_SCREENSHOTS;
  if (!directory) return;
  await mkdir(directory, {recursive: true});
  await page.screenshot({path: join(directory, filename), fullPage: true});
}

async function verifyGeneratedFlashcard(owner, other, strict, anonymous, link, claim) {
  assert.equal(await link.getAttribute("href"), cardPath("pt-BR"));
  for (const [context, status] of [[anonymous, 401], [other, 404], [strict, 423]]) {
    privateResponse(await context.request.get(address(cardPath("pt-BR"))), status);
  }
  const page = await owner.newPage();
  try {
    privatePageResponse(await page.goto(address(cardPath("pt-BR"))));
    assert(await page.getByRole("heading", {level: 1}).isVisible());
    assert.equal(await page.locator("blockquote p").textContent(), claim.quote);
    assert(await page.locator(`a[href="/pt-BR/lessons/${lessonId}"]`).isVisible());
    const sourceLocaleLink = page.getByRole("link", {name: "English", exact: true});
    await sourceLocaleLink.click();
    opaqueUrl(page.url(), cardPath("en-US"));
    assert.equal(await page.locator("html").getAttribute("lang"), "en-US");
    assert(await page.locator(`a[href="/pt-BR/lessons/${lessonId}"]`).isVisible());
    await page.getByRole("link", {name: "Português", exact: true}).click();
    opaqueUrl(page.url(), cardPath("pt-BR"));

    const form = page.locator('form:has(textarea[name="answer"])');
    const questionField = form.getByLabel("Pergunta", {exact: true});
    const answerField = form.getByLabel("Resposta", {exact: true});
    const suggestedQuestion = await questionField.inputValue();
    const suggestedAnswer = await answerField.inputValue();
    assert(suggestedAnswer.length > 0 && claim.quote.includes(suggestedAnswer));
    if (suggestedQuestion) assert(suggestedQuestion.includes("[…]"));
    await noHorizontalOverflow(page, ".generated-card-sheet");
    await screenshot(page, "generated-flashcard-desktop.png");
    await page.setViewportSize({width: 390, height: 844});
    await noHorizontalOverflow(page, ".generated-card-sheet");
    await screenshot(page, "generated-flashcard-mobile.png");

    const id = await form.locator('[name="id"]').inputValue();
    const csrf = await form.locator('[name="csrf"]').inputValue();
    assert.match(id, uuid);
    assert.match(csrf, /^[a-f0-9]{64}$/);
    const editedQuestion = "Qual termo falta? </textarea><script>window.cardProbe=1</script>";
    const fields = {id, csrf, question: editedQuestion, answer: suggestedAnswer, target: "91"};
    const post = body => owner.request.post(address(cardPath("pt-BR")),
      {form: body, maxRedirects: 0});
    privatePageResponse(await post({...fields, csrf: "incorrect"}), 403);
    const invalid = await post({...fields, target: "69"});
    privatePageResponse(invalid, 422);
    const invalidHtml = await invalid.text();
    assert.match(invalidHtml, /window\.cardProbe/);
    assert.doesNotMatch(invalidHtml, /<script>window\.cardProbe/);

    await questionField.fill(editedQuestion);
    await form.locator('[name="target"]').fill(fields.target);
    const [saved] = await Promise.all([
      page.waitForResponse(response => response.request().method() === "POST"
        && new URL(response.url()).pathname === cardPath("pt-BR")),
      form.getByRole("button", {name: "Salvar nas revisões", exact: true}).click(),
    ]);
    privatePageResponse(saved, 303);
    await page.waitForURL(address("/pt-BR/reviews"));
    assert(await page.getByRole("heading", {name: editedQuestion, exact: true}).isVisible());
    await page.getByText("Revelar resposta", {exact: true}).click();
    assert(await page.getByText(suggestedAnswer, {exact: true}).isVisible());
    const [rated] = await Promise.all([
      page.waitForResponse(response => response.request().method() === "POST"
        && new URL(response.url()).pathname === `/pt-BR/reviews/${id}`),
      page.getByRole("button", {name: "Bom", exact: true}).click(),
    ]);
    privateResponse(rated, 303);
    for (const replay of await Promise.all([post(fields), post(fields)])) {
      privatePageResponse(replay, 303);
    }
    privatePageResponse(await post({...fields, answer: "Resposta diferente"}), 409);
    privateResponse(await page.goto(address("/pt-BR/reviews/history")));
    assert(await page.getByText(editedQuestion, {exact: true}).isVisible());
    assert.equal(await page.locator("script").count(), 0);
    console.log("The cited flashcard kept its scope, saved the learner's edits and entered FSRS exactly once.");
    return id;
  } finally {
    await page.close();
  }
}

const browser = await chromium.launch({executablePath: process.env.CHROME_BINARY || undefined});
try {
  async function contextFor(token) {
    const context = await browser.newContext({
      javaScriptEnabled: false, viewport: {width: 1280, height: 840},
    });
    if (token) {
      assert.match(token, /^[a-f0-9]{64}$/, "the harness must provide synthetic session tokens");
      await context.addCookies([{
        name: "__Host-matrix", value: token, url: origin.replace("http:", "https:") + "/",
        secure: true, httpOnly: true, sameSite: "Strict",
      }]);
    }
    return context;
  }
  for (const name of ["TEST_SESSION", "TEST_SECOND_SESSION", "TEST_STRICT_SESSION"]) {
    assert(process.env[name], `${name} is required`);
  }
  const owner = await contextFor(process.env.TEST_SESSION);
  const other = await contextFor(process.env.TEST_SECOND_SESSION);
  const strict = await contextFor(process.env.TEST_STRICT_SESSION);
  const anonymous = await contextFor();
  const page = await owner.newPage();
  const navigationUrls = [];
  const nativePosts = [];
  page.on("request", request => {
    if (request.isNavigationRequest()) navigationUrls.push(request.url());
    if (request.method() === "POST") nativePosts.push(request.url());
  });
  const post = (context, fields, options = {}) => context.request.post(address(composePath()), {
    form: fields, headers, maxRedirects: 0, ...options,
  });

  for (const [context, status] of [[anonymous, 401], [other, 404], [strict, 423]]) {
    for (const path of [composePath(), receiptPath(completedId)]) {
      privateResponse(await context.request.get(address(path)), status);
    }
  }

  // Both languages render their own native, initially unconsented forms.
  privatePageResponse(await page.goto(address(composePath("en-US", englishEvidenceId))));
  assert.equal(await page.locator("html").getAttribute("lang"), "en-US");
  await page.getByRole("heading", {name: "Draft from sources", exact: true, level: 1}).waitFor();
  assert(await page.getByLabel("Question for the local model", {exact: true}).isVisible());
  assert(await page.getByRole("button", {name: "Request draft", exact: true}).isVisible());
  assert.equal(await page.getByRole("checkbox", {
    name: "I consent to this local generation request.", exact: true,
  }).isChecked(), false);
  const canonical = await owner.request.get(address(composePath("en-US")), {maxRedirects: 0});
  privatePageResponse(canonical, 303);
  opaqueUrl(canonical.headers().location, composePath());

  privateResponse(await page.goto(address(`/pt-BR/library/evidence/${evidenceId}`)));
  const generate = page.getByRole("link", {name: "Gerar rascunho com IA", exact: true});
  assert.equal(await generate.getAttribute("href"), composePath());
  await generate.click();
  await page.getByRole("heading", {name: "Rascunho com fontes", exact: true, level: 1}).waitFor();
  opaqueUrl(page.url(), composePath());
  const historyBefore = await page.locator(".generation-history a").evaluateAll(links =>
    links.map(link => link.getAttribute("href")));
  assert(historyBefore.includes(receiptPath(completedId)));
  const input = page.getByLabel("Pergunta para o modelo local", {exact: true});
  const consent = page.getByRole("checkbox", {
    name: "Autorizo esta solicitação de geração local.", exact: true,
  });
  const submit = page.getByRole("button", {name: "Solicitar rascunho", exact: true});
  assert.equal(await consent.isChecked(), false);
  assert.equal(await consent.getAttribute("required"), "");
  await input.fill(question);
  await screenshot(page, "generation-compose.png");
  await input.focus();
  await page.keyboard.press("Tab");
  assert(await consent.evaluate(element => element === document.activeElement));
  await page.keyboard.press("Tab");
  assert(await submit.evaluate(element => element === document.activeElement));
  await page.keyboard.press("Enter");
  assert(await consent.evaluate(element => element.validity.valueMissing));
  assert.equal(nativePosts.length, 0, "native validation must prevent sending before consent");
  opaqueUrl(page.url(), composePath());
  const signed = await formValues(page);
  const fields = {...signed, question, consent: "yes"};

  // A native constraint is not the server's authorization boundary.
  privatePageResponse(await post(owner, {...signed, question}), 403);
  privatePageResponse(await post(owner, {...fields, csrf: "invalid"}), 403);
  privatePageResponse(await post(owner, {...fields, request_id: randomUUID()}), 403);
  privatePageResponse(await post(owner, fields, {
    headers: {Origin: "https://cross-site.example.invalid", "Sec-Fetch-Site": "cross-site"},
  }), 403);
  privatePageResponse(await post(other, fields), 403);
  privatePageResponse(await post(other, {...fields,
    csrf: formKey(process.env.TEST_SECOND_SESSION, fields.request_id),
  }), 404);
  privateResponse(await post(strict, {...fields,
    csrf: formKey(process.env.TEST_STRICT_SESSION, fields.request_id),
  }), 423);
  privatePageResponse(await post(anonymous, fields), 401);
  privatePageResponse(await owner.request.post(address(composePath("en-US")), {
    form: fields, headers, maxRedirects: 0,
  }), 403);

  // An invalid retained draft exercises SSR escaping without enqueueing a job.
  const probe = '</TeXtArEa><script data-generation-probe="escaped">fixture</script>' + "x".repeat(513);
  const invalid = await post(owner, {...fields, question: probe});
  privatePageResponse(invalid, 422);
  const invalidHtml = await invalid.text();
  assert.match(invalidHtml, /data-generation-probe/);
  assert.match(invalidHtml, /&lt;\/TeXtArEa(?:&gt;|>)&lt;script\b/);
  assert.doesNotMatch(invalidHtml, /<script\b[^>]*data-generation-probe/i);

  // Compare real model output to its persisted, verified receipt, not expected prose.
  const completedResponse = await owner.request.get(address(apiPath(completedId)));
  privateResponse(completedResponse);
  const completed = await completedResponse.json();
  assert.equal(completed.state, "completed");
  assert.equal(completed.answer.status, "answered");
  assert.equal(completed.answer.policy, "grounded-draft/1");
  assert(completed.answer.claims.length >= 1 && completed.answer.claims.length <= 2);
  assert.equal(Object.hasOwn(completed, "question"), false);
  privatePageResponse(await page.goto(address(receiptPath(completedId))));
  await page.getByRole("heading", {name: "Estado do rascunho", exact: true, level: 1}).waitFor();
  assert(await page.locator(".generation-phase.completed").isVisible());
  const claims = page.locator(".generation-claim");
  assert.equal(await claims.count(), completed.answer.claims.length);
  for (const [index, claim] of completed.answer.claims.entries()) {
    assert.equal(claim.citation, "S2");
    assert.equal(claim.source_id, lessonId);
    assert.equal(claim.revision, 1);
    assert.match(claim.content_hash, /^[a-f0-9]{64}$/);
    assert.equal(Array.from("Conteúdo sintético complementar.").slice(claim.start, claim.end).join(""), claim.quote);
    const rendered = claims.nth(index);
    assert.equal(await rendered.locator(".generation-claim-text").textContent(), claim.text);
    assert.equal(await rendered.locator(".generation-claim-text *").count(), 0,
      "model prose must render as text, without model-supplied HTML elements");
    assert.equal(await rendered.locator("blockquote > p").textContent(), claim.quote);
    assert.equal(await rendered.locator("blockquote > p *").count(), 0);
    const sourceLink = rendered.locator(`a[href="/pt-BR/lessons/${lessonId}"]`);
    assert.equal(await sourceLink.count(), 1);
    assert.equal(await rendered.locator("blockquote footer span").textContent(), "S2 · revisão 1");
  }
  const generatedCardId = await verifyGeneratedFlashcard(owner, other, strict, anonymous,
    claims.first().getByRole("link", {name: "Criar cartão de revisão", exact: true}),
    completed.answer.claims[0]);
  if (process.env.VERIFY_GENERATED_DIAGRAM_EDITORS === "1") {
    await verifyGeneratedDiagrams({owner, other, strict, anonymous,
      link: claims.first().getByRole("link", {name: "Criar mapa de evidências", exact: true}),
      claim: completed.answer.claims[0], receiptPath: receiptPath(completedId), base});
  }
  let generatedLesson = null;
  if (process.env.VERIFY_GENERATED_LESSON_DRAFTS === "1") {
    const publishedProgram = process.env.TEST_GENERATION_PROGRAM;
    assert.match(publishedProgram ?? "", uuid);
    generatedLesson = await verifyGeneratedLessonDrafts({owner, other, strict, anonymous, reviewer: other,
      link: claims.first().getByRole("link", {name: "Criar rascunho de aula", exact: true}),
      claim: completed.answer.claims[0], receiptPath: receiptPath(completedId), base, publishedProgram});
  }
  let agentMemory = null;
  if (process.env.VERIFY_AGENT_MEMORY === "1") {
    agentMemory = await verifyAgentMemory({owner, other, strict, anonymous,
      link: claims.first().getByRole("link", {name: "Guardar na memória", exact: true}),
      claim: completed.answer.claims[0], receiptPath: receiptPath(completedId), base});
  }
  assert.equal(await page.locator("[data-generation-probe]").count(), 0);
  await page.setViewportSize({width: 390, height: 844});
  await noHorizontalOverflow(page);
  await screenshot(page, "generation-receipt-mobile.png");
  privatePageResponse(await page.reload());
  assert.equal(await claims.count(), completed.answer.claims.length);

  // Enqueue through the no-script form once; the harness runs its worker afterward.
  privatePageResponse(await page.goto(address(composePath())));
  await input.fill(question);
  await noHorizontalOverflow(page);
  const queued = await formValues(page);
  await consent.focus();
  await page.keyboard.press("Space");
  assert.equal(await consent.isChecked(), true);
  await page.keyboard.press("Tab");
  assert(await submit.evaluate(element => element === document.activeElement));
  const [submitted] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST"
      && new URL(response.url()).pathname === composePath()),
    page.waitForEvent("domcontentloaded"),
    page.keyboard.press("Enter"),
  ]);
  privatePageResponse(submitted, 303);
  opaqueUrl(submitted.headers().location, receiptPath(queued.request_id));
  opaqueUrl(page.url(), receiptPath(queued.request_id));
  if (process.env.TEST_GENERATION_BROWSER_RECEIPT_FILE) {
    await writeFile(process.env.TEST_GENERATION_BROWSER_RECEIPT_FILE,
      JSON.stringify({evidence_id: evidenceId, receipt_id: queued.request_id, card_id: generatedCardId,
        generated_lesson: generatedLesson, agent_memory: agentMemory}) + "\n", {mode: 0o600});
  }
  assert.equal(nativePosts.length, 1);
  await page.getByRole("heading", {name: "Estado do rascunho", exact: true, level: 1}).waitFor();
  assert(await page.locator(".generation-phase.queued").isVisible());
  assert.equal(await page.locator(".generation-claim").count(), 0);
  assert.equal(await page.getByText(question, {exact: true}).count(), 0);
  await noHorizontalOverflow(page);
  privatePageResponse(await page.reload());
  assert(await page.locator(".generation-phase.queued").isVisible());
  const refresh = page.getByRole("link", {name: "Atualizar estado", exact: true});
  assert.equal(await refresh.getAttribute("href"), receiptPath(queued.request_id));
  await refresh.click();
  assert(await page.locator(".generation-phase.queued").isVisible());
  const queuedResponse = await owner.request.get(address(apiPath(queued.request_id)));
  privateResponse(queuedResponse);
  const persisted = await queuedResponse.json();
  assert.equal(persisted.state, "queued");
  assert.equal(Object.hasOwn(persisted, "answer"), false);
  assert.equal(Object.hasOwn(persisted, "question"), false);

  const retry = await post(owner, {...queued, question, consent: "yes"});
  privatePageResponse(retry, 303);
  opaqueUrl(retry.headers().location, receiptPath(queued.request_id));
  privatePageResponse(await post(owner, {...queued, question: "Uma pergunta diferente?", consent: "yes"}), 409);
  for (const [context, status] of [[anonymous, 401], [other, 404], [strict, 423]]) {
    privateResponse(await context.request.get(address(receiptPath(queued.request_id))), status);
  }
  await page.getByRole("link", {name: "Solicitação e histórico", exact: true}).click();
  opaqueUrl(page.url(), composePath());
  const history = page.locator(".generation-history a");
  assert.equal(await history.count(), historyBefore.length + 1);
  assert.equal(await page.locator(`.generation-history a[href="${receiptPath(queued.request_id)}"]`).count(), 1);
  assert.equal(await page.locator(`.generation-history a[href="${receiptPath(completedId)}"]`).count(), 1);
  assert.equal(await consent.isChecked(), false, "each new request needs fresh explicit consent");
  assert.equal(await input.inputValue(), "", "the prior private question must not be prefilled from history");
  await noHorizontalOverflow(page);
  for (const url of navigationUrls) {
    assert.equal(new URL(url).origin, origin);
    assert.equal(new URL(url).search, "");
  }
  console.log("No-script bilingual generation, explicit consent, scoped seals, private receipts, exact cited output, immutable retries and mobile layout passed; one browser job remains queued.");
} finally {
  await browser.close();
}
