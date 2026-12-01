import assert from "node:assert/strict";

export const lessonExample = `comparação:\n  menor: 2\n  maior: 3\n  anotação: <i data-lesson-example-probe>${"a".repeat(100)}</i>`;

function privateResponse(response, expectedStatus = 200) {
  assert.equal(response.status(), expectedStatus);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
}

function withoutQuery(address) {
  const url = new URL(address);
  url.search = "";
  url.hash = "";
  return url.href;
}

async function fillLesson(page, draft) {
  assert.equal(await page.locator('[name="curriculum"]').inputValue(), draft.curriculum);
  assert.equal(await page.locator('[name="revision"]').inputValue(), draft.revision);
  for (const name of ["objective", "language"]) {
    await page.locator(`select[name="${name}"]`).selectOption(draft[name]);
  }
  for (const name of ["lesson_id", "title", "body", "sources"]) {
    await page.locator(`[name="${name}"]`).fill(draft[name]);
  }
}

async function saveLesson(page, formUrl, draft) {
  privateResponse(await page.goto(formUrl));
  await fillLesson(page, draft);
  const csrf = await page.locator('input[name="csrf"]').inputValue();
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST"
      && new URL(response.url()).pathname === new URL(formUrl).pathname),
    page.getByRole("button", {name: "Salvar rascunho", exact: true}).click(),
  ]);
  privateResponse(response, 303);
  await page.waitForURL(url => /\/lessons\/[0-9a-f-]{36}$/.test(url.pathname));
  return {url: withoutQuery(page.url()), csrf};
}

async function verifyEdition(page, url, draft) {
  const response = await page.goto(url);
  privateResponse(response);
  const html = await response.text();
  assert.doesNotMatch(html, /catalog-data|\/bootstrap\.js/);
  await page.getByRole("heading", {name: draft.title, exact: true}).waitFor();
  const paragraphs = draft.body.split("\n\n");
  if (draft.example) {
    paragraphs.pop();
    assert.equal(await page.locator(".authoring-copy pre > code").textContent(), lessonExample);
    assert.equal(await page.locator("[data-lesson-example-probe]").count(), 0);
  }
  assert.deepEqual(await page.locator(".authoring-copy > p").allTextContents(), paragraphs);
  assert.equal(await page.locator("[data-authoring-probe]").count(), 0);
  for (const source of draft.sources.split("\n")) {
    assert.equal(await page.getByRole("link", {name: source, exact: true}).getAttribute("href"), source);
  }
}

