import assert from "node:assert/strict";

export async function verifyEditors(page, lesson, reader) {
  page.setDefaultTimeout(12000);
  page.setDefaultNavigationTimeout(15000);
  const documents = [];
  for (const provider of ["excalidraw", "drawio", "bpmn"]) {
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
    } else if (provider === "bpmn") {
      // Append a task to the start event from its context pad (ADR 0031).
      await frame.locator('[data-element-id="StartEvent_1"]').click();
      await frame.locator('.djs-context-pad [data-action="append.append-task"]').click();
      await frame.locator('[data-element-id^="Activity_"]').first().waitFor();
      await Promise.all([page.waitForNavigation(),page.locator("#serialize-diagram").click()]);
      await page.reload();
      const xml = JSON.parse(await data.inputValue());
      assert.match(xml, /<bpmn:task id="Activity_/);
      assert.match(xml, /<bpmn:sequenceFlow id="Flow_[^"]*" sourceRef="StartEvent_1"/);
      await frame.locator('[data-element-id^="Activity_"]').first().waitFor();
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

// A standalone notebook drawing (ADR 0028): created from the library, saved
// with its title, listed, downloaded under its title and private to its author.
export async function verifyNotebookDrawing(page, reader) {
  const base = new URL(page.url()).origin;
  await page.goto(new URL("/pt-BR/notebook", base).href);
  await page.getByRole("link", {name: "Novo esboço"}).click();
  await page.waitForURL(/\/pt-BR\/notebook\/drawings\/new\/excalidraw$/);
  await page.getByLabel("Título").fill("Fluxo de checkout");
  const frame = page.frameLocator("#diagram-editor");
  await frame.locator(".excalidraw canvas").first().waitFor();
  await frame.locator('label:has([data-testid="toolbar-rectangle"])').click();
  const canvas = frame.locator("canvas.interactive");
  const bounds = await canvas.boundingBox();
  await page.mouse.move(bounds.x + 300, bounds.y + 200);
  await page.mouse.down();
  await page.mouse.move(bounds.x + 420, bounds.y + 290, {steps: 8});
  await page.mouse.up();
  await Promise.all([page.waitForURL(/\/pt-BR\/notebook\/drawings\/[0-9a-f-]{36}$/), page.locator("#serialize-diagram").click()]);
  const url = page.url();
  assert.equal(await page.locator("input[name=revision]").inputValue(), "1");
  assert.equal(await page.getByLabel("Título").inputValue(), "Fluxo de checkout");
  const scene = JSON.parse(JSON.parse(await page.locator("textarea[name=document]").inputValue()));
  assert(scene.elements.some(element => element.type === "rectangle"));

  // Full screen: the bar and the editor cover the screen, a save made while
  // expanded reopens expanded once, and the button leaves.
  const expand = page.locator("#drawing-expand");
  await expand.click();
  assert.equal(await page.locator("#drawing-workspace").getAttribute("data-expanded"), "true");
  assert.equal(await expand.getAttribute("aria-pressed"), "true");
  const viewport = page.viewportSize();
  const editorBox = await page.locator("#diagram-editor").boundingBox();
  assert(editorBox.width >= viewport.width - 1 && editorBox.y + editorBox.height >= viewport.height - 1,
    "the expanded editor fills the screen below its bar");
  await frame.locator(".excalidraw canvas").first().waitFor();
  await page.locator("#serialize-diagram:not([disabled])").waitFor();
  await Promise.all([page.waitForNavigation(), page.locator("#serialize-diagram").click()]);
  // The bridge script restores the mode once it runs and shows the button.
  await page.locator("#drawing-expand:not([hidden])").waitFor();
  assert.equal(await page.locator("#drawing-workspace").getAttribute("data-expanded"), "true");
  await page.locator("#drawing-expand").click();
  assert.equal(await page.locator("#drawing-workspace").getAttribute("data-expanded"), "false");

  // Enter in the title saves through the editor, keeping the drawing.
  await frame.locator(".excalidraw canvas").first().waitFor();
  await page.locator("#serialize-diagram:not([disabled])").waitFor();
  await page.getByLabel("Título").fill("Fluxo de checkout v2");
  await Promise.all([page.waitForNavigation(), page.getByLabel("Título").press("Enter")]);
  assert.equal(await page.getByLabel("Título").inputValue(), "Fluxo de checkout v2");
  const kept = JSON.parse(JSON.parse(await page.locator("textarea[name=document]").inputValue()));
  assert(kept.elements.some(element => element.type === "rectangle"), "the title save keeps the drawing");

  await page.goto(new URL("/pt-BR/notebook?kind=excalidraw", base).href);
  const item = page.locator('.notebook-item[data-kind="excalidraw"]').filter({hasText: "Fluxo de checkout v2"});
  assert.equal(await item.locator("a").getAttribute("href"), new URL(url).pathname);
  const download = await page.request.get(url + "/native");
  assert.equal(download.status(), 200);
  assert.match(download.headers()["content-disposition"], /filename=fluxo-de-checkout-v2\.excalidraw/);
  assert.equal(JSON.parse(await download.text()).type, "excalidraw");
  assert.equal((await reader.request.get(url)).status(), 404, "another learner cannot open the drawing");
  assert.equal((await reader.request.get(url + "/native")).status(), 404);
  const forged = await page.request.post(url, {
    form: {csrf: "forged", revision: "1", provider: "excalidraw", title: "", document: JSON.stringify("{}")},
    maxRedirects: 0,
  });
  assert.equal(forged.status(), 403);
  console.log("notebook drawing saved with its title, listed, downloaded and kept private.");
}
