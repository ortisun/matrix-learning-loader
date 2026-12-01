import assert from "node:assert/strict";

function privateResponse(response, status = 200) {
  assert(response, "expected an HTTP response");
  assert.equal(response.status(), status);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
}

function opaqueUrl(address, pathname) {
  const url = new URL(address);
  assert.equal(url.pathname, pathname);
  assert.equal(url.search, "", "a private search question must not enter the URL");
  assert.equal(url.hash, "");
}

async function formValues(page) {
  const form = page.locator("form.library-form");
  assert.equal((await form.getAttribute("method")).toLowerCase(), "post");
  const values = {
    request_id: await form.locator('input[name="request_id"]').inputValue(),
    csrf: await form.locator('input[name="csrf"]').inputValue(),
  };
  assert.match(values.request_id, /^[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}$/);
  assert(values.csrf.length > 0);
  return values;
}

async function submitQuestion(page, question, status = 200, keyboard = false) {
  await page.getByLabel("Pergunta de busca", {exact: true}).fill(question);
  const button = page.getByRole("button", {name: "Encontrar trechos", exact: true});
  if (keyboard) {
    await page.getByLabel("Pergunta de busca", {exact: true}).focus();
    await page.keyboard.press("Tab");
    assert(await button.evaluate(element => element === document.activeElement),
      "the native submit button must follow the question in keyboard order");
  }
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST"
      && new URL(response.url()).pathname === "/pt-BR/library"),
    page.waitForEvent("domcontentloaded"),
    keyboard ? page.keyboard.press("Enter") : button.click(),
  ]);
  privateResponse(response, status);
  await page.waitForLoadState("domcontentloaded");
  opaqueUrl(page.url(), "/pt-BR/library");
  return response;
}

async function noHorizontalOverflow(page) {
  assert(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth + 1),
    "the library must fit the mobile viewport without horizontal scrolling");
  for (const selector of [".library-form", ".library-results"]) {
    const box = await page.locator(selector).boundingBox();
    assert(box && box.x >= -1 && box.x + box.width <= page.viewportSize().width + 1);
  }
}

