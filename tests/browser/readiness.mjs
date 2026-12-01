import assert from "node:assert/strict";

function privateResponse(response, expected = 200) {
  assert.equal(response.status(), expected);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
}

export async function verifyReadinessBeforePractice(owner, anonymous, base) {
  const url = new URL("/en-US/readiness", base);
  privateResponse(await anonymous.request.get(url.href), 401);
  const missing = new URL(url);
  missing.searchParams.set("scope", "00000000-0000-4000-8000-000000000001:1.37");
  privateResponse(await owner.request.get(missing.href), 404);
  missing.searchParams.set("scope", "invalid");
  privateResponse(await owner.request.get(missing.href), 422);

  const page = await owner.newPage();
  try {
    privateResponse(await page.goto(url.href));
    assert(await page.getByRole("heading", {level: 1, name: "Examination readiness"}).isVisible());
    assert(await page.getByText("More evidence needed", {exact: true}).first().isVisible());
    assert.equal(await page.locator(".readiness-index-value").count(), 0);
  } finally {
    await page.close();
  }
}

export async function verifyReadiness(owner, base) {
  const browser = owner.browser();
  assert(browser, "readiness verification requires the running browser");
  const context = await browser.newContext({javaScriptEnabled: false});
  try {
    await context.addCookies(await owner.cookies());
    const page = await context.newPage();
    privateResponse(await page.goto(new URL("/pt-BR/dashboard", base).href));
    const [response] = await Promise.all([
      page.waitForResponse(response => new URL(response.url()).pathname === "/pt-BR/readiness"),
      page.getByRole("link", {name: "Preparo para a prova", exact: true}).click(),
    ]);
    privateResponse(response);
    assert(await page.getByRole("heading", {level: 1, name: "Preparo para a prova"}).isVisible());
    await page.locator(".readiness-index-value").waitFor();
    const score = await page.locator(".readiness-index-value").textContent();
    assert.equal(score.replace(/\s/g, ""), "100/100",
      "the synthetic profile uses the first correct practice grade instead of later retries");
    assert.match(await page.locator(".readiness-score time").getAttribute("datetime"),
      /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$/);
    assert(await page.locator(".readiness-coverage").isVisible());
    for (const kind of ["practice", "exams", "practical", "recall"]) {
      assert(await page.locator(`[data-readiness-signal="${kind}"]`).isVisible());
    }
    const html = await response.text();
    for (const hidden of ["correct_option_id", "reviewed-answer-sentinel", "incorrect-feedback-sentinel", "bootstrap.js"]) {
      assert(!html.includes(hidden), "readiness should contain only the scoped projection");
    }
    const scope = await page.locator('select[name="scope"]').inputValue();
    assert.match(scope, /^[a-f0-9-]{36}:1\.37$/);
    const form = page.locator('form:has(select[name="scope"])');
    await Promise.all([
      page.waitForURL(address => address.searchParams.get("scope") === scope),
      form.getByRole("button").click(),
    ]);
    await page.getByRole("link", {name: "English", exact: true}).click();
    assert.equal(new URL(page.url()).pathname, "/en-US/readiness");
    assert.equal(new URL(page.url()).searchParams.get("scope"), scope);
    assert(await page.locator(".readiness-index-value").isVisible());

    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      const directory = process.env.TEST_CATALOG_SCREENSHOT_DIR;
      await page.screenshot({path: `${directory}/readiness.png`, fullPage: true});
      await page.setViewportSize({width: 390, height: 844});
      await page.getByRole("link", {name: "Português", exact: true}).click();
      assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
      assert.equal(await page.locator(".readiness-signal-measures").first().evaluate(
        element => getComputedStyle(element).gridTemplateColumns.split(" ").length,
      ), 2);
      await page.screenshot({path: `${directory}/readiness-mobile.png`, fullPage: true});
      await page.setViewportSize({width: 320, height: 720});
      assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    }
    console.log("Examination readiness passed the private bilingual and evidence sufficiency browser checks.");
  } finally {
    await context.close();
  }
}

export async function verifyReadinessItemHistory(browser, base, ownerToken, otherToken) {
  assert.match(ownerToken, /^[0-9a-f]{64}$/);
  assert.match(otherToken, /^[0-9a-f]{64}$/);
  const contexts = await Promise.all([ownerToken, otherToken].map(async token => {
    const context = await browser.newContext({javaScriptEnabled: false, viewport: {width: 1280, height: 900}});
    await context.addCookies([{
      name: "__Host-matrix", value: token, url: base.replace("http:", "https:") + "/",
      secure: true, httpOnly: true, sameSite: "Strict",
    }]);
    return context;
  }));
  try {
    const [owner, other] = await Promise.all(contexts.map(context => context.newPage()));
    const address = new URL("/pt-BR/readiness", base);
    privateResponse(await owner.goto(address.href));
    const options = await owner.locator('select[name="scope"] option').evaluateAll(elements =>
      elements.map(element => element.value).filter(value => value.endsWith(":zz-item-history-fixture")));
    assert.equal(options.length, 1);
    address.searchParams.set("scope", options[0]);
    const ownerResponse = await owner.goto(address.href);
    privateResponse(ownerResponse);
    const panel = owner.getByTestId("readiness-item-history");
    assert(await panel.isVisible());
    const groups = panel.locator("[data-readiness-item-group]");
    assert.deepEqual(await groups.evaluateAll(elements => elements.map(({dataset}) => [
      dataset.readinessItemGroup, dataset.assigned, dataset.answered, dataset.correct, dataset.accuracyBps,
    ])), [["no-earlier", "3", "2", "1", "5000"], ["earlier", "3", "2", "0", "0"]]);
    assert.match(await panel.locator(".readiness-item-history-duplicate").textContent(), /^2\s/u);
    assert.equal(await owner.locator("[data-readiness-signal]").count(), 4);
    assert.doesNotMatch(await ownerResponse.text(), /correct_option_id|correct_feedback|selected_option|private-item-history-|bootstrap\.js/u);
    privateResponse(await other.goto(address.href));
    const otherPanel = other.getByTestId("readiness-item-history");
    assert(await otherPanel.isVisible());
    assert.equal(await otherPanel.locator("[data-accuracy-bps]").count(), 0);
    assert(await otherPanel.locator('[data-readiness-item-group][data-assigned]:not([data-assigned="0"])').count() === 0);

    const screenshots = process.env.TEST_CATALOG_SCREENSHOT_DIR;
    if (screenshots) await panel.screenshot({path: `${screenshots}/readiness-item-history.png`});
    await owner.getByRole("link", {name: "English", exact: true}).click();
    assert.equal(new URL(owner.url()).searchParams.get("scope"), options[0]);
    assert.equal(await owner.locator("html").getAttribute("lang"), "en-US");
    await owner.setViewportSize({width: 390, height: 844});
    await owner.emulateMedia({colorScheme: "dark"});
    assert(await owner.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    assert(await panel.locator('[data-readiness-item-group="earlier"][data-accuracy-bps="0"]').isVisible());
    if (screenshots) await panel.screenshot({path: `${screenshots}/readiness-item-history-mobile.png`});
    console.log("Private strict simulation item history, answer denominator, locale and mobile layout passed.");
  } finally {
    await Promise.all(contexts.map(context => context.close()));
  }
}
