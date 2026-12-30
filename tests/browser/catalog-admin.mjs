import assert from "node:assert/strict";
import { createHash } from "node:crypto";

function formKey(session) {
  return createHash("sha256").update("matrix.catalog.create-program.v1:").update(session).digest("hex");
}

export async function verifyCatalogAdmin(browser, administrator, secondSession, learner, anonymousPage, base) {
  const endpoint = new URL("/pt-BR/admin/programs", base).href;
  const catalog = new URL("/pt-BR", base).href;
  const program = {program_id: "algebra-foundations", name: "Fundamentos de Álgebra"};
  assert.equal((await anonymousPage.request.get(endpoint)).status(), 401);
  const denied = await learner.request.get(endpoint);
  assert.equal(denied.status(), 403);
  assert.match(denied.headers()["cache-control"], /private, no-store/);
  const unprivileged = await learner.request.post(endpoint, {form: {
    ...program, csrf: formKey(process.env.TEST_SECOND_SESSION)
  }});
  assert.equal(unprivileged.status(), 403);
  const publicCatalog = await learner.request.get(catalog);
  assert.equal(publicCatalog.status(), 200);
  assert.match(publicCatalog.headers()["cache-control"], /private, no-store/);
  assert.doesNotMatch(await publicCatalog.text(), /Gerenciar programas|Pagination fixture/);

  const page = await administrator.newPage();
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  await page.goto(`${catalog}/courses`);
  await page.getByRole("link", {name: "Gerenciar programas"}).click();
  assert.equal(page.url(), endpoint);
  await page.getByRole("heading", {name: "Programas", exact: true, level: 1}).waitFor();
  const plate = await administrator.request.get(endpoint);
  assert.match(plate.headers()["cache-control"], /private, no-store/);
  const html = await plate.text();
  assert.match(html, /Certified Kubernetes Security Specialist/);
  assert.doesNotMatch(html, /catalog-data|\/bootstrap\.js/);
  const csrf = await page.locator("input[name=csrf]").inputValue();
  assert.equal((await administrator.request.post(endpoint, {form: {...program, csrf: "forged"}})).status(), 403);
  assert.equal((await administrator.request.post(endpoint, {form: {...program, csrf: formKey(process.env.TEST_SESSION)}})).status(), 403);
  const oversized = await administrator.request.post(endpoint, {form: {...program, name: "x".repeat(9000), csrf}});
  assert.equal(oversized.status(), 413);
  assert.match(oversized.headers()["cache-control"], /private, no-store/);
  const invalid = await administrator.request.post(endpoint, {form: {...program, program_id: "toolong".repeat(10), csrf}});
  assert.equal(invalid.status(), 422);
  assert.match(await invalid.text(), /Fundamentos de Álgebra/);

  await page.getByLabel("Nome do curso").fill(program.name);
  await page.getByLabel("Identificador do programa").fill(program.program_id);
  await page.getByRole("button", {name: "Criar rascunho"}).focus();
  const [submitted] = await Promise.all([
    page.waitForResponse(response => response.url() === endpoint && response.request().method() === "POST"),
    page.keyboard.press("Enter")
  ]);
  assert.equal(submitted.status(), 303);
  await page.waitForURL(url => url.searchParams.get("saved") === "true");
  await page.getByRole("row").filter({hasText: program.name}).getByText("Rascunho", {exact: true}).waitFor();
  await page.reload();
  await page.getByRole("row").filter({hasText: program.name}).waitFor();

  const send = form => administrator.request.post(endpoint, {form, maxRedirects: 0});
  assert.equal((await send({...program, csrf})).status(), 303);
  assert.equal((await send({...program, name: "Nome conflitante", csrf})).status(), 409);
  assert.doesNotMatch(await (await anonymousPage.request.get(catalog)).text(), /Fundamentos de Álgebra/);
  const concurrent = await Promise.all([
    send({program_id: "parallel-draft", name: "First name", csrf}),
    secondSession.request.post(endpoint, {maxRedirects: 0, form: {
      program_id: "parallel-draft", name: "Second name", csrf: formKey(process.env.TEST_SESSION)
    }})
  ]);
  assert.deepEqual(concurrent.map(response => response.status()).sort(), [303, 409]);

  await page.reload();
  const next = page.locator('a[href*="?after="]');
  assert.match(await next.getAttribute("href"), /26%2B%2F%26%C3%A9$/);
  await next.click();
  await page.getByText("Pagination fixture 27", {exact: true}).waitFor();
  await page.getByText("Pagination fixture 32", {exact: true}).waitFor();
  assert.equal(await page.getByText(program.name, {exact: true}).count(), 0);
  await page.getByRole("link", {name: "English", exact: true}).click();
  await page.getByRole("heading", {name: "Programs", exact: true, level: 1}).waitFor();
  await page.getByText(program.name, {exact: true}).waitFor();

  const noScript = await browser.newContext({javaScriptEnabled: false, viewport: {width: 390, height: 844}});
  try {
    await noScript.addCookies(await administrator.cookies());
    const mobile = await noScript.newPage();
    await mobile.goto(endpoint);
    await mobile.getByLabel("Nome do curso").fill("Introdução a Redes");
    await mobile.getByLabel("Identificador do programa").fill("network-basics");
    await mobile.getByRole("button", {name: "Criar rascunho"}).click();
    await mobile.getByRole("row").filter({hasText: "Introdução a Redes"}).waitFor();
    assert(await mobile.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth));
    assert(await mobile.locator(".admin-table-wrap").evaluate(table => table.scrollWidth <= table.clientWidth));
    if (process.env.TEST_CATALOG_SCREENSHOT_DIR) {
      await page.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/catalog-admin-desktop.png`});
      await mobile.screenshot({path: `${process.env.TEST_CATALOG_SCREENSHOT_DIR}/catalog-admin-mobile.png`});
    }
  } finally {
    await noScript.close();
  }
  assert.deepEqual(errors, []);
  console.log("Program drafts, locale switching, keyboard and no-script forms, access checks, retry and pagination passed.");
}