export async function verifyAuthoring(administrator, learner, anonymousPage, base) {
  const browser = administrator.browser();
  assert(browser, "authoring verification needs the running browser");
  const context = await browser.newContext({javaScriptEnabled: false});
  try {
    await context.addCookies(await administrator.cookies());
    const page = await context.newPage();
    const indexUrl = new URL("/pt-BR/admin/programs", base).href;
    privateResponse(await page.goto(indexUrl));
    const course = page.getByRole("link", {name: "Fundamentos de Álgebra", exact: true});
    const otherCourse = page.getByRole("link", {name: "Introdução a Redes", exact: true});
    const programUrl = new URL(await course.getAttribute("href"), base).href;
    const otherProgramUrl = new URL(await otherCourse.getAttribute("href"), base).href;
    assert.match(new URL(programUrl).pathname, /^\/pt-BR\/admin\/programs\/[0-9a-f-]{36}$/);
    assert.notEqual(otherProgramUrl, programUrl);
    await course.click();
    assert.equal(withoutQuery(page.url()), programUrl);

    const curriculumUrl = programUrl + "/curricula/new";
    for (const url of [programUrl, curriculumUrl]) {
      privateResponse(await anonymousPage.request.get(url), 401);
      privateResponse(await learner.request.get(url), 403);
    }
    await page.locator('a[href$="/curricula/new"]').click();
    assert.equal(page.url(), curriculumUrl);
    assert.doesNotMatch(await page.content(), /catalog-data|\/bootstrap\.js/);
    await page.locator('[name="version"]').fill("browser-1");
    await page.locator('[name="domain_0"]').fill("algebra");
    await page.locator('[name="objective_0"]').fill("compare-values");
    await page.locator('[name="competency_0"]').fill("Comparar valores e justificar a relação entre eles.");
    await page.getByRole("button", {name: "Adicionar objetivo", exact: true}).click();
    await page.locator('[name="objective_1"]').waitFor();
    assert.equal(await page.locator('[name="version"]').inputValue(), "browser-1");
    assert.equal(await page.locator('[name="objective_0"]').inputValue(), "compare-values");
    assert.equal(await page.locator('[name="rows"]').inputValue(), "2");
    await page.locator('[name="domain_1"]').fill("algebra");
    await page.locator('[name="objective_1"]').fill("explain-equality");
    await page.locator('[name="competency_1"]').fill("Explicar a igualdade usando um exemplo original.");
    const curriculumCsrf = await page.locator('input[name="csrf"]').inputValue();
    const [curriculumSaved] = await Promise.all([
      page.waitForResponse(response => response.request().method() === "POST"
        && new URL(response.url()).pathname === new URL(curriculumUrl).pathname),
      page.getByRole("button", {name: "Salvar currículo", exact: true}).click(),
    ]);
    privateResponse(curriculumSaved, 303);
    await page.waitForURL(url => url.pathname === new URL(programUrl).pathname);
    privateResponse(await page.reload());
    const send = (url, form) => administrator.request.post(url, {form, maxRedirects: 0});
    const curriculumDraft = {
      version: "browser-1", rows: "2", action: "save", csrf: curriculumCsrf,
      domain_0: "algebra", objective_0: "compare-values",
      competency_0: "Comparar valores e justificar a relação entre eles.",
      domain_1: "algebra", objective_1: "explain-equality",
      competency_1: "Explicar a igualdade usando um exemplo original."
    };
    privateResponse(await send(curriculumUrl, curriculumDraft), 303);
    privateResponse(await send(curriculumUrl, {...curriculumDraft, competency_1: "Um objetivo alterado."}), 409);
    privateResponse(await send(curriculumUrl, {...curriculumDraft, version: "browser-duplicate", objective_1: "compare-values"}), 422);

    const lessonLink = page.locator('a[href*="/lessons/new?curriculum="]');
    const lessonUrl = new URL(await lessonLink.getAttribute("href"), programUrl).href;
    assert.equal(new URL(lessonUrl).searchParams.get("curriculum"), "browser-1");
    privateResponse(await learner.request.get(lessonUrl), 403);
    privateResponse(await page.goto(lessonUrl));
    await page.getByRole("link", {name: "English", exact: true}).click();
    assert.equal(new URL(page.url()).searchParams.get("curriculum"), "browser-1");
    assert.equal(await page.locator('[name="language"]').inputValue(), "en-US");
    await page.getByRole("link", {name: "Português", exact: true}).click();
    assert.equal(page.url(), lessonUrl);
    const objectives = await page.locator('select[name="objective"] option').evaluateAll(options =>
      options.map(option => option.value).filter(Boolean));
    assert.deepEqual(objectives.sort(), ["compare-values", "explain-equality"]);

    const draft = {
      curriculum: "browser-1",
      objective: "compare-values",
      language: "pt-BR",
      lesson_id: "comparison-example",
      revision: "1",
      title: "Comparar duas quantidades",
      body: "Compare 2 < 3 e explique o resultado.\n\nPreserve o texto <em data-authoring-probe>sem marcação executável</em>.",
      sources: "https://example.invalid/authoring/first\nHTTPS://example.invalid/authoring/second?language=pt-BR&revision=1",
    };
    const first = await saveLesson(page, lessonUrl, draft);
    await verifyEdition(page, first.url, draft);
    privateResponse(await page.reload());
    assert.deepEqual(await page.locator(".authoring-copy > p").allTextContents(), draft.body.split("\n\n"));

    const editionId = new URL(first.url).pathname.split("/").pop();
    privateResponse(await anonymousPage.request.get(first.url), 401);
    privateResponse(await learner.request.get(first.url), 403);
    privateResponse(await administrator.request.get(otherProgramUrl + "/lessons/" + editionId), 404);
    const unpublishedLesson = new URL(`/pt-BR/lessons/${editionId}`, base).href;
    assert.equal((await anonymousPage.request.get(unpublishedLesson)).status(), 401);
    assert.equal((await learner.request.get(unpublishedLesson)).status(), 404);
    const programId = new URL(programUrl).pathname.split("/").pop();
    assert.equal((await anonymousPage.request.get(new URL(`/pt-BR/programs/${programId}`, base).href)).status(), 404);

    const form = {...draft, csrf: first.csrf};
    privateResponse(await send(lessonUrl, {...form, csrf: curriculumCsrf}), 403);
    privateResponse(await send(otherProgramUrl + "/lessons/new?curriculum=browser-1", form), 403);
    const overposted = await send(lessonUrl, {...form, approved: "true"});
    assert([400, 422].includes(overposted.status()), "the authoring form must reject approval fields");
    assert.match(overposted.headers()["cache-control"] ?? "", /private, no-store/);
    const replay = await send(lessonUrl, form);
    privateResponse(replay, 303);
    assert.equal(withoutQuery(new URL(replay.headers().location, lessonUrl).href), first.url);
    const conflictingBody = "Texto conflitante que precisa ser preservado.";
    const conflict = await send(lessonUrl, {...form, body: conflictingBody});
    privateResponse(conflict, 409);
    assert((await conflict.text()).includes(conflictingBody), "conflict must preserve the author's draft");
    await verifyEdition(page, first.url, draft);

    const revised = {...draft, revision: "2", title: "Comparar duas quantidades: revisão 2", example: true,
      body: "Compare 5 e 8. Explique por que a primeira quantidade é menor.\n\nEsta é uma nova edição, sem alterar a primeira."
        + "\n\n```yaml\n" + lessonExample + "\n```"};
    const newRevision = page.locator('a[href*="/lessons/new?from="]');
    const revisionUrl = new URL(await newRevision.getAttribute("href"), first.url).href;
    await newRevision.click();
    assert.equal(await page.locator('[name="body"]').inputValue(), draft.body);
    assert.equal(await page.locator('[name="sources"]').inputValue(), draft.sources);
    const second = await saveLesson(page, revisionUrl, revised);
    assert.notEqual(second.url, first.url);
    await verifyEdition(page, second.url, revised);
    await verifyEdition(page, first.url, draft);
    privateResponse(await page.goto(programUrl));
    for (const edition of [first, second]) {
      assert.equal(await page.locator(`a[href="${new URL(edition.url).pathname}"]`).count(), 1);
    }
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await page.setViewportSize({width: 1280, height: 840});
      await page.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/content-studio.png`});
      await page.setViewportSize({width: 390, height: 844});
      privateResponse(await page.goto(lessonUrl));
      assert(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth));
      await page.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/lesson-authoring-mobile.png`});
    }
    console.log("No-script curriculum and lesson authorship, draft privacy, scoped forms, immutable retries and explicit revision history passed.");
  } finally {
    await context.close();
  }
}
