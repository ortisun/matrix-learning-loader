import assert from "node:assert/strict";

export async function verifyEditors(page, lesson, reader) {
  page.setDefaultTimeout(12000);
  page.setDefaultNavigationTimeout(15000);
  const documents = [];
  for (const provider of ["excalidraw", "drawio"]) {
    const url = lesson + "/diagrams/" + provider;
    await page.goto(url);
    await page.waitForLoadState("networkidle");
    const frame = page.frameLocator("#diagram-editor");
    const data = page.locator("textarea[name=document]");
    const original = JSON.parse(await data.inputValue());
    if (provider === "excalidraw") {
      await frame.locator(".excalidraw canvas").first().waitFor();
      const button = page.locator("#serialize-diagram");
      const canvas = frame.locator("canvas.interactive");
      const rectangle = frame.getByTestId("toolbar-rectangle");
      await frame.locator('label:has([data-testid="toolbar-rectangle"])').click();
      assert(await rectangle.isChecked(), "Excalidraw must select the rectangle tool before drawing");
      await canvas.scrollIntoViewIfNeeded();
      const bounds = await canvas.boundingBox();
      await page.mouse.move(bounds.x + 400, bounds.y + 220);
      await page.mouse.down();
      await page.mouse.move(bounds.x + 530, bounds.y + 310, {steps:8});
      await page.mouse.up();
      await Promise.all([page.waitForNavigation(),button.click()]);
      await page.reload();
      const scene = JSON.parse(JSON.parse(await data.inputValue()));
      assert(scene.elements.some(element => element.type === "rectangle"));
    } else {
      await frame.getByTitle("Inserir página", {exact:true}).click();
      await frame.locator(".gePageTab").nth(1).waitFor();
      await Promise.all([page.waitForNavigation(),page.locator("#serialize-diagram").click()]);
      await page.reload();
      assert.notEqual(JSON.parse(await data.inputValue()), original);
      await frame.locator(".gePageTab").nth(1).waitFor();
    }
    assert.equal(await page.locator("input[name=revision]").inputValue(), "1");
    const download = await page.request.get(url + "/native");
    assert.equal(download.status(),200);
    const native = await download.text();
    assert.equal(native,JSON.parse(await data.inputValue()));
    assert.equal((await reader.request.get(url + "/native")).status(),404);
    const csrf = await page.locator("input[name=csrf]").inputValue();
    assert.equal((await page.request.post(url,{form:{csrf,revision:0,document:JSON.stringify(original)}})).status(),409);
    assert.equal((await page.request.post(url,{form:{csrf,revision:1,document:"invalid"}})).status(),422);
    await reader.goto(url);
    assert.equal(await reader.locator("input[name=revision]").inputValue(), "0");
    assert.equal(JSON.parse(await reader.locator("textarea[name=document]").inputValue()), original);
    documents.push({url, native});
    console.log(provider + " native editor saved and reopened an isolated document.");
  }
  return documents;
}
