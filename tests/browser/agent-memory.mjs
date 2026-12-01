import assert from "node:assert/strict";
import {mkdir} from "node:fs/promises";
import {join} from "node:path";

const uuid = /^[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}$/;

function privateResponse(response, status = 200) {
  assert(response, "expected an HTTP response");
  assert.equal(response.status(), status);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
  assert.equal(response.headers()["referrer-policy"], "no-referrer");
}

function pathOf(value, base) {
  const actual = new URL(value, base);
  assert.equal(actual.origin, new URL(base).origin);
  return actual.pathname + actual.search;
}

async function noHorizontalOverflow(page) {
  assert(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth + 1),
    "agent-memory pages must fit the mobile viewport without horizontal scrolling");
}

async function screenshot(page, filename) {
  const directory = process.env.TEST_GENERATION_SCREENSHOTS;
  if (!directory) return;
  await mkdir(directory, {recursive: true});
  await page.screenshot({path: join(directory, filename), fullPage: true});
}

async function memoryForm(page) {
  const button = page.getByRole("button", {name: "Guardar na memória do agente", exact: true});
  const form = button.locator("xpath=ancestor::form[1]");
  assert.equal((await form.getAttribute("method")).toLowerCase(), "post");
  const requestId = await form.locator('[name="request_id"]').inputValue();
  const csrf = await form.locator('[name="csrf"]').inputValue();
  assert.match(requestId, uuid);
  assert.match(csrf, /^[a-f0-9]{64}$/);
  assert.equal(await form.locator('[name="days"]').inputValue(), "30");
  assert.equal(await form.locator('[name="consent"]').isChecked(), false);
  assert.equal(await form.locator('[name="consent"]').getAttribute("required"), "");
  return {button, form, fields: {request_id: requestId, csrf, days: "30", consent: "yes"}};
}

function assertNoPrivateQuestion(value) {
  if (Array.isArray(value)) {
    for (const item of value) assertNoPrivateQuestion(item);
    return;
  }
  if (value === null || typeof value !== "object") return;
  for (const [key, child] of Object.entries(value)) {
    assert.notEqual(key, "question", "the private generation question must not enter an export");
    assertNoPrivateQuestion(child);
  }
}

async function exportedMemory(context, exportUrl) {
  const response = await context.request.get(exportUrl);
  privateResponse(response);
  assert.match(response.headers()["content-type"] ?? "", /^application\/json\b/);
  assert.equal(response.headers()["content-disposition"],
    'attachment; filename="agent-memory.json"');
  const exported = await response.json();
  assert.deepEqual(Object.keys(exported).sort(), ["items", "unavailable", "version"]);
  assert.equal(exported.version, 1);
  assert(Array.isArray(exported.items));
  assert(Array.isArray(exported.unavailable));
  assertNoPrivateQuestion(exported);
  return exported;
}

function assertRememberedItem(item, {claim, evidenceId, receiptId}) {
  assert.deepEqual(Object.keys(item).sort(), [
    "created_at", "evidence_id", "expires_at", "id", "ordinal", "receipt_id", "source",
  ]);
  assert.deepEqual(Object.keys(item.source).sort(), [
    "content_hash", "locale", "quote", "revision", "source_id", "text", "title",
  ]);
  for (const id of [item.id, item.evidence_id, item.receipt_id, item.source.source_id]) {
    assert.match(id, uuid);
  }
  assert.equal(item.evidence_id, evidenceId);
  assert.equal(item.receipt_id, receiptId);
  assert.equal(item.ordinal, 1);
  assert.equal(item.source.text, claim.text);
  assert.equal(item.source.quote, claim.quote);
  assert.equal(item.source.source_id, claim.source_id);
  assert.equal(item.source.revision, claim.revision);
  assert.equal(item.source.locale, "pt-BR");
  assert.equal(item.source.content_hash, claim.content_hash);
  assert.equal(typeof item.source.title, "string");
  assert(item.source.title.trim().length > 0);
  const createdAt = Date.parse(item.created_at);
  const expiresAt = Date.parse(item.expires_at);
  assert(Number.isFinite(createdAt) && Number.isFinite(expiresAt));
  assert(Math.abs((expiresAt - createdAt) / 86_400_000 - 30) < 0.01,
    "the selected 30-day retention must determine the expiry");
}

