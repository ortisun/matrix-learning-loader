import assert from "node:assert/strict";

const UUID = "[0-9a-f]{8}-[0-9a-f]{4}-[1-5][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}";

function privateResponse(response, status = 200) {
  assert.equal(response.status(), status);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
}

function absolute(base, path) {
  return new URL(path, base).href;
}

async function nativePost(page, form, control, endpoint, status = 303) {
  const button = typeof control === "string"
    ? form.getByRole("button", {name: control, exact: true})
    : control;
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST"
      && new URL(response.url()).pathname === new URL(endpoint).pathname),
    button.click(),
  ]);
  privateResponse(response, status);
  await page.waitForLoadState("domcontentloaded");
  return response;
}

async function contextWithCookies(browser, cookies) {
  const context = await browser.newContext({javaScriptEnabled: false, viewport: {width: 390, height: 844}});
  await context.addCookies(cookies);
  return context;
}

async function exactOtherTenant(browser, base) {
  const token = process.env.TEST_STRICT_SECOND_TENANT_SESSION;
  assert.match(token ?? "", /^[a-f0-9]{64}$/,
    "TEST_STRICT_SECOND_TENANT_SESSION is required for personal-graph tenant isolation");
  const cookieUrl = new URL(base);
  cookieUrl.protocol = "https:";
  cookieUrl.pathname = "/";
  return contextWithCookies(browser, [{
    name: "__Host-matrix", value: token, url: cookieUrl.href,
    secure: true, httpOnly: true, sameSite: "Strict",
  }]);
}

async function mapIdentityFromNote(page, noteUrl, locale, body) {
  privateResponse(await page.goto(noteUrl));
  const input = page.getByLabel(locale === "pt-BR" ? "Sua nota" : "Your note", {exact: true});
  const label = locale === "pt-BR" ? "Mapa de conhecimento" : "Knowledge map";
  if ((await input.inputValue()).trim() === "") {
    assert.equal(await page.locator("main").getByRole("link", {name: label, exact: true}).count(), 0,
      "an unsaved contextual note must not expose a graph focus URL");
    await input.fill(body);
    await nativePost(page, page.locator("form:has(textarea[name=body])"),
      locale === "pt-BR" ? "Salvar nota" : "Save note", noteUrl);
  }
  // The page's own link, not the one in the application navigation.
  const link = page.locator("main").getByRole("link", {name: label, exact: true});
  assert.equal(await link.count(), 1);
  const path = new URL(await link.getAttribute("href"), noteUrl).pathname;
  const match = path.match(new RegExp(`^/${locale}/knowledge-map/(${UUID})$`));
  assert(match, `saved ${locale} note must link to its exact graph focus`);
  return {id: match[1], path, url: absolute(noteUrl, path)};
}

function exactMapLink(page, path) {
  return page.locator(`a[href="${path}"]`);
}

