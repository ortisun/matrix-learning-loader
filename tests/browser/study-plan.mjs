import assert from "node:assert/strict";
import {createHash} from "node:crypto";
import {practiceResult} from "./mistakes.mjs";
import {syntheticPng} from "./visual-memory.mjs";

function privateResponse(response, status = 200) {
  assert.equal(response.status(), status);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
}

async function csrfFor(context, scope) {
  const cookie = (await context.cookies()).find(cookie => cookie.name === "__Host-matrix");
  assert.match(cookie?.value ?? "", /^[a-f0-9]{64}$/);
  return createHash("sha256").update(`matrix.note.form.v1:${cookie.value}${scope}`).digest("hex");
}

async function fields(form, names) {
  const values = {};
  for (const name of names) values[name] = await form.locator(`[name="${name}"]`).inputValue();
  return values;
}

async function nativePost(page, form, button, endpoint, status = 303) {
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST"
      && new URL(response.url()).pathname === new URL(endpoint).pathname),
    form.getByRole("button", {name: button, exact: true}).click(),
  ]);
  privateResponse(response, status);
  await page.waitForLoadState("domcontentloaded");
  return response;
}

async function createCard(page, lesson, question, answer) {
  const endpoint = `${lesson}/cards/new`;
  privateResponse(await page.goto(endpoint));
  const form = page.locator('form:has(textarea[name="question"])');
  const id = await form.locator('[name="id"]').inputValue();
  assert.match(id, /^[a-f0-9-]{36}$/);
  await form.getByLabel("Pergunta", {exact: true}).fill(question);
  await form.getByLabel("Resposta", {exact: true}).fill(answer);
  await form.getByLabel("Retenção desejada (%)", {exact: true}).fill("90");
  await nativePost(page, form, "Criar cartão", endpoint);
  await page.waitForURL(url => url.pathname === "/pt-BR/reviews");
  return {id, question, answer, visual: false};
}

async function createVisualCard(page, lesson, question, answer) {
  const endpoint = `${lesson}/cards/visual/new`;
  privateResponse(await page.goto(endpoint));
  const form = page.locator('form[enctype="multipart/form-data"]');
  const id = await form.locator('[name="id"]').inputValue();
  assert.match(id, /^[a-f0-9-]{36}$/);
  const values = {
    question,
    answer,
    target: "90",
    description: "Plano cedro: diagrama privado da origem do artefato.",
    x: "2",
    y: "1",
    mask_width: "3",
    mask_height: "3",
  };
  for (const [name, value] of Object.entries(values)) {
    await form.locator(`[name="${name}"]`).fill(value);
  }
  await form.locator('[name="image"]').setInputFiles({
    name: "planned-visual.png", mimeType: "image/png", buffer: syntheticPng().bytes,
  });
  await nativePost(page, form, "Criar cartão visual", endpoint);
  await page.waitForURL(url => url.pathname === "/pt-BR/reviews");
  return {id, question, answer, visual: true};
}

async function batchHref(page) {
  const link = page.getByRole("link", {name: "Revisar cartões do plano", exact: true});
  assert.equal(await link.count(), 1);
  const url = new URL(await link.getAttribute("href"), page.url());
  assert.match(url.pathname, /^\/pt-BR\/study-plan\/[a-f0-9-]{36}\/reviews$/);
  return url.href;
}

async function progress(page, completed, assigned = 2) {
  const meter = page.locator(".study-plan-review-progress progress");
  assert.equal(Number(await meter.getAttribute("value")), completed);
  assert.equal(Number(await meter.getAttribute("max")), assigned);
}