/**
 * Exercises generated claim -> explicit durable memory -> independently
 * consented generation, including forgetting and creating a fresh memory.
 *
 * The returned IDs identify the final live row. The disposable harness uses
 * them to verify that deleting the cited source cascades through agent memory.
 */
export async function verifyAgentMemory({owner, other, strict, anonymous, link, claim, receiptPath, base}) {
  assert(owner && other && strict && anonymous);
  assert.equal(claim.quote, "Conteúdo sintético complementar.");
  assert.match(claim.source_id, uuid);
  assert.match(claim.content_hash, /^[a-f0-9]{64}$/);

  const origin = new URL(base).origin;
  const receipt = new URL(receiptPath, base);
  const receiptMatch = receipt.pathname.match(
    /^\/pt-BR\/library\/evidence\/([a-f0-9-]{36})\/generations\/([a-f0-9-]{36})$/,
  );
  assert(receiptMatch, "receiptPath must identify the completed Portuguese generation receipt");
  const [, evidenceId, receiptId] = receiptMatch;
  assert.match(evidenceId, uuid);
  assert.match(receiptId, uuid);

  const previewPath = receipt.pathname + "/memory/1";
  const previewUrl = new URL(previewPath, base).href;
  const indexPath = "/pt-BR/library/memory";
  const indexUrl = new URL(indexPath, base).href;
  const exportUrl = new URL(indexPath + "/export", base).href;
  const composePath = `/pt-BR/library/evidence/${evidenceId}/generate`;
  const composeUrl = new URL(composePath, base).href;
  const sourcePath = `/pt-BR/lessons/${claim.source_id}`;
  const headers = {Origin: origin, "Sec-Fetch-Site": "same-origin"};
  assert.equal(await link.getAttribute("href"), previewPath);

  for (const [context, status] of [[anonymous, 401], [other, 404], [strict, 423]]) {
    privateResponse(await context.request.get(previewUrl), status);
  }
  for (const [context, status] of [[anonymous, 401], [strict, 423]]) {
    privateResponse(await context.request.get(indexUrl), status);
    privateResponse(await context.request.get(exportUrl), status);
  }

  const page = await owner.newPage();
  const focus = await owner.newPage();
  try {
    privateResponse(await page.goto(previewUrl));
    assert.equal(await page.locator("html").getAttribute("lang"), "pt-BR");
    const previewSource = page.locator(".memory-source");
    assert.equal(await previewSource.locator(".memory-claim").textContent(), claim.text);
    assert.equal(await previewSource.locator("blockquote > p").textContent(), claim.quote);
    assert.equal(await previewSource.getByRole("link", {
      name: "Abrir aula de origem", exact: true,
    }).getAttribute("href"), sourcePath);
    assert.equal(await page.locator([
      '[name="evidence_id"]', '[name="receipt_id"]', '[name="ordinal"]', '[name="source_id"]',
      '[name="source_locale"]', '[name="text"]', '[name="quote"]', '[name="title"]',
      '[name="revision"]', '[name="content_hash"]',
    ].join(", ")).count(), 0, "the browser must not be authoritative for remembered source fields");

    await page.getByRole("link", {name: "English", exact: true}).click();
    assert.equal(pathOf(page.url(), base), previewPath.replace("/pt-BR/", "/en-US/"));
    assert.equal(await page.locator("html").getAttribute("lang"), "en-US");
    assert.equal(await page.locator(`a[href="${sourcePath}"]`).count(), 1,
      "changing the UI language must not change the pinned source edition");
    assert.equal(await page.locator("blockquote > p").textContent(), claim.quote);
    await page.getByRole("link", {name: "Português", exact: true}).click();
    assert.equal(pathOf(page.url(), base), previewPath);

    await screenshot(page, "agent-memory-confirmation-desktop.png");
    await page.setViewportSize({width: 390, height: 844});
    await noHorizontalOverflow(page);
    await screenshot(page, "agent-memory-confirmation-mobile.png");
    await page.setViewportSize({width: 1280, height: 840});

    const initial = await memoryForm(page);
    assert.equal(pathOf(await initial.form.getAttribute("action"), base), previewPath);
    const postConfirmation = form => owner.request.post(previewUrl, {
      form, headers, maxRedirects: 0,
    });
    privateResponse(await postConfirmation({
      request_id: initial.fields.request_id, csrf: initial.fields.csrf, days: "30",
    }), 422);
    privateResponse(await postConfirmation({...initial.fields, csrf: "invalid"}), 403);
    privateResponse(await postConfirmation({...initial.fields,
      evidence_id: evidenceId, receipt_id: receiptId, ordinal: "1", source_id: claim.source_id,
      source_locale: "pt-BR", text: claim.text, quote: claim.quote,
      title: "Título controlado pelo navegador", revision: String(claim.revision),
      content_hash: claim.content_hash,
    }), 422);

    await initial.form.locator('[name="consent"]').check();
    const [saved, concurrent] = await Promise.all([
      page.waitForResponse(response => response.request().method() === "POST"
        && new URL(response.url()).pathname === previewPath),
      postConfirmation(initial.fields),
      initial.button.click(),
    ]);
    privateResponse(saved, 303);
    privateResponse(concurrent, 303);
    assert.equal(pathOf(saved.headers().location, base), indexPath);
    assert.equal(pathOf(concurrent.headers().location, base), indexPath);
    await page.waitForURL(indexUrl);
    privateResponse(await postConfirmation(initial.fields), 303);

    const firstExport = await exportedMemory(owner, exportUrl);
    assert.equal(firstExport.items.length, 1);
    assert.deepEqual(firstExport.unavailable, []);
    const remembered = firstExport.items[0];
    assertRememberedItem(remembered, {claim, evidenceId, receiptId});
    assert.equal(remembered.id, initial.fields.request_id);

    privateResponse(await page.reload());
    const row = page.locator(".memory-entry");
    assert.equal(await row.count(), 1);
    assert.equal(await row.locator(".memory-claim").textContent(), claim.text);
    assert.equal(await row.locator("blockquote > p").textContent(), claim.quote);
    assert.equal(await row.locator("blockquote footer span").textContent(),
      `${remembered.source.title} · revisão ${claim.revision}`);
    const storedDate = row.locator("time").first();
    assert.equal(await storedDate.getAttribute("datetime"), remembered.created_at);
    const [year, month, day] = remembered.created_at.split("T")[0].split("-");
    assert.equal(await storedDate.textContent(), `${day}/${month}/${year}`);
    assert.equal(await row.getByRole("link", {
      name: "Abrir aula de origem", exact: true,
    }).getAttribute("href"), sourcePath);
    await page.getByRole("link", {name: "English", exact: true}).click();
    assert.equal(pathOf(page.url(), base), "/en-US/library/memory");
    assert.equal(await page.locator(`a[href="${sourcePath}"]`).count(), 1);
    await page.getByRole("link", {name: "Português", exact: true}).click();
    assert.equal(pathOf(page.url(), base), indexPath);

    const focusPath = `${composePath}?memory=${remembered.id}`;
    const focusUrl = new URL(focusPath, base).href;
    const focusLink = row.getByRole("link", {name: "Usar em novo rascunho", exact: true});
    assert.equal(await focusLink.count(), 1);
    assert.equal(await focusLink.getAttribute("href"), focusPath);
    assert.equal(await page.locator(`a[href*="${encodeURIComponent(claim.text)}"]`).count(), 0,
      "remembered prose must not be copied into a URL");

    for (const [context, status] of [[anonymous, 401], [other, 404], [strict, 423]]) {
      privateResponse(await context.request.get(focusUrl), status);
    }
    const otherIndex = await other.request.get(indexUrl);
    privateResponse(otherIndex);
    assert.doesNotMatch(await otherIndex.text(), new RegExp(remembered.id));
    const otherExport = await exportedMemory(other, exportUrl);
    assert.equal(otherExport.items.some(item => item.id === remembered.id), false);
    assert.equal(otherExport.unavailable.some(item => item.id === remembered.id), false);

    privateResponse(await focus.goto(composeUrl));
    const historyBefore = await focus.locator(".generation-history a").count();
    const focusedRequests = [];
    focus.on("request", request => focusedRequests.push({method: request.method(), url: request.url()}));
    privateResponse(await focus.goto(focusUrl));
    assert.equal(pathOf(focus.url(), base), focusPath);
    const normalizedTitle = remembered.source.title.split(/\s+/).join(" ").trim();
    const focusedQuestion = await focus.getByLabel(
      "Pergunta para o modelo local", {exact: true},
    ).inputValue();
    assert.equal(focusedQuestion,
      `O que devo praticar depois de estudar ${normalizedTitle}?`);
    assert(focusedQuestion.includes(normalizedTitle),
      "the editable follow-up must retain the complete public source title");
    const independentConsent = focus.getByRole("checkbox", {
      name: "Autorizo esta solicitação de geração local.", exact: true,
    });
    assert.equal(await independentConsent.isChecked(), false,
      "remembering a source must not pre-authorize a model request");
    assert.equal(await independentConsent.getAttribute("required"), "");
    assert.equal(await focus.locator('[name="memory"]').count(), 0,
      "the memory record itself must not become model form input");
    assert.equal(await focus.locator(".generation-history a").count(), historyBefore,
      "opening a remembered source must not enqueue another generation job");
    assert.equal(focusedRequests.some(request => request.method === "POST"), false);
    assert.equal(focusedRequests.some(request => new URL(request.url).origin !== origin), false,
      "no remembered content may reach a third party before independent generation consent");
    await focus.setViewportSize({width: 390, height: 844});
    await noHorizontalOverflow(focus);
    await screenshot(focus, "agent-memory-focused-generation-mobile.png");

    await page.setViewportSize({width: 390, height: 844});
    await noHorizontalOverflow(page);
    await screenshot(page, "agent-memory-index-mobile.png");
    await page.setViewportSize({width: 1280, height: 840});

    const forgetButton = page.getByRole("button", {name: "Remover da memória", exact: true});
    const forgetForm = forgetButton.locator("xpath=ancestor::form[1]");
    assert.equal((await forgetForm.getAttribute("method")).toLowerCase(), "post");
    const forgetPath = `/pt-BR/library/memory/${remembered.id}/forget`;
    assert.equal(pathOf(await forgetForm.getAttribute("action"), base), forgetPath);
    const forgetCsrf = await forgetForm.locator('[name="csrf"]').inputValue();
    assert.match(forgetCsrf, /^[a-f0-9]{64}$/);
    assert.equal(await forgetForm.locator("input").count(), 1,
      "forgetting needs only the server-sealed memory identifier and CSRF field");
    const forgetUrl = new URL(forgetPath, base).href;
    privateResponse(await owner.request.post(forgetUrl, {
      form: {csrf: "invalid"}, headers, maxRedirects: 0,
    }), 403);
    const [forgotten] = await Promise.all([
      page.waitForResponse(response => response.request().method() === "POST"
        && new URL(response.url()).pathname === forgetPath),
      forgetButton.click(),
    ]);
    privateResponse(forgotten, 303);
    assert.equal(pathOf(forgotten.headers().location, base), indexPath);
    await page.waitForURL(indexUrl);

    privateResponse(await postConfirmation(initial.fields), 409);
    privateResponse(await owner.request.get(focusUrl), 404);
    const forgottenExport = await exportedMemory(owner, exportUrl);
    assert.equal(forgottenExport.items.some(item => item.id === remembered.id), false);
    assert.deepEqual(forgottenExport.unavailable, []);
    assert.equal(await page.locator(`a[href="${focusPath}"]`).count(), 0);

    privateResponse(await page.goto(previewUrl));
    const replacement = await memoryForm(page);
    assert.notEqual(replacement.fields.request_id, initial.fields.request_id,
      "forgetting must require a fresh confirmation rather than resurrecting the old request");
    await replacement.form.locator('[name="consent"]').check();
    const [resaved] = await Promise.all([
      page.waitForResponse(response => response.request().method() === "POST"
        && new URL(response.url()).pathname === previewPath),
      replacement.button.click(),
    ]);
    privateResponse(resaved, 303);
    assert.equal(pathOf(resaved.headers().location, base), indexPath);
    await page.waitForURL(indexUrl);

    const finalExport = await exportedMemory(owner, exportUrl);
    assert.equal(finalExport.items.length, 1);
    assert.deepEqual(finalExport.unavailable, []);
    const active = finalExport.items[0];
    assertRememberedItem(active, {claim, evidenceId, receiptId});
    assert.equal(active.id, replacement.fields.request_id);
    assert.notEqual(active.id, remembered.id);
    privateResponse(await owner.request.get(new URL(
      `${composePath}?memory=${active.id}`, base,
    ).href));
    privateResponse(await owner.request.get(focusUrl), 404);

    console.log("Explicit scoped agent memory, private export, independent model consent, forgetting and fresh re-save passed.");
    return {id: active.id, evidenceId: active.evidence_id, sourceId: active.source.source_id};
  } finally {
    await focus.close();
    await page.close();
  }
}