function localizedPath(note, locale) {
  return note.path.replace(/^\/(?:pt-BR|en-US)\//, `/${locale}/`);
}

function removeForms(page, focus) {
  return page.locator(`form[action^="${focus.path}/links/"][action$="/remove"]`);
}

export async function verifyPersonalGraph(owner, other, anonymousPage, base, lessonByLocale) {
  const browser = owner.browser();
  assert(browser, "personal-graph verification requires the running browser");
  const ownerContext = await contextWithCookies(browser, await owner.cookies());
  const otherContext = await contextWithCookies(browser, await other.cookies());
  const otherTenant = await exactOtherTenant(browser, base);
  const page = await ownerContext.newPage();
  const foreign = await otherContext.newPage();
  const tenantTwin = await otherTenant.newPage();
  try {
    const ptLesson = lessonByLocale.get("pt-BR");
    const enLesson = lessonByLocale.get("en-US");
    assert(ptLesson && enLesson, "both localized approved lessons are required for the personal graph");
    const ptNote = `${ptLesson}/note`;
    const enNote = `${enLesson}/note`;

    // Earlier scenarios deliberately assert the original revision count. Add the
    // second contextual note only now, and never edit either note once it exists.
    const source = await mapIdentityFromNote(page, ptNote, "pt-BR", "First revision");
    const target = await mapIdentityFromNote(page, enNote, "en-US", "Cross-locale graph target");
    assert.notEqual(source.id, target.id);

    const ptList = absolute(base, "/pt-BR/knowledge-map");
    const enList = absolute(base, "/en-US/knowledge-map");
    privateResponse(await anonymousPage.request.get(ptList), 401);
    privateResponse(await page.goto(ptList));
    await page.getByRole("heading", {name: "Mapa de conhecimento", exact: true, level: 1}).waitFor();
    assert.equal(await exactMapLink(page, localizedPath(source, "pt-BR")).count(), 1);
    assert.equal(await exactMapLink(page, localizedPath(target, "pt-BR")).count(), 1);

    privateResponse(await page.goto(enList));
    await page.getByRole("heading", {name: "Knowledge map", exact: true, level: 1}).waitFor();
    assert.equal(await exactMapLink(page, localizedPath(source, "en-US")).count(), 1);
    assert.equal(await exactMapLink(page, localizedPath(target, "en-US")).count(), 1);

    const matching = `${ptList}?q=${encodeURIComponent("Synthetic reading fixture")}`;
    privateResponse(await page.goto(matching));
    assert.equal(await exactMapLink(page, localizedPath(source, "pt-BR")).count(), 1);
    assert.equal(await exactMapLink(page, localizedPath(target, "pt-BR")).count(), 1);
    privateResponse(await page.goto(`${ptList}?q=${encodeURIComponent("title-that-does-not-exist")}`));
    assert.equal(await page.locator(`a[href^="/pt-BR/knowledge-map/"]`).count(), 0);

    privateResponse(await page.goto(source.url));
    await page.getByRole("button", {name: "Adicionar ligação", exact: true}).waitFor();
    const openSource = page.getByRole("link", {name: "Abrir nota", exact: true});
    assert.equal(await openSource.getAttribute("href"), new URL(ptNote).pathname,
      "a focused note must open its canonical note locale");
    const addEndpoint = absolute(base, `${source.path}/links`);
    const add = page.locator(`form[action="${source.path}/links"]`);
    assert.equal(await add.count(), 1);
    assert.match(await add.locator(`option[value="${target.id}"]`).textContent(), /· English$/);
    await add.locator('select[name="target"]').selectOption(target.id);
    await add.locator('select[name="kind"]').selectOption("related_to");
    const csrf = await add.locator('[name="csrf"]').inputValue();
    assert.match(csrf, /^[a-f0-9]{64}$/);
    const relation = {target: target.id, kind: "related_to", csrf};
    privateResponse(await owner.request.post(addEndpoint, {
      form: {...relation, csrf: "forged"}, maxRedirects: 0,
    }), 403);
    privateResponse(await owner.request.post(addEndpoint, {
      form: {...relation, kind: "invented"}, maxRedirects: 0,
    }), 422);
    await nativePost(page, add, "Adicionar ligação", addEndpoint);

    // Replaying the same native command is idempotent and cannot create a
    // second edge between the same two personal notes.
    privateResponse(await owner.request.post(addEndpoint, {form: relation, maxRedirects: 0}), 303);
    privateResponse(await page.reload());
    const targetPtPath = localizedPath(target, "pt-BR");
    const outgoing = page.locator('li[data-direction="outgoing"]')
      .filter({has: exactMapLink(page, targetPtPath)});
    assert.equal(await outgoing.count(), 1);
    assert.match(await outgoing.textContent(), /English/);
    await page.getByText("1 ligação", {exact: true}).waitFor();
    await page.getByRole("heading", {name: "A partir desta nota", exact: true}).waitFor();
    const removals = removeForms(page, source);
    assert.equal(await removals.count(), 1, "a duplicate replay must retain one relationship");
    const remove = removals.first();
    assert.equal((await remove.locator('button[type="submit"]').textContent())?.trim(), "Remover ligação");
    const removePath = await remove.getAttribute("action");
    assert(removePath);
    const linkId = removePath.match(new RegExp(`/links/(${UUID})/remove$`))?.[1];
    assert(linkId, "the remove action must address the persisted relationship");
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await page.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/personal-graph-linked-mobile.png`, fullPage: true});
      await page.setViewportSize({width: 1280, height: 840});
      await page.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/personal-graph-linked-desktop.png`, fullPage: true});
      await page.setViewportSize({width: 390, height: 844});
    }

    privateResponse(await page.goto(absolute(base, targetPtPath)));
    const sourcePtPath = source.path;
    const incoming = page.locator('li[data-direction="incoming"]')
      .filter({has: exactMapLink(page, sourcePtPath)});
    assert.equal(await incoming.count(), 1);
    await page.getByRole("heading", {name: "Em direção a esta nota", exact: true}).waitFor();
    assert.equal(await page.getByRole("link", {name: "Abrir nota", exact: true}).getAttribute("href"),
      new URL(enNote).pathname,
      "cross-locale graph navigation must preserve the note's canonical locale");

    privateResponse(await page.goto(absolute(base, localizedPath(source, "en-US"))));
    await page.getByRole("button", {name: "Add link", exact: true}).waitFor();
    assert.equal(await page.getByRole("link", {name: "Open note", exact: true}).getAttribute("href"),
      new URL(ptNote).pathname);
    const englishRemove = page.locator('form[action$="/remove"] button[type="submit"]');
    assert.equal(await englishRemove.count(), 1);
    assert.equal((await englishRemove.textContent())?.trim(), "Remove link");

    // Both collection and edge cursors use exact owned IDs and remain SSR-only.
    const [cursorId, followingId] = [source.id, target.id].sort();
    const cursorNote = cursorId === source.id ? source : target;
    const followingNote = followingId === source.id ? source : target;
    privateResponse(await page.goto(`${enList}?after=${cursorId}`));
    assert.equal(await exactMapLink(page, localizedPath(cursorNote, "en-US")).count(), 0);
    assert.equal(await exactMapLink(page, localizedPath(followingNote, "en-US")).count(), 1);
    privateResponse(await page.goto(`${source.url}?edge_after=${linkId}`));
    assert.equal(await removeForms(page, source).count(), 0);

    for (const isolated of [foreign, tenantTwin]) {
      // Some Chromium builds reject navigation to an empty 404 response before
      // exposing its headers to Page.goto. The context request uses the same cookies.
      privateResponse(await isolated.request.get(source.url), 404);
      privateResponse(await isolated.goto(ptList));
      const html = await isolated.content();
      assert(!html.includes(source.id) && !html.includes(target.id),
        "foreign personal graph listings must not reveal exact owned note IDs");
    }
    const unknown = absolute(base, "/pt-BR/knowledge-map/00000000-0000-4000-8000-000000000099");
    privateResponse(await owner.request.get(unknown), 404);
    privateResponse(await anonymousPage.request.get(source.url), 401);

    privateResponse(await page.goto(source.url));
    const finalRemove = removeForms(page, source);
    assert.equal(await finalRemove.count(), 1);
    const removeEndpoint = absolute(base, await finalRemove.getAttribute("action"));
    await nativePost(page, finalRemove, finalRemove.locator('button[type="submit"]'), removeEndpoint);
    privateResponse(await page.reload());
    assert.equal(await removeForms(page, source).count(), 0);
    assert.equal(await outgoing.count(), 0);
    privateResponse(await owner.request.get(`${source.url}?edge_after=${linkId}`));
    privateResponse(await page.goto(absolute(base, targetPtPath)));
    assert.equal(await incoming.count(), 0,
      "a removed relationship must disappear from the incoming view after reload");

    const layout = await page.evaluate(() => ({
      scrollWidth: document.documentElement.scrollWidth,
      viewportWidth: innerWidth,
    }));
    assert(layout.scrollWidth <= layout.viewportWidth,
      "the native personal graph must not scroll horizontally at 390px");
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await page.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/personal-graph-mobile.png`, fullPage: true});
    }
    console.log("Native personal knowledge-map links stayed private, directional, replay-safe, and removable.");
  } finally {
    await ownerContext.close();
    await otherContext.close();
    await otherTenant.close();
  }
}
