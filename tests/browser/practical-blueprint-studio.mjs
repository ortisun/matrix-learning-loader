import assert from "node:assert/strict";
import {createHash} from "node:crypto";

const PROGRAM_NAME = "Certified Kubernetes Security Specialist";
const CURRICULUM = "1.37";
const LANGUAGE = "pt-BR";
const PRIVATE_SCENARIO_STRINGS = [
  "/input/candidate-b", "reference.sha256", "reference_from", "matching_bytes",
  "recorded_digest", "release metadata v2",
];

function privateResponse(response, status = 200) {
  assert(response, "the browser navigation must return an HTTP response");
  assert.equal(response.status(), status);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
}

function noPrivateScenarioMaterial(html) {
  for (const value of PRIVATE_SCENARIO_STRINGS) {
    assert(!html.includes(value), `private scenario material leaked: ${value}`);
  }
  assert.doesNotMatch(html, /"(?:files|criteria|instructions|reference_from)"\s*:/);
}

async function setControl(form, name, value) {
  const control = form.locator(`[name="${name}"]`);
  assert.equal(await control.count(), 1, `expected one ${name} control`);
  if (await control.evaluate(element => element.tagName === "SELECT")) {
    await control.selectOption(value);
  } else {
    await control.fill(value);
  }
}

async function fields(form, names) {
  return Object.fromEntries(await Promise.all(names.map(async name => {
    const control = form.locator(`[name="${name}"]`);
    assert.equal(await control.count(), 1, `expected one ${name} field`);
    return [name, await control.inputValue()];
  })));
}

async function actionUrl(form, fallback) {
  return new URL(await form.getAttribute("action") || fallback, fallback).href;
}

async function nativePost(page, form, expected = 303) {
  const endpoint = await actionUrl(form, page.url());
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST"
      && new URL(candidate.url()).pathname === new URL(endpoint).pathname),
    form.locator('button, input[type="submit"]').first().click(),
  ]);
  privateResponse(response, expected);
  await page.waitForLoadState("domcontentloaded");
  return response;
}

async function formKey(context, scope) {
  const session = (await context.cookies()).find(cookie => cookie.name === "__Host-matrix");
  assert.match(session?.value ?? "", /^[0-9a-f]{64}$/);
  return createHash("sha256").update(`matrix.note.form.v1:${session.value}${scope}`).digest("hex");
}

async function noOverflow(page, label) {
  assert(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth + 1),
    `${label} must fit the mobile viewport`);
}

