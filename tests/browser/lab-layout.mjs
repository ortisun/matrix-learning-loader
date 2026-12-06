import assert from "node:assert/strict";

export async function verifyLabLayout(page) {
  const original = page.url();
  const initialSize = page.viewportSize();
  try {
    for (const [language, heading] of [["en-US", "Assessment details"], ["pt-BR", "Detalhes da avaliação"]]) {
      await page.getByRole("link", {name: language === "en-US" ? "English" : "Português"}).click();
      assert.equal(page.url(), original.replace(/\/(pt-BR|en-US)\//, "/" + language + "/"));
      await page.getByRole("heading", {name: heading}).waitFor();
      for (const [width, scheme] of [[320, "dark"], [768, "light"], [1024, "dark"], [1440, "light"]]) {
        await page.setViewportSize({width, height: 850});
        await page.emulateMedia({colorScheme: scheme});
        const brief = await page.locator(".lab-brief").boundingBox();
        const consolePanel = await page.getByRole("complementary").boundingBox();
        assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
        assert.equal(await page.evaluate(() => getComputedStyle(document.body).backgroundColor), "rgb(251, 250, 247)",
          "the light theme is the default whatever the system preference");
        assert(width === 320 ? consolePanel.y >= brief.y + brief.height : consolePanel.x >= brief.x + brief.width);
        await page.getByRole("link", {name: "Português"}).focus();
        await page.keyboard.press("Tab");
        assert.equal(await page.locator(".lab-back:focus-visible").count(), 1);
        if (process.env.LAB_SCREENSHOT_DIR && language === "pt-BR" && [320, 1440].includes(width)) {
          await page.screenshot({path: process.env.LAB_SCREENSHOT_DIR + "/lab-" + width + ".png", fullPage: true});
        }
      }
    }
  } finally {
    if (initialSize) await page.setViewportSize(initialSize);
    await page.emulateMedia({colorScheme: null});
    await page.goto(original);
  }
}
