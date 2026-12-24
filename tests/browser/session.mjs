import assert from "node:assert/strict";

// The guided study session (design "Sessão de estudo") runs Today's plan one
// step at a time: cards are revealed and rated, questions answered with their
// feedback, other steps continue, and the session ends on its summary. Space
// reveals a card. Every step returns to the session, never to the queue.
export async function verifyStudySession(context, base, locale) {
  const english = locale === "en-US";
  const page = await context.newPage();
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  try {
    // Advancing without rating must never award a review, even with no cards due.
    await page.goto(`${base}/${locale}/session?plan=r~review~6~3&minutes=10`);
    for (let i = 0; i < 3; i++) {
      await Promise.all([page.waitForNavigation(), page.locator('[data-key="next"]').click()]);
    }
    const cards = page.locator(".session-results li").filter({
      hasText: english ? "cards reviewed" : "cartões revisados",
    });
    assert.equal(await cards.locator("b").textContent(), "0", "skipped cards are not reviews");
    await page.goto(`${base}/${locale}?minutes=25`);
    await page.locator(".today-start").click();
    await page.waitForURL(/\/session\?/);
    assert.equal(await page.locator("nav.app-nav").count(), 0, "the session hides the navigation");
    let rated = 0;
    let steps = 0;
    for (; steps < 60; steps += 1) {
      await page.locator(".session").waitFor();
      assert.match(page.url(), /\/session\?/, "every step stays in the session");
      if (await page.getByRole("heading", {name: english ? "Session complete" : "Sessão concluída"}).count()) break;
      const reveal = page.locator("details.session-reveal:not([open])");
      if (await reveal.count()) {
        await page.keyboard.press(" ");
        await page.locator("details.session-reveal[open]").waitFor();
        await Promise.all([page.waitForNavigation(), page.locator('.session-grades button[data-key="3"]').click()]);
        rated += 1;
        continue;
      }
      const question = page.locator("form.session-question");
      if (await question.count() && !(await question.locator("[role=status]").count())) {
        await question.locator("input[type=radio]").first().check();
        await Promise.all([page.waitForNavigation(), question.getByRole("button").click()]);
        await question.locator("[role=status]").waitFor();
        assert.match(page.url(), /answered=1/);
      }
      await Promise.all([page.waitForNavigation(), page.locator('[data-key="next"]').click()]);
    }
    assert(steps > 0 && steps < 60, "the session ends on its summary");
    const results = await page.locator(".session-results").textContent();
    assert.equal(await cards.locator("b").textContent(), String(rated), "only confirmed reviews count");
    assert.match(results, english ? /correct answers/ : /respostas certas/);
    await page.getByRole("link", {name: english ? "Back to Today" : "Voltar ao início"}).waitFor();
    assert.deepEqual(errors, []);
    console.log(`study session ran ${steps} steps to its summary, returning to itself after every answer.`);
  } finally {
    await page.close();
  }
}