async function refreshRecommendation(context, plan, batch, source, lesson, batchUrl, evidenceUrl) {
  const planUrl = new URL("/pt-BR/study-plan", batchUrl).href;
  const activity = plan.locator(".study-plan-activity");
  assert.equal(await activity.getAttribute("data-refreshed"), "false");
  assert.equal(new URL(await activity.locator(".study-plan-source").getAttribute("href"), planUrl).href, evidenceUrl);
  assert.match(new URL(evidenceUrl).pathname, /^\/pt-BR\/assessments\/[a-f0-9-]{36}$/,
    "the preceding dashboard fixture leaves qa-practice PT revision1 as the latest unresolved result");
  const settings = plan.locator('form:has(input[name="request_id"])');
  const stableFields = ["scope", "minutes", "target_date", "revision", "calendar_revision"];
  const preferences = await fields(settings, stableFields);
  const allocation = await plan.locator(".study-plan-allocation").textContent();
  const pending = batch.locator('.planned-review-card form:has([name="sequence"])');
  const pendingAction = await pending.getAttribute("action");
  const pendingFields = await fields(pending, ["sequence", "csrf"]);
  const counters = await batch.locator(".planned-reviews-heading dd").allTextContents();
  assert.deepEqual(counters, ["1", "1"]);

  privateResponse(await source.goto(evidenceUrl));
  await source.getByRole("heading", {name: "Qual recurso declara permissões em um namespace?", exact: true}).waitFor();
  assert.equal(await source.locator('.score-report[role="status"] .lab-score').textContent(), "0/1");
  const requests = [];
  const record = request => {
    if (new URL(request.url()).pathname === new URL(planUrl).pathname) requests.push(request.method());
  };
  context.on("request", record);
  try {
    // The same approved PT item and revision are graded through the normal
    // learner form; no fixture or persistence mutation resolves the old miss.
    const corrected = await practiceResult(source, lesson, "role", "reviewed-answer-sentinel");
    assert.notEqual(corrected, evidenceUrl);
    privateResponse(await source.goto(new URL("/pt-BR?minutes=45", planUrl).href));
    // A different item, revision or language can still require practice on this objective.
    const remainingPractice = source.locator('.today-block[data-kind="lesson"]')
      .filter({hasText: /errou uma questão/});
    privateResponse(await plan.goto(planUrl));
    await plan.locator('.study-plan-activity[data-refreshed="true"]').waitFor();
    const nextSource = activity.locator(".study-plan-source");
    assert(await nextSource.count() <= 1);
    const nextEvidence = await nextSource.count() ? await nextSource.getAttribute("href") : null;
    const hasAnotherMiss = nextEvidence?.includes("/assessments/") ?? false;
    assert.equal(await remainingPractice.count(), Number(hasAnotherMiss),
      "Today and the refreshed plan must agree on remaining practice evidence");
    if (hasAnotherMiss) {
      assert.equal(await remainingPractice.locator(".today-block-body a").getAttribute("href"),
        await activity.locator("h3 a").getAttribute("href"));
    }
    if (await nextSource.count()) {
      const nextUrl = new URL(await nextSource.getAttribute("href"), planUrl).href;
      assert.notEqual(nextUrl, evidenceUrl, "the resolved comparable miss must no longer drive the recommendation");
      assert.notEqual(nextUrl, corrected, "a full-score result must not be presented as a remaining mistake");
    }
    assert.equal(await batchHref(plan), batchUrl);
    await progress(plan, 1);
    assert.deepEqual(await fields(settings, stableFields), preferences);
    assert.equal(await plan.locator(".study-plan-allocation").textContent(), allocation);
    privateResponse(await plan.reload());
    assert.equal(await activity.getAttribute("data-refreshed"), "true");
    assert.equal(await batchHref(plan), batchUrl);
    await progress(plan, 1);
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await plan.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/study-plan-refreshed.png`, fullPage: true});
    }
    privateResponse(await batch.reload());
    assert.equal(await pending.getAttribute("action"), pendingAction);
    assert.deepEqual(await fields(pending, ["sequence", "csrf"]), pendingFields);
    assert.deepEqual(await batch.locator(".planned-reviews-heading dd").allTextContents(), counters);
  } finally {
    context.off("request", record);
  }
  assert(requests.length >= 1);
  assert(requests.every(method => method === "GET"), "recommendation refresh must not regenerate the saved plan");
}

async function completeActivity(owner, other, anonymousPage, page, stale, planUrl, planId) {
  privateResponse(await page.goto(planUrl));
  privateResponse(await stale.goto(planUrl));
  const activity = page.locator(".study-plan-activity");
  assert.equal(await activity.getAttribute("data-completed"), "false");
  const objective = await activity.getAttribute("data-objective");
  const lessonHref = await activity.locator("h3 a").getAttribute("href");
  const form = activity.locator("form.study-plan-studied-form");
  const endpoint = new URL(await form.getAttribute("action"), planUrl).href;
  assert.equal(new URL(endpoint).pathname, `/pt-BR/study-plan/${planId}/activity`);
  const submitted = await fields(form, ["edition", "csrf"]);
  assert.equal(new URL(lessonHref, planUrl).pathname, `/pt-BR/lessons/${submitted.edition}`,
    "the completion form must name the lesson the learner sees");
  assert.equal(submitted.csrf, await csrfFor(owner, `plan-activity/${planId}/${submitted.edition}`));

  privateResponse(await owner.request.post(endpoint, {
    form: {...submitted, csrf: "forged"}, maxRedirects: 0,
  }), 403);
  privateResponse(await anonymousPage.request.post(endpoint, {form: submitted, maxRedirects: 0}), 401);
  privateResponse(await other.request.post(endpoint, {form: {
    ...submitted, csrf: await csrfFor(other, `plan-activity/${planId}/${submitted.edition}`),
  }, maxRedirects: 0}), 404);
  privateResponse(await page.reload());
  assert.equal(await activity.getAttribute("data-completed"), "false",
    "rejected completion requests must leave today's activity open");

  await nativePost(page, form, "Marcar como estudada", endpoint);
  await page.waitForURL(url => url.pathname === "/pt-BR/study-plan" && url.searchParams.get("completed") === "true");
  await page.getByText("Atividade marcada como estudada.", {exact: false}).waitFor();
  assert.equal(await activity.getAttribute("data-completed"), "true");
  assert.equal(await activity.getAttribute("data-objective"), objective);
  assert.equal(await activity.locator("h3 a").getAttribute("href"), lessonHref,
    "today's plan must keep the completed lesson");
  assert.match(await activity.locator(".study-plan-studied time").textContent(), /^\d{2}:\d{2}$/);
  assert.equal(await activity.locator("form").count(), 0);
  assert.equal(await page.locator(`.study-plan-upcoming-activity[data-objective="${objective}"]`).count(), 0,
    "the completed objective must not be scheduled again in the next seven days");
  assert.equal(await page.getByRole("link", {name: "Revisar cartões do plano", exact: true}).count(), 0,
    "completion must not reopen finished reviews");
  await page.locator(".study-plan-complete").waitFor();

  // A tab opened before completion resubmits the same lesson idempotently.
  await nativePost(stale, stale.locator("form.study-plan-studied-form"), "Marcar como estudada", endpoint);
  await stale.waitForURL(url => url.searchParams.get("completed") === "true");
  assert.equal(await stale.locator(".study-plan-activity").getAttribute("data-completed"), "true");
  const otherPlan = await other.request.get(planUrl);
  privateResponse(otherPlan);
  assert(!(await otherPlan.text()).includes(`/study-plan/${planId}/activity`));
}

export async function verifyStudyPlan(owner, other, anonymousPage, base, lessonPtBr) {
  assert(new URL(lessonPtBr).pathname.startsWith("/pt-BR/lessons/"));
  const browser = owner.browser();
  assert(browser, "study plan verification requires the running browser");
  const context = await browser.newContext({javaScriptEnabled: false});
  try {
    await context.addCookies(await owner.cookies());
    const page = await context.newPage();
    const stale = await context.newPage();
    const source = await context.newPage();
    const planUrl = new URL("/pt-BR/study-plan", base).href;
    const queueUrl = new URL("/pt-BR/reviews", base).href;
    const historyUrl = `${queueUrl}/history`;
    privateResponse(await anonymousPage.request.get(planUrl), 401);
    privateResponse(await page.goto(queueUrl));
    await page.getByText("Nenhum cartão pendente.", {exact: true}).waitFor();
    privateResponse(await page.goto(historyUrl));
    const earlierReviews = await page.locator("tbody tr").count();
    const cards = [
      await createVisualCard(page, lessonPtBr,
        "Plano cedro: qual etapa confere a origem do artefato?",
        "Cedro: comparar a origem declarada com a referência publicada."),
      await createCard(page, lessonPtBr,
        "Plano safira: o que delimita permissões de um recurso?",
        "Safira: o papel declara as operações permitidas no escopo definido."),
    ];
    assert.notEqual(cards[0].id, cards[1].id);

    privateResponse(await page.goto(planUrl));
    await page.getByRole("heading", {name: "Plano de estudos", exact: true, level: 1}).waitFor();
    privateResponse(await stale.goto(planUrl));
    const form = page.locator('form:has(input[name="request_id"])');
    const staleForm = stale.locator('form:has(input[name="request_id"])');
    const scopes = await form.locator('select[name="scope"] option').evaluateAll(options => options.map(option => ({
      value: option.value, title: option.textContent,
    })));
    const matching = scopes.filter(option => option.value.endsWith(":1.37")
      && option.title.includes("Certified Kubernetes Security Specialist"));
    assert.equal(matching.length, 1);
    const scope = matching[0].value;
    const targetDate = new Date(Date.now() + 30 * 24 * 60 * 60 * 1000).toISOString().slice(0, 10);
    for (const target of [form, staleForm]) {
      await target.locator('[name="scope"]').selectOption(scope);
      await target.getByLabel("Minutos por dia", {exact: true}).fill("10");
      await target.getByLabel("Data-alvo", {exact: true}).fill(targetDate);
    }
    const payload = await fields(form, ["scope", "minutes", "target_date", "revision", "request_id", "csrf"]);
    assert.equal(payload.csrf, await csrfFor(owner, `study-plan/${payload.revision}/${payload.request_id}`));
    assert.equal(await staleForm.locator('[name="revision"]').inputValue(), payload.revision);
    assert.notEqual(await staleForm.locator('[name="request_id"]').inputValue(), payload.request_id);
    privateResponse(await owner.request.post(planUrl, {
      form: {...payload, csrf: "forged"}, maxRedirects: 0,
    }), 403);
    privateResponse(await anonymousPage.request.post(planUrl, {form: payload, maxRedirects: 0}), 401);
    await nativePost(page, form, "Gerar plano de hoje", planUrl);
    await page.waitForURL(url => url.pathname === "/pt-BR/study-plan" && url.searchParams.get("saved") === "true");
    const batchUrl = await batchHref(page);
    const planId = new URL(batchUrl).pathname.split("/")[3];
    const batchDocument = await context.request.get(batchUrl);
    privateResponse(batchDocument);
    assert.doesNotMatch(await batchDocument.text(), /catalog-data|\/bootstrap\.js|\/pkg\//,
      "planned reviews must not download the hydration runtime");
    await progress(page, 0);
    const activity = page.locator(".study-plan-activity");
    assert.equal(await activity.count(), 1, "the ten-minute plan reserves a single evidence-based activity");
    assert.match(await activity.locator(".study-plan-reason").textContent(), /abaixo da nota máxima/);
    const lesson = activity.locator("h3 a");
    const activityUrl = new URL(await lesson.getAttribute("href"), page.url()).href;
    assert.match(new URL(activityUrl).pathname, /^\/pt-BR\/lessons\/[a-f0-9-]{36}$/);
    privateResponse(await source.goto(activityUrl));
    assert.equal(await source.locator("h1").count(), 1);
    const evidenceLink = activity.getByRole("link", {name: "Ver resultado de origem", exact: true});
    assert.equal(await evidenceLink.count(), 1, "the recommendation must cite the learner's recorded result");
    const evidenceUrl = new URL(await evidenceLink.getAttribute("href"), page.url()).href;
    assert.match(new URL(evidenceUrl).pathname, /^\/(en-US|pt-BR)\/(assessments|labs)\/[a-f0-9-]{36}$/);
    privateResponse(await owner.request.get(evidenceUrl));
    assert.equal((await other.request.get(evidenceUrl)).status(), 404);
    // Today and the saved plan should point at the same unresolved result.
    // Opening the mock catalog must leave the guided card batch untouched.
    const today = new URL("/pt-BR", base);
    today.search = new URLSearchParams({minutes: "45", energy: "focused", focus: scope.split(":")[0]});
    privateResponse(await source.goto(today.href));
    const blocks = source.locator("#today-session .today-block");
    assert.equal(await blocks.first().getAttribute("data-kind"), "review");
    const recommendation = source.locator('.today-block[data-kind="lesson"] .today-block-body');
    assert.equal(new URL(await recommendation.locator("a").getAttribute("href"), base).href, activityUrl);
    assert.match(await recommendation.textContent(), /errou uma questão/);
    const timed = source.getByRole("link", {name: /^Simulado cronometrado/});
    assert.equal(await timed.count(), 1, await source.locator("#today-session").textContent());
    assert.match(await timed.textContent(), /10 min/);
    const catalog = new URL(await timed.getAttribute("href"), base);
    assert.equal(catalog.pathname, "/pt-BR/exams");
    assert.equal(catalog.searchParams.get("program"), "cks");
    privateResponse(await source.goto(catalog.href));
    assert.equal(await source.locator("#available-exams").count(), 1);
    today.searchParams.set("minutes", "10");
    privateResponse(await source.goto(today.href));
    assert.equal(await blocks.count(), 1);
    assert.equal(await blocks.first().getAttribute("data-kind"), "review");
    assert.equal(await timed.count(), 0, "a mock must leave time for due cards");
    const allocations = page.locator(".study-plan-allocation > div");
    const activityAllocation = allocations.filter({has: page.getByText("Atividade", {exact: true})});
    const reviewAllocation = allocations.filter({has: page.getByText("Revisão de cartões", {exact: true})});
    assert.equal(await activityAllocation.locator("strong").textContent(), "5 min");
    assert.equal(await reviewAllocation.locator("strong").textContent(), "4 min");
    assert.equal(await page.locator(".study-plan-day > header > strong").textContent(), "10 min");
    const replay = await owner.request.post(planUrl, {form: payload, maxRedirects: 0});
    privateResponse(replay, 303);
    assert.equal(new URL(replay.headers().location, planUrl).href, `${planUrl}?saved=true`);
    privateResponse(await page.reload());
    assert.equal(await batchHref(page), batchUrl);
    assert.equal(await form.locator('[name="scope"]').inputValue(), scope);
    assert.equal(await form.locator('[name="minutes"]').inputValue(), "10");
    assert.equal(await form.locator('[name="target_date"]').inputValue(), targetDate);
    assert.equal(Number(await form.locator('[name="revision"]').inputValue()), Number(payload.revision) + 1);
    privateResponse(await owner.request.post(planUrl, {
      form: {...payload, minutes: "15"}, maxRedirects: 0,
    }), 409);
    await staleForm.getByLabel("Minutos por dia", {exact: true}).fill("15");
    await nativePost(stale, staleForm, "Gerar plano de hoje", planUrl, 409);
    assert.equal(await staleForm.locator('[name="minutes"]').inputValue(), "15");
    privateResponse(await page.reload());
    assert.equal(await form.locator('[name="minutes"]').inputValue(), "10");
    assert.equal(await batchHref(page), batchUrl);
    await progress(page, 0);
    privateResponse(await anonymousPage.request.get(batchUrl), 401);
    privateResponse(await other.request.get(batchUrl), 404);
    const otherPlan = await other.request.get(planUrl);
    privateResponse(otherPlan);
    assert(!(await otherPlan.text()).includes(planId));

    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await page.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/study-plan.png`, fullPage: true});
    }
    const mobile = await context.newPage();
    try {
      await mobile.setViewportSize({width: 390, height: 844});
      privateResponse(await mobile.goto(planUrl));
      assert(await mobile.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
      assert.equal(await batchHref(mobile), batchUrl);
      if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
        await mobile.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/study-plan-mobile.png`, fullPage: true});
      }
    } finally {
      await mobile.close();
    }

    const later = await createCard(source, lessonPtBr,
      "Fora do plano âmbar: quando conferir a próxima revisão?",
      "Âmbar: seguir a data calculada a partir da revisão registrada.");
    assert(!cards.some(card => card.id === later.id));
    privateResponse(await owner.request.post(`${batchUrl}/${later.id}`, {form: {
      sequence: "1", rating: "3", csrf: await csrfFor(owner, `plan-review/${planId}/${later.id}/1`),
    }, maxRedirects: 0}), 404);
    privateResponse(await page.reload());
    assert.equal(await batchHref(page), batchUrl);
    await progress(page, 0);
    await page.getByRole("link", {name: "Revisar cartões do plano", exact: true}).click();
    const seen = new Set();
    for (let completed = 0; completed < cards.length; completed++) {
      assert.equal(new URL(page.url()).pathname, new URL(batchUrl).pathname);
      assert(!(await page.content()).includes(later.question), "a saved plan must exclude a card created later");
      const planned = page.locator(".planned-review-card");
      const heading = planned.locator("h2");
      await heading.waitFor();
      const question = await heading.textContent();
      const card = cards.find(card => card.question === question);
      assert(card && !seen.has(card.id), "the batch must review each originally assigned card once");
      await page.getByRole("heading", {name: card.question, exact: true}).waitFor();
      assert.equal(await page.getByText(card.answer, {exact: true}).isVisible(), false);
      if (card.visual) {
        const promptPath = `/pt-BR/reviews/${card.id}/image/prompt`;
        const answerPath = `/pt-BR/reviews/${card.id}/image/answer`;
        const hidden = await planned.innerHTML();
        assert(hidden.includes(promptPath));
        assert(!hidden.includes(card.answer), "the planned visual card must omit its textual answer before reveal");
        assert(!hidden.includes(answerPath), "the planned visual card must omit its answer image before reveal");
        assert.equal(await planned.locator('form:has([name="sequence"])').count(), 0,
          "an unrevealed planned visual card must not expose a grading form");
        await planned.getByRole("link", {name: "Revelar resposta", exact: true}).click();
        await page.waitForURL(url => url.pathname === new URL(batchUrl).pathname
          && url.searchParams.get("reveal") === card.id);
        assert.equal(await planned.locator(`img[src="${answerPath}"]`).count(), 1);
      } else {
        await planned.getByText("Revelar resposta", {exact: true}).click();
      }
      await page.getByText(card.answer, {exact: true}).waitFor();
      const review = planned.locator('form:has([name="sequence"])');
      const endpoint = new URL(await review.getAttribute("action"), page.url()).href;
      const cardId = new URL(endpoint).pathname.split("/").pop();
      assert.equal(cardId, card.id);
      seen.add(cardId);
      const recorded = {...await fields(review, ["sequence", "csrf"]), rating: "3"};
      assert.equal(recorded.sequence, "1");
      privateResponse(await other.request.post(endpoint, {form: {
        ...recorded, csrf: await csrfFor(other, `plan-review/${planId}/${cardId}/1`),
      }, maxRedirects: 0}), 404);
      privateResponse(await anonymousPage.request.post(endpoint, {form: recorded, maxRedirects: 0}), 401);
      await nativePost(page, review, "Bom", endpoint);
      privateResponse(await owner.request.post(endpoint, {form: recorded, maxRedirects: 0}), 303);
      privateResponse(await owner.request.post(endpoint, {
        form: {...recorded, rating: "1"}, maxRedirects: 0,
      }), 409);
      privateResponse(await stale.goto(planUrl));
      if (completed + 1 < cards.length) {
        assert.equal(await batchHref(stale), batchUrl);
      } else {
        await stale.locator(".study-plan-complete").waitFor();
      }
      await progress(stale, completed + 1);
      if (completed === 0) {
        await refreshRecommendation(context, stale, page, source, lessonPtBr, batchUrl, evidenceUrl);
      }
    }
    assert.equal(seen.size, 2);
    await page.locator(".planned-reviews-finished").getByText("Revisões do plano concluídas", {exact: true}).waitFor();
    assert.equal(await page.locator('.planned-review-card form').count(), 0);
    privateResponse(await page.reload());
    await page.getByText("Revisões do plano concluídas", {exact: true}).waitFor();
    privateResponse(await owner.request.post(planUrl, {form: payload, maxRedirects: 0}), 303);
    privateResponse(await stale.reload());
    await stale.locator(".study-plan-complete").waitFor();
    await progress(stale, 2);
    privateResponse(await page.goto(batchUrl));
    await page.getByText("Revisões do plano concluídas", {exact: true}).waitFor();

    privateResponse(await page.goto(queueUrl));
    await page.getByRole("heading", {name: later.question, exact: true}).waitFor();
    await page.getByText("Revelar resposta", {exact: true}).click();
    await page.getByText(later.answer, {exact: true}).waitFor();
    const globalReview = page.locator(`form[action="/pt-BR/reviews/${later.id}"]`);
    assert.equal(await globalReview.locator('[name="sequence"]').inputValue(), "1");
    await nativePost(page, globalReview, "Bom", `${queueUrl}/${later.id}`);
    await page.getByText("Nenhum cartão pendente.", {exact: true}).waitFor();
    privateResponse(await page.goto(historyUrl));
    assert.equal(await page.locator("tbody tr").count(), earlierReviews + 3);
    for (const card of [...cards, later]) {
      const row = page.getByRole("row").filter({hasText: card.question});
      assert.equal(await row.count(), 1);
      await row.getByRole("cell", {name: "Bom", exact: true}).waitFor();
      await row.getByRole("cell", {name: "Primeira revisão", exact: true}).waitFor();
    }
    await completeActivity(owner, other, anonymousPage, page, stale, planUrl, planId);
    console.log("Persisted study plan, recommendation refresh on GET, fixed FSRS batch, later global-card isolation and activity completion passed without JavaScript.");
  } finally {
    await context.close();
  }
}
