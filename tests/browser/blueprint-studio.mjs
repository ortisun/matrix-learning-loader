import assert from "node:assert/strict";
import {randomUUID} from "node:crypto";
import {fixtureSql} from "./examination.mjs";

const PROGRAM_NAME = "Certified Kubernetes Security Specialist";
const CURRICULUM = "1.37";
const LANGUAGE = "pt-BR";
const ACCESS_PROFILE = "strict-theory-closed-book/1";
const OBJECTIVE_MINIMUM = "66.67";

function privateResponse(response, status = 200) {
  assert(response, "the browser navigation must return an HTTP response");
  assert.equal(response.status(), status);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
}

function actionUrl(form, fallback) {
  return form.getAttribute("action").then(action => new URL(action || fallback, fallback).href);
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
  const values = {};
  for (const name of names) {
    const control = form.locator(`[name="${name}"]`);
    assert.equal(await control.count(), 1, `expected one ${name} field`);
    values[name] = await control.inputValue();
  }
  return values;
}

async function draftFields(form) {
  const values = await fields(form, [
    "curriculum", "language", "title", "duration_seconds", "access_profile",
    "objective_minimum", "request", "csrf",
  ]);
  const positions = form.locator('[name^="p."]');
  for (let index = 0; index < await positions.count(); index++) {
    const position = positions.nth(index);
    values[await position.getAttribute("name")] = await position.inputValue();
  }
  return values;
}

async function nativePost(page, form) {
  const endpoint = await actionUrl(form, page.url());
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST"
      && new URL(candidate.url()).pathname === new URL(endpoint).pathname),
    form.locator('button, input[type="submit"]').first().click(),
  ]);
  privateResponse(response, 303);
  await page.waitForLoadState("domcontentloaded");
  return response;
}

function approvedFixtures() {
  const raw = fixtureSql(`
    SELECT coalesce(jsonb_agg(jsonb_build_object(
      'uuid',version.item_uuid::text,
      'item',version.item_id,
      'stem',version.stem,
      'correct_feedback',answer.correct_feedback,
      'incorrect_feedback',answer.incorrect_feedback
    ) ORDER BY version.item_id),'[]'::jsonb)::text
    FROM assessment.item_version version
    JOIN assessment.approval approval
      USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
    JOIN assessment.item_key answer
      USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
    WHERE version.program_id='cks' AND version.curriculum_version='${CURRICULUM}'
      AND version.locale='${LANGUAGE}' AND version.revision=1
      AND version.item_id IN ('qa-timed-exam-1','qa-timed-exam-2');
  `);
  const fixtures = JSON.parse(raw);
  assert.deepEqual(fixtures.map(fixture => fixture.item), ["qa-timed-exam-1", "qa-timed-exam-2"]);
  for (const fixture of fixtures) assert.match(fixture.uuid, /^[0-9a-f-]{36}$/);
  return fixtures;
}

function noGradingKeys(html, fixtures) {
  assert.doesNotMatch(html, /correct_option_id|correct_feedback|incorrect_feedback|assessment\.item_key/);
  for (const fixture of fixtures) {
    assert(!html.includes(fixture.correct_feedback), "correct feedback leaked before finalization");
    assert(!html.includes(fixture.incorrect_feedback), "incorrect feedback leaked before finalization");
  }
}

async function noOverflow(page, label) {
  assert(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth + 1),
    `${label} must fit the mobile viewport`);
}