export async function verifyPracticalBlueprintStudio(
  adminContext, learnerContext, foreignContext, base,
) {
  const browser = adminContext.browser();
  assert(browser, "practical blueprint studio verification needs the running Chromium browser");
  const noJsAdmin = await browser.newContext({
    javaScriptEnabled: false,
    viewport: {width: 1280, height: 900},
  });
  await noJsAdmin.addCookies(await adminContext.cookies());
  const admin = await noJsAdmin.newPage();
  const learner = await learnerContext.newPage();
  try {
    const programsUrl = new URL(`/${LANGUAGE}/admin/programs`, base).href;
    privateResponse(await admin.goto(programsUrl));
    const programUrl = new URL(await admin.getByRole("link", {
      name: PROGRAM_NAME, exact: true,
    }).getAttribute("href"), base).href;
    const program = new URL(programUrl).pathname.split("/").pop();
    assert.match(program, /^[0-9a-f-]{36}$/);
    const studioUrl = `${programUrl}/practical-exams`;
    privateResponse(await admin.goto(studioUrl));
    const studio = admin.locator("#practical-blueprint-studio");
    await studio.waitFor();
    let html = await admin.content();
    assert.doesNotMatch(html, /catalog-data|\/bootstrap\.js/);
    noPrivateScenarioMaterial(html);
    privateResponse(await learnerContext.request.get(studioUrl), 403);
    privateResponse(await foreignContext.request.get(studioUrl), 403);

    const builder = studio.locator('form[method="get"]');
    await setControl(builder, "curriculum", CURRICULUM);
    await setControl(builder, "language", LANGUAGE);
    const newPath = `/${LANGUAGE}/admin/programs/${program}/practical-exams/new`;
    const [newResponse] = await Promise.all([
      admin.waitForResponse(response => response.request().method() === "GET"
        && new URL(response.url()).pathname === newPath),
      builder.locator('button, input[type="submit"]').first().click(),
    ]);
    privateResponse(newResponse);
    assert.equal(new URL(admin.url()).pathname, newPath);
    const newUrl = admin.url();
    const draft = admin.locator("#practical-blueprint-draft");
    await draft.waitFor();
    html = await admin.content();
    assert.doesNotMatch(html, /catalog-data|\/bootstrap\.js/);
    noPrivateScenarioMaterial(html);
    privateResponse(await learnerContext.request.get(newUrl), 403);
    privateResponse(await foreignContext.request.get(newUrl), 403);

    const create = draft.locator('form[method="post"]');
    assert.equal(await create.locator('[name="curriculum"]').inputValue(), CURRICULUM);
    assert.equal(await create.locator('[name="language"]').inputValue(), LANGUAGE);
    const fixtureChoice = draft.locator(".practical-choice")
      .filter({hasText: "Synthetic reading fixture"})
      .filter({hasText: "Synthetic practical assessment"});
    assert.equal(await fixtureChoice.count(), 1,
      "the exact qa-reader/qa-integrity candidate must be unique");
    const task = fixtureChoice.locator('input[type="radio"][name="task"]');
    assert.equal(await task.count(), 1);
    const taskValue = await task.inputValue();
    assert.match(taskValue, /^[0-9a-f-]{36}\/[0-9a-f-]{36}\/[0-9a-f]{64}$/);
    await task.check();
    await draft.getByText("Synthetic practical assessment", {exact: true}).waitFor();
    assert.match(await fixtureChoice.innerText(), /Synthetic reading fixture/);
    assert.match(await draft.innerText(), /cluster-hardening-1/);
    const request = await create.locator('[name="request"]').inputValue();
    assert.match(request, /^[0-9a-f-]{36}$/);
    const title = `Prova prática do estúdio ${request.slice(0, 8)}`;
    await setControl(create, "title", title);
    await setControl(create, "duration_seconds", "60");
    assert.equal(await create.locator('[name="access_profile"]').inputValue(), "timed-practice/1",
      "new practical drafts default to timed practice");
    await setControl(create, "access_profile", "timed-practice/1");
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await admin.screenshot({
        path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/practical-blueprint-compose.png`,
        fullPage: true,
      });
    }
    const createValues = await fields(create, [
      "curriculum", "language", "title", "duration_seconds", "access_profile", "request", "csrf",
    ]);
    createValues.task = taskValue;
    const createEndpoint = await actionUrl(create, newUrl);
    privateResponse(await adminContext.request.post(createEndpoint, {
      form: {...createValues, csrf: "forged"}, maxRedirects: 0,
    }), 403);
    privateResponse(await learnerContext.request.post(createEndpoint, {
      form: createValues, maxRedirects: 0,
    }), 403);
    privateResponse(await foreignContext.request.post(createEndpoint, {
      form: createValues, maxRedirects: 0,
    }), 403);

    await nativePost(admin, create);
    await admin.waitForURL(url => new RegExp(
      `/${LANGUAGE}/admin/programs/${program}/practical-exams/[0-9a-f-]{36}$`,
    ).test(url.pathname));
    const detailUrl = new URL(admin.url());
    detailUrl.search = "";
    const blueprint = detailUrl.pathname.split("/").pop();
    assert.equal(blueprint, request, "the request UUID must be the blueprint identity");
    const detail = admin.locator("#practical-blueprint-detail");
    await detail.waitFor();
    html = await admin.content();
    assert.doesNotMatch(html, /catalog-data|\/bootstrap\.js/);
    noPrivateScenarioMaterial(html);
    assert(html.includes(title));
    assert.match(await detail.innerText(), /Perfil de acesso\s+Prática cronometrada/i);
    privateResponse(await learnerContext.request.get(detailUrl.href), 403);
    privateResponse(await foreignContext.request.get(detailUrl.href), 403);
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await admin.screenshot({
        path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/practical-blueprint-detail.png`,
        fullPage: true,
      });
    }

    privateResponse(await adminContext.request.post(createEndpoint, {
      form: createValues, maxRedirects: 0,
    }), 303);
    privateResponse(await adminContext.request.post(createEndpoint, {
      form: {...createValues, title: `${title} alterada`}, maxRedirects: 0,
    }), 409);
    privateResponse(await adminContext.request.post(createEndpoint, {
      form: {...createValues, access_profile: "strict-theory-closed-book/1"}, maxRedirects: 0,
    }), 422);

    const examsUrl = new URL(`/${LANGUAGE}/exams`, base).href;
    privateResponse(await learner.goto(examsUrl));
    assert(!(await learner.content()).includes(title), "an unavailable draft must remain private");

    const stalePage = await noJsAdmin.newPage();
    privateResponse(await stalePage.goto(detailUrl.href));
    const staleAvailability = stalePage.locator("form#practical-blueprint-availability");
    await staleAvailability.waitFor();
    await setControl(staleAvailability, "rationale", "Decisão concorrente desatualizada.");
    const staleValues = await fields(staleAvailability, [
      "request", "csrf", "version", "available", "rationale",
    ]);

    let availability = detail.locator("form#practical-blueprint-availability");
    await setControl(availability, "rationale", "Edição, cenário e prazo conferidos para publicação.");
    const publish = await fields(availability, [
      "request", "csrf", "version", "available", "rationale",
    ]);
    assert.equal(publish.version, "0");
    assert.equal(publish.available, "true");
    const availabilityEndpoint = await actionUrl(availability, detailUrl.href);
    await nativePost(admin, availability);
    await admin.locator("#practical-blueprint-detail").waitFor();
    privateResponse(await adminContext.request.post(availabilityEndpoint, {
      form: publish, maxRedirects: 0,
    }), 303);
    privateResponse(await adminContext.request.post(availabilityEndpoint, {
      form: staleValues, maxRedirects: 0,
    }), 409);

    privateResponse(await learner.goto(examsUrl));
    const start = learner.locator(
      `#practical-blueprints form:has(input[name="blueprint"][value="${blueprint}"])`,
    );
    await start.waitFor();
    const startEndpoint = await actionUrl(start, examsUrl);
    await nativePost(learner, start);
    await learner.waitForURL(url => /^\/pt-BR\/exams\/practical\/[0-9a-f-]{36}$/.test(url.pathname));
    const attemptUrl = new URL(learner.url());
    const attempt = attemptUrl.pathname.split("/").pop();
    assert.match(attempt, /^[0-9a-f-]{36}$/);
    assert.equal(await learner.locator('#practical-exam[data-practical-state="queued"]').count(), 1);

    privateResponse(await admin.goto(detailUrl.href));
    availability = admin.locator("form#practical-blueprint-availability");
    await setControl(availability, "rationale", "Retirada após verificar a retomada do proprietário.");
    const withdraw = await fields(availability, [
      "request", "csrf", "version", "available", "rationale",
    ]);
    assert.equal(withdraw.version, "1");
    assert.equal(withdraw.available, "false");
    await nativePost(admin, availability);
    privateResponse(await adminContext.request.post(availabilityEndpoint, {
      form: withdraw, maxRedirects: 0,
    }), 303);
    privateResponse(await adminContext.request.post(availabilityEndpoint, {
      form: publish, maxRedirects: 0,
    }), 303);

    privateResponse(await learner.goto(examsUrl));
    const resume = learner.locator(`#practical-blueprints a[href$="/${attempt}"]`);
    await resume.waitFor();
    const foreignListing = await foreignContext.request.get(examsUrl);
    privateResponse(foreignListing);
    assert(!(await foreignListing.text()).includes(title),
      "withdrawal must hide the blueprint from a fresh learner");
    const foreignStartCsrf = await formKey(foreignContext,
      `practical-exam-start/${blueprint}`);
    privateResponse(await foreignContext.request.post(startEndpoint, {
      form: {blueprint, csrf: foreignStartCsrf}, maxRedirects: 0,
    }), 404);
    await resume.click();
    assert.equal(new URL(learner.url()).pathname, attemptUrl.pathname);
    privateResponse(await learner.reload());
    assert.equal(await learner.locator('#practical-exam[data-practical-state="queued"]').count(), 1);

    privateResponse(await admin.goto(studioUrl));
    const englishUrl = new URL(studioUrl);
    englishUrl.pathname = englishUrl.pathname.replace(`/${LANGUAGE}/`, "/en-US/");
    privateResponse(await admin.goto(englishUrl.href));
    assert.equal(await admin.locator("html").getAttribute("lang"), "en-US");
    await admin.locator("#practical-blueprint-studio").waitFor();

    await admin.setViewportSize({width: 390, height: 844});
    await noOverflow(admin, "practical blueprint studio");
    privateResponse(await admin.goto(detailUrl.href));
    await admin.locator("#practical-blueprint-detail").waitFor();
    await noOverflow(admin, "practical blueprint detail");
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await admin.screenshot({
        path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/practical-blueprint-studio-mobile.png`,
        fullPage: true,
      });
    }
    await stalePage.close();
    console.log("No-script practical blueprint pinning, CAS release, withdrawal and owned resume passed.");
  } finally {
    await learner.close();
    await noJsAdmin.close();
  }
}
