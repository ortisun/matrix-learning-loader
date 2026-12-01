import assert from "node:assert/strict";
import {mkdir} from "node:fs/promises";
import {join} from "node:path";

function privateResponse(response, status = 200, referrer = true) {
  assert.equal(response.status(), status);
  assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
  if (referrer) assert.equal(response.headers()["referrer-policy"], "no-referrer");
}

export async function verifyGeneratedDiagrams({owner, other, strict, anonymous, link, claim, receiptPath, base}) {
  const previewPath = receiptPath + "/diagrams/1";
  const previewUrl = new URL(previewPath, base).href;
  assert.equal(await link.getAttribute("href"), previewPath);
  for (const [context, status] of [[anonymous, 401], [other, 404], [strict, 423]]) {
    privateResponse(await context.request.get(previewUrl), status, false);
  }
  const page = await owner.newPage();
  const context = await owner.browser().newContext();
  try {
    await context.addCookies(await owner.cookies());
    const editor = await context.newPage();
    editor.setDefaultTimeout(18000);
    editor.setDefaultNavigationTimeout(20000);
    privateResponse(await page.goto(previewUrl));
    assert(await page.getByText(claim.text, {exact: true}).isVisible());
    assert(await page.getByText(claim.quote, {exact: true}).isVisible());
    await page.getByRole("link", {name: "English", exact: true}).click();
    assert.equal(new URL(page.url()).pathname, previewPath.replace("/pt-BR/", "/en-US/"));
    assert(await page.locator(`a[href="/pt-BR/lessons/${claim.source_id}"]`).isVisible());
    await page.getByRole("link", {name: "Português", exact: true}).click();
    const screenshots = process.env.TEST_GENERATION_SCREENSHOTS;
    if (screenshots) {
      await mkdir(screenshots, {recursive: true});
      await page.screenshot({path: join(screenshots, "generated-diagram-desktop.png"), fullPage: true});
      await page.setViewportSize({width: 390, height: 844});
      assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
      await page.screenshot({path: join(screenshots, "generated-diagram-mobile.png"), fullPage: true});
    }
    const fields = async () => ({
      request_id: await page.locator('input[name="request_id"]').inputValue(),
      csrf: await page.locator('input[name="csrf"]').inputValue(),
    });
    const post = (form) => owner.request.post(previewUrl, {form, maxRedirects: 0});
    const preview = await fields();
    for (const [provider, button] of [["excalidraw", "Abrir no Excalidraw"], ["drawio", "Abrir no Draw.io"]]) {
      const confirmation = {...preview, provider};
      privateResponse(await post({...confirmation, csrf: "invalid"}), 403);
      privateResponse(await post({...confirmation, document: "<untrusted />"}), 422);
      const [created, , concurrent] = await Promise.all([
        page.waitForResponse(response => response.request().method() === "POST" && response.url() === previewUrl),
        page.getByRole("button", {name: button, exact: true}).click(),
        post(confirmation),
      ]);
      privateResponse(created, 303);
      privateResponse(concurrent, 303);
      const path = `/pt-BR/lessons/${claim.source_id}/diagrams/${provider}`;
      assert.equal(created.headers().location, path);
      assert.equal(concurrent.headers().location, path);
      const editorUrl = new URL(path, base).href;
      privateResponse(await editor.goto(editorUrl), 200, false);
      const frame = editor.frameLocator("#diagram-editor");
      const document = editor.locator("textarea[name=document]");
      const initial = JSON.parse(await document.inputValue());
      assert.equal(await editor.locator("input[name=revision]").inputValue(), "1");
      const download = await owner.request.get(editorUrl + "/native");
      privateResponse(download, 200, false);
      assert.equal(await download.text(), initial);
      assert.equal((await other.request.get(editorUrl + "/native")).status(), 404);
      if (provider === "excalidraw") {
        const scene = JSON.parse(initial);
        assert.equal(scene.type, "excalidraw");
        assert(scene.elements.some(element => element.type === "text" && element.originalText.includes(claim.quote)));
        assert(scene.elements.some(element => element.type === "arrow"));
        assert.deepEqual(scene.elements.find(element => element.id === "quotation-text").groupIds,
          scene.elements.find(element => element.id === "quotation-box").groupIds);
        const canvas = frame.locator("canvas.interactive");
        await canvas.waitFor();
        if (screenshots) {
          await editor.locator("#diagram-editor").screenshot({path: join(screenshots, "generated-diagram-excalidraw.png")});
        }
        const rectangle = frame.getByTestId("toolbar-rectangle");
        await frame.locator('label:has([data-testid="toolbar-rectangle"])').click();
        assert(await rectangle.isChecked());
        await canvas.scrollIntoViewIfNeeded();
        const bounds = await canvas.boundingBox();
        assert(bounds);
        await editor.mouse.move(bounds.x + 350, bounds.y + 240);
        await editor.mouse.down();
        await editor.mouse.move(bounds.x + 460, bounds.y + 315, {steps: 8});
        await editor.mouse.up();
      } else {
        const showNative = await editor.evaluate(xml => {
          const parsed = new DOMParser().parseFromString(xml, "application/xml");
          const cells = Array.from(parsed.querySelectorAll('mxCell[vertex="1"]'));
          return cells.some(cell => cell.getAttribute("value").includes("Trecho verificado"))
            && parsed.querySelector('mxCell[edge="1"]')?.getAttribute("target") === "quotation";
        }, initial);
        assert(showNative);
        await frame.locator(".gePageTab").first().waitFor();
        if (screenshots) {
          await editor.locator("#diagram-editor").screenshot({path: join(screenshots, "generated-diagram-drawio.png")});
        }
        await frame.getByTitle("Inserir página", {exact: true}).click();
        await frame.locator(".gePageTab").nth(1).waitFor();
      }
      await Promise.all([editor.waitForNavigation(), editor.locator("#serialize-diagram").click()]);
      assert.equal(await editor.locator("input[name=revision]").inputValue(), "2");
      const edited = JSON.parse(await document.inputValue());
      assert.notEqual(edited, initial);
      privateResponse(await post(confirmation), 303);
      assert.equal(await (await owner.request.get(editorUrl + "/native")).text(), edited);

      privateResponse(await page.goto(previewUrl));
      const occupied = await post({...await fields(), provider});
      privateResponse(occupied, 409);
      assert((await occupied.text()).includes(path));
      assert.equal(await (await owner.request.get(editorUrl + "/native")).text(), edited);
      await page.locator('input[name="request_id"]').evaluate((input, value) => { input.value = value; }, preview.request_id);
      await page.locator('input[name="csrf"]').evaluate((input, value) => { input.value = value; }, preview.csrf);
      assert.deepEqual(await fields(), preview);
    }
    console.log("Both generated evidence maps opened in their native editor, saved edits and retained revision 2 across retries and conflicts.");
  } finally {
    await context.close();
    await page.close();
  }
}