export async function verifyBlueprintStudio(administrator, learner, anonymousPage, base) {
  const browser = administrator.browser();
  assert(browser, "blueprint studio verification needs the running Chromium browser");
  const adminContext = await browser.newContext({
    javaScriptEnabled: false,
    viewport: {width: 1280, height: 900},
  });
  const learnerContext = await browser.newContext({
    javaScriptEnabled: false,
    viewport: {width: 1280, height: 900},
  });
  let cleanupAttempt;
  try {
    await adminContext.addCookies(await administrator.cookies());
    await learnerContext.addCookies(await learner.cookies());
    const admin = await adminContext.newPage();
    const student = await learnerContext.newPage();
    const fixtures = approvedFixtures();
    const [first, second] = fixtures;
    const programsUrl = new URL("/pt-BR/admin/programs", base).href;
    const examsUrl = new URL("/pt-BR/exams", base).href;

    privateResponse(await admin.goto(programsUrl));
    const programUrl = new URL(await admin.getByRole("link", {
      name: PROGRAM_NAME, exact: true,
    }).getAttribute("href"), base).href;
    const program = new URL(programUrl).pathname.split("/").pop();
    const studioUrl = `${programUrl}/exams`;
    privateResponse(await admin.goto(programUrl));
    const [studioResponse] = await Promise.all([
      admin.waitForResponse(response => response.url() === studioUrl && response.request().method() === "GET"),
      admin.locator(`a[href="/${LANGUAGE}/admin/programs/${program}/exams"]`).click(),
    ]);
    privateResponse(studioResponse);
    assert.equal(admin.url(), studioUrl);
    const studio = admin.locator("#blueprint-studio");
    await studio.waitFor();
    let html = await admin.content();
    assert.doesNotMatch(html, /catalog-data|\/bootstrap\.js/);
    noGradingKeys(html, fixtures);

    for (const [request, status] of [
      [anonymousPage.request.get(studioUrl), 401],
      [learner.request.get(studioUrl), 403],
    ]) privateResponse(await request, status);

    const builder = studio.locator('form[method="get"]');
    await setControl(builder, "curriculum", CURRICULUM);
    await setControl(builder, "language", LANGUAGE);
    const [newPageResponse] = await Promise.all([
      admin.waitForResponse(response => response.request().method() === "GET"
        && new URL(response.url()).pathname === `/${LANGUAGE}/admin/programs/${program}/exams/new`),
      builder.locator('button, input[type="submit"]').first().click(),
    ]);
    privateResponse(newPageResponse);
    assert.equal(new URL(admin.url()).pathname, `/${LANGUAGE}/admin/programs/${program}/exams/new`);
    assert.equal(new URL(admin.url()).search, `?curriculum=${CURRICULUM}&language=${LANGUAGE}`);
    const newUrl = admin.url();
    const draft = admin.locator("#blueprint-draft");
    await draft.waitFor();
    html = await admin.content();
    assert.doesNotMatch(html, /catalog-data|\/bootstrap\.js/);
    noGradingKeys(html, fixtures);
    privateResponse(await anonymousPage.request.get(newUrl), 401);
    privateResponse(await learner.request.get(newUrl), 403);

    const create = draft.locator("form");
    assert.equal(await create.locator('[name="curriculum"]').inputValue(), CURRICULUM);
    assert.equal(await create.locator('[name="language"]').inputValue(), LANGUAGE);
    assert.equal(await create.getByLabel("Idioma", { exact: true }).inputValue(), "Português (pt-BR)");
    assert.equal(await create.getByLabel("Idioma", { exact: true }).isEditable(), false);
    assert.equal(await create.getByLabel("Nota mínima da prova (%)").getAttribute("name"), "objective_minimum");
    const request = await create.locator('[name="request"]').inputValue();
    assert.match(request, /^[0-9a-f-]{36}$/);
    const title = `Simulado estrito do estúdio ${request.slice(0, 8)}`;
    await setControl(create, "title", title);
    await setControl(create, "duration_seconds", "900");
    await setControl(create, "access_profile", ACCESS_PROFILE);
    await setControl(create, "objective_minimum", OBJECTIVE_MINIMUM);
    await setControl(create, `p.${second.uuid}`, "1");
    await setControl(create, `p.${first.uuid}`, "2");
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await admin.screenshot({
        path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/blueprint-composition.png`,
        fullPage: true,
      });
    }
    const createValues = await draftFields(create);
    const createEndpoint = await actionUrl(create, newUrl);
    const missingCreateCsrf = {...createValues};
    delete missingCreateCsrf.csrf;
    privateResponse(await administrator.request.post(createEndpoint, {
      form: missingCreateCsrf, maxRedirects: 0,
    }), 403);
    privateResponse(await learner.request.post(createEndpoint, {
      form: createValues, maxRedirects: 0,
    }), 403);

    await nativePost(admin, create);
    await admin.waitForURL(url => new RegExp(`/${LANGUAGE}/admin/programs/${program}/exams/[0-9a-f-]{36}$`)
      .test(url.pathname));
    const detailUrl = new URL(admin.url());
    detailUrl.search = "";
    const blueprint = detailUrl.pathname.split("/").pop();
    assert.equal(blueprint, request, "the request UUID is the authoritative blueprint identity");
    const detail = admin.locator("#blueprint-detail");
    await detail.waitFor();
    html = await admin.content();
    assert.doesNotMatch(html, /catalog-data|\/bootstrap\.js/);
    noGradingKeys(html, fixtures);
    assert(html.indexOf(second.stem) < html.indexOf(first.stem),
      "the detail must retain the selected reverse recipe order");
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await admin.screenshot({
        path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/blueprint-review.png`,
        fullPage: true,
      });
    }
    assert.equal(fixtureSql(`SELECT objective_minimum_bps::text||'|'||(
      SELECT string_agg(item_uuid::text,',' ORDER BY ordinal)
      FROM examination.blueprint_item WHERE blueprint_id='${blueprint}'::uuid
    ) FROM examination.blueprint WHERE id='${blueprint}'::uuid`),
    `6667|${second.uuid},${first.uuid}`);
    for (const [context, status] of [[anonymousPage, 401], [learner, 403]]) {
      privateResponse(await context.request.get(detailUrl.href), status);
    }

    privateResponse(await administrator.request.post(createEndpoint, {
      form: createValues, maxRedirects: 0,
    }), 303);
    privateResponse(await administrator.request.post(createEndpoint, {
      form: {...createValues, title: `${title} alterado`}, maxRedirects: 0,
    }), 409);

    privateResponse(await student.goto(examsUrl));
    html = await student.content();
    noGradingKeys(html, fixtures);
    assert(!html.includes(title), "an unavailable draft must not appear in the learner list");

    let availability = detail.locator("#blueprint-availability");
    await availability.waitFor();
    await setControl(availability, "rationale", "Questões e ordem conferidas para publicação.");
    const publish = await fields(availability, ["request", "csrf", "version", "available", "rationale"]);
    assert.equal(publish.version, "0");
    assert.equal(publish.available, "true");
    const availabilityEndpoint = await actionUrl(availability, detailUrl.href);
    const missingAvailabilityCsrf = {...publish};
    delete missingAvailabilityCsrf.csrf;
    privateResponse(await administrator.request.post(availabilityEndpoint, {
      form: missingAvailabilityCsrf, maxRedirects: 0,
    }), 422);
    privateResponse(await administrator.request.post(availabilityEndpoint, {
      form: {...publish, csrf: "forged"}, maxRedirects: 0,
    }), 403);
    privateResponse(await learner.request.post(availabilityEndpoint, {
      form: publish, maxRedirects: 0,
    }), 403);
    const staleTab = await adminContext.newPage();
    let stalePublish;
    try {
      privateResponse(await staleTab.goto(detailUrl.href));
      const staleForm = staleTab.locator("#blueprint-availability");
      await setControl(staleForm, "rationale", "Uma publicação de uma página desatualizada.");
      stalePublish = await fields(staleForm, ["request", "csrf", "version", "available", "rationale"]);
      assert.notEqual(stalePublish.request, publish.request);
    } finally {
      await staleTab.close();
    }
    await nativePost(admin, availability);
    assert.equal(new URL(admin.url()).pathname, detailUrl.pathname);
    privateResponse(await administrator.request.post(availabilityEndpoint, {
      form: publish, maxRedirects: 0,
    }), 303);
    privateResponse(await administrator.request.post(availabilityEndpoint, {
      form: {...publish, rationale: "Uma repetição alterada deve conflitar."}, maxRedirects: 0,
    }), 409);
    privateResponse(await administrator.request.post(availabilityEndpoint, {
      form: {...publish, request: randomUUID(), available: "false"}, maxRedirects: 0,
    }), 403);
    privateResponse(await administrator.request.post(availabilityEndpoint, {
      form: stalePublish, maxRedirects: 0,
    }), 409);

    privateResponse(await student.goto(examsUrl));
    html = await student.content();
    noGradingKeys(html, fixtures);
    assert(html.includes(title));
    const start = student.locator(`form:has(input[name="blueprint"][value="${blueprint}"])`);
    assert.equal(await start.count(), 1);
    await nativePost(student, start);
    await student.waitForURL(url => /^\/pt-BR\/exams\/[0-9a-f-]{36}$/.test(url.pathname));
    const attemptUrl = new URL(student.url());
    attemptUrl.search = "";
    const initialFinish = student.locator('form[action$="/submit"]');
    cleanupAttempt = {
      endpoint: await actionUrl(initialFinish, attemptUrl.href),
      csrf: await initialFinish.locator('[name="csrf"]').inputValue(),
    };
    html = await student.content();
    noGradingKeys(html, fixtures);
    assert(html.includes(second.stem), "recipe position 1 must open the second fixture question");
    await student.locator('a[href$="?question=2"]').click();
    html = await student.content();
    noGradingKeys(html, fixtures);
    assert(html.includes(first.stem), "recipe position 2 must open the first fixture question");

    privateResponse(await admin.goto(detailUrl.href));
    availability = admin.locator("#blueprint-availability");
    await availability.waitFor();
    await setControl(availability, "rationale", "Retirada após iniciar a tentativa de retomada.");
    const withdraw = await fields(availability, ["request", "csrf", "version", "available", "rationale"]);
    assert.equal(withdraw.version, "1");
    assert.equal(withdraw.available, "false");
    await nativePost(admin, availability);
    privateResponse(await administrator.request.post(availabilityEndpoint, {
      form: withdraw, maxRedirects: 0,
    }), 303);
    privateResponse(await administrator.request.post(availabilityEndpoint, {
      form: publish, maxRedirects: 0,
    }), 303);
    assert.equal(fixtureSql(`SELECT available::text||'|'||visibility_version::text
      FROM examination.blueprint WHERE id='${blueprint}'::uuid`), "false|2",
    "replaying publication after withdrawal must not make the blueprint available again");

    privateResponse(await student.goto(examsUrl));
    assert((await student.content()).includes(title), "an owner must retain the withdrawn attempt in the list");
    const resume = student.locator(`a[href^="${attemptUrl.pathname}?"]`);
    assert.equal(await resume.count(), 1);
    await resume.click();
    assert.equal(new URL(student.url()).pathname, attemptUrl.pathname);
    privateResponse(await student.reload());
    assert((await student.content()).includes(second.stem));

    const finish = student.locator('form[action$="/submit"]');
    assert.equal(await finish.count(), 1);
    await nativePost(student, finish);
    cleanupAttempt = undefined;
    assert.equal(new URL(student.url()).pathname, attemptUrl.pathname);
    privateResponse(await student.reload());
    privateResponse(await student.goto(examsUrl));

    privateResponse(await admin.goto(studioUrl));
    await admin.locator('a[lang="en-US"]').click();
    assert.equal(new URL(admin.url()).pathname, `/en-US/admin/programs/${program}/exams`);
    assert.equal(await admin.locator("html").getAttribute("lang"), "en-US");
    await admin.locator("#blueprint-studio").waitFor();

    await admin.setViewportSize({width: 390, height: 844});
    await noOverflow(admin, "blueprint studio index");
    const mobileNew = new URL(`/pt-BR/admin/programs/${program}/exams/new`, base);
    mobileNew.searchParams.set("curriculum", CURRICULUM);
    mobileNew.searchParams.set("language", LANGUAGE);
    privateResponse(await admin.goto(mobileNew.href));
    await admin.locator("#blueprint-draft").waitFor();
    await noOverflow(admin, "blueprint draft");
    privateResponse(await admin.goto(detailUrl.href));
    await admin.locator("#blueprint-detail").waitFor();
    await noOverflow(admin, "blueprint detail");
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await admin.screenshot({
        path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/blueprint-studio-mobile.png`,
        fullPage: true,
      });
    }

    console.log("No-script blueprint authoring, ordered release, withdrawal, strict resume and responsive locale switching passed.");
  } finally {
    if (cleanupAttempt) {
      try {
        const response = await learnerContext.request.post(cleanupAttempt.endpoint, {
          form: {csrf: cleanupAttempt.csrf}, maxRedirects: 0,
        });
        if (response.status() !== 303) {
          console.error(`blueprint studio cleanup returned HTTP ${response.status()}`);
        }
      } catch (error) {
        console.error(`blueprint studio cleanup failed: ${error.message}`);
      }
    }
    await Promise.all([adminContext.close(), learnerContext.close()]);
  }
}