export async function verifyRetrievalPassages(owner, other, anonymousPage, base, lessonPtBr) {
  const browser = owner.browser();
  assert(browser, "passage verification requires the running browser");
  const context = await browser.newContext({javaScriptEnabled: false, viewport: {width: 1280, height: 840}});
  const savedIds = new Set();
  const origin = new URL(base).origin;
  const mutationHeaders = {Origin: origin, "Sec-Fetch-Site": "same-origin"};
  const library = new URL("/pt-BR/library", base).href;
  const evidenceApi = id => new URL(`/api/retrieval/evidence-sets/${id}`, base).href;
  const savedPage = id => new URL(`/pt-BR/library/evidence/${id}`, base).href;
  try {
    await context.addCookies(await owner.cookies());
    const page = await context.newPage();
    const navigationUrls = [];
    page.on("request", request => {
      if (request.isNavigationRequest()) navigationUrls.push(request.url());
    });
    privateResponse(await anonymousPage.request.get(library), 401);
    privateResponse(await page.goto(new URL("/en-US/library", base).href));
    await page.getByRole("heading", {name: "Knowledge library", exact: true, level: 1}).waitFor();
    assert(await page.getByLabel("Search question", {exact: true}).isVisible());
    assert(await page.getByRole("button", {name: "Find passages", exact: true}).isVisible());
    privateResponse(await page.goto(library));
    await page.getByRole("heading", {name: "Biblioteca de conhecimento", exact: true, level: 1}).waitFor();
    assert.equal(await page.locator("html").getAttribute("lang"), "pt-BR");

    // Spaces satisfy native required validation but fail the server's trimmed question rule.
    await submitQuestion(page, "   ", 422, true);
    const questionInput = page.getByLabel("Pergunta de busca", {exact: true});
    assert.equal(await questionInput.getAttribute("aria-invalid"), "true");
    assert.match(await questionInput.getAttribute("aria-describedby"), /library-question-error/);
    assert(await page.locator('#library-question-error[role="alert"]').isVisible());

    const signed = await formValues(page);
    const question = "Synthetic paragraph";
    const post = (requestContext, url, form) => requestContext.request.post(url, {
      form, headers: mutationHeaders, maxRedirects: 0,
    });
    privateResponse(await post(context, library, {...signed, question, csrf: "invalid"}), 403);
    privateResponse(await post(context, library, {...signed, question, request_id: "not-a-uuid"}), 403);
    privateResponse(await post(other, library, {...signed, question}), 403);
    privateResponse(await post(context, new URL("/en-US/library", base).href, {...signed, question}), 403);
    privateResponse(await anonymousPage.request.post(library, {
      form: {...signed, question}, headers: mutationHeaders, maxRedirects: 0,
    }), 401);

    // Exercise SSR attribute escaping without creating a second evidence set.
    const htmlProbe = '\"><script data-library-probe>untrustedFixture</script>' + "x".repeat(513);
    const invalid = await post(context, library, {...signed, question: htmlProbe});
    privateResponse(invalid, 422);
    const invalidHtml = await invalid.text();
    assert(invalidHtml.includes("data-library-probe"), "the invalid draft should remain visible as text");
    assert.doesNotMatch(invalidHtml, /<script\b[^>]*data-library-probe/i);
    assert.match(invalidHtml, /&lt;script\b[^<]*data-library-probe/);

    savedIds.add(signed.request_id);
    const found = await submitQuestion(page, question, 200, true);
    assert.doesNotMatch(await found.text(), /<script\b[^>]*data-library-probe/i);
    assert.equal(await page.locator("[data-library-probe]").count(), 0);
    const lessonPath = new URL(lessonPtBr).pathname;
    const expectedEdition = lessonPath.split("/").pop();
    const passage = page.locator(".library-source").filter({has: page.locator(`h3 a[href="${lessonPath}"]`)});
    assert.equal(await passage.count(), 1, "the real published fixture must provide a cited passage");
    assert.equal(await passage.locator(".library-passage-text").textContent(), "Synthetic paragraph.");
    assert.equal(await passage.locator(".library-source-kind").textContent(), "Aula");
    const citation = (await passage.locator(".library-citation").textContent()).trim();
    assert.match(citation, /^S[1-9][0-9]?$/);
    const savedLink = page.getByRole("link", {name: "Rever fontes salvas", exact: true});
    const savedUrl = new URL(await savedLink.getAttribute("href"), base).href;
    assert.equal(savedUrl, savedPage(signed.request_id));
    opaqueUrl(savedUrl, `/pt-BR/library/evidence/${signed.request_id}`);

    const captured = await context.request.get(`${evidenceApi(signed.request_id)}/context`);
    privateResponse(captured);
    const capturedContext = await captured.json();
    const citedSource = capturedContext.sources.find(source => source.source_id === expectedEdition);
    assert(citedSource, "the displayed passage must name a source in its own saved context");
    assert.equal(citation, citedSource.citation);
    assert.equal(citedSource.rank, Number(citation.slice(1)));
    assert.equal(citedSource.kind, "lesson");
    assert.equal(citedSource.revision, 1);
    assert.equal(citedSource.excerpt, "Synthetic paragraph.");

    await page.setViewportSize({width: 390, height: 844});
    await noHorizontalOverflow(page);

    for (const retryQuestion of [question, "Does a different question replace these saved sources?"]) {
      const replay = await post(context, library, {...signed, question: retryQuestion});
      privateResponse(replay, 303);
      assert.equal(new URL(replay.headers().location, base).href, savedUrl);
    }
    const replayed = await context.request.get(`${evidenceApi(signed.request_id)}/context`);
    privateResponse(replayed);
    assert.deepEqual(await replayed.json(), capturedContext);
    privateResponse(await anonymousPage.request.get(savedUrl), 401);
    privateResponse(await other.request.get(savedUrl), 404);
    privateResponse(await other.request.get(`${evidenceApi(signed.request_id)}/context`), 404);
    await savedLink.click();
    await page.getByRole("heading", {name: "Fontes salvas", exact: true}).waitFor();
    opaqueUrl(page.url(), `/pt-BR/library/evidence/${signed.request_id}`);
    assert.equal(await page.getByLabel("Pergunta de busca", {exact: true}).inputValue(), "");
    const savedSource = page.locator(".library-source").filter({has: page.locator(`h3 a[href="${lessonPath}"]`)});
    assert.equal(await savedSource.locator(".library-citation").textContent(), citation);
    assert.equal(await savedSource.locator(".library-passage-text").textContent(), "Synthetic paragraph.");
    await noHorizontalOverflow(page);
    privateResponse(await page.reload());
    assert.equal(await savedSource.locator(".library-passage-text").textContent(), "Synthetic paragraph.");

    privateResponse(await page.goto(library));
    const unmatched = await formValues(page);
    savedIds.add(unmatched.request_id);
    await submitQuestion(page, "zzquasarunmatchedpassagefixture");
    await page.getByRole("heading", {name: "Evidências insuficientes", exact: true}).waitFor();
    assert.equal(await page.locator(".library-source").count(), 0,
      "unrelated retrieved sources must not be presented as supported passages");
    const unmatchedLink = page.getByRole("link", {name: "Rever fontes salvas", exact: true});
    assert.equal(new URL(await unmatchedLink.getAttribute("href"), base).href, savedPage(unmatched.request_id));
    await noHorizontalOverflow(page);
    for (const address of navigationUrls) {
      assert.equal(new URL(address).search, "", "native navigation must never expose the question in a query string");
    }
    console.log("No-script passage search, exact source citations, private saved review, immutable retries, escaping, abstention and mobile keyboard access passed.");
  } finally {
    const cleanup = await Promise.allSettled([...savedIds].map(async id => {
      const response = await context.request.delete(evidenceApi(id), {headers: mutationHeaders});
      assert([204, 404].includes(response.status()), "browser evidence manifests must be cleaned up");
      assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
    }));
    await context.close();
    for (const result of cleanup) if (result.status === "rejected") throw result.reason;
  }
}
