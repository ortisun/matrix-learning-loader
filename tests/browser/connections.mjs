import assert from "node:assert/strict";

// The connections graph (ADR 0029) draws the learner's lessons, notes and
// highlights with their links, selects an item by point or search, narrows
// the view to its neighbors, filters kinds and saves a suggested connection.
export async function verifyConnections(context, base) {
  const page = await context.newPage();
  try {
    const response = await page.goto(new URL("/pt-BR/notebook/graph", base).href);
    assert.equal(response.status(), 200);
    assert.match(response.headers()["cache-control"] ?? "", /private, no-store/);
    await page.getByRole("heading", {name: "Grafo de conexões", level: 1}).waitFor({state: "attached"});
    assert.equal(await page.locator('[data-nav="graph"][aria-current="page"]').count(), 1);
    assert.equal(await page.locator('[data-nav="notebook"][aria-current="true"]').count(), 1);
    assert(await page.locator('.cx-node[data-kind="lesson"]').count() > 0, "studied lessons are drawn");
    assert(await page.locator('.cx-node[data-kind="note"]').count() > 0, "notes are drawn");
    assert(await page.locator('.cx-edges line[data-relation="part"]').count() > 0, "a lesson note belongs to its lesson");
    assert.match(await page.locator(".cx-footer").textContent(), /\d+ itens · \d+ conexões · \d+ pontes entre trilhas/);

    // Search selects the best match and the panel opens it.
    await page.getByLabel("Buscar assunto ou nota").fill("Control plane");
    await page.getByRole("button", {name: "Buscar", exact: true}).click();
    await page.getByRole("heading", {name: "Control plane", level: 2}).waitFor();
    assert.equal(await page.locator('.cx-node[aria-current="true"]').getAttribute("data-kind"), "note");
    assert.match(await page.locator(".cx-detail").getByRole("link", {name: "Abrir"}).getAttribute("href"),
      /^\/pt-BR\/notebook\/[0-9a-f-]{36}$/);

    // A point selects its item; "Neighbors" keeps it and what touches it.
    await page.locator('.cx-node[data-kind="lesson"]').first().click();
    await page.waitForURL(url => url.searchParams.get("focus")?.startsWith("l:"));
    assert.match(await page.locator(".cx-kind").textContent(), /^Aula/);
    const all = await page.locator(".cx-node").count();
    await page.getByRole("button", {name: "Vizinhos", exact: true}).click();
    await page.waitForURL(url => url.searchParams.get("view") === "neighbors");
    assert(await page.locator(".cx-node").count() <= all);
    assert.equal(await page.locator(".cx-node[data-dim]").count(), 0, "the neighborhood is drawn in full");

    // Unchecking a kind leaves only the selected item of that kind.
    await page.getByRole("button", {name: "Tudo", exact: true}).click();
    await page.waitForURL(url => url.searchParams.get("view") === "all");
    await page.getByRole("checkbox", {name: /Aulas/}).uncheck();
    await page.getByRole("button", {name: "Aplicar", exact: true}).click();
    await page.waitForURL(url => url.searchParams.get("filtered") === "1");
    assert.equal(await page.locator('.cx-node[data-kind="lesson"]').count(), 1);

    // A suggested connection is saved, listed as the learner's and removed.
    const connect = page.locator(".cx-suggestions").getByRole("button", {name: /^Conectar a /}).first();
    if (await connect.count()) {
      const label = await connect.getAttribute("aria-label");
      const title = label.replace(/^Conectar a /, "");
      await Promise.all([page.waitForURL(/\/pt-BR\/notebook\/graph\?focus=/), connect.click()]);
      const own = page.locator(".cx-own").filter({hasText: title});
      await own.waitFor();
      assert(await page.locator('.cx-edges line[data-relation="link"][data-active]').count() > 0,
        "the learner's connection is drawn as a link");
      await Promise.all([page.waitForURL(/\/pt-BR\/notebook\/graph\?focus=/),
        own.getByRole("button", {name: `Remover conexão com ${title}`}).click()]);
      assert.equal(await page.locator(".cx-own").filter({hasText: title}).count(), 0);
      console.log("a suggested connection was saved, drawn and removed.");
    } else {
      console.log("no suggestion for the selected lesson; connections are covered by tests/sql/connections.sql.");
    }
    const forged = await page.request.post(new URL("/pt-BR/notebook/graph/connections", base).href, {
      form: {csrf: "forged", source: "l:cka/a", target: "l:cka/b"}, maxRedirects: 0,
    });
    assert.equal(forged.status(), 403, "a connection needs the page's form key");

    await page.goto(new URL("/en-US/notebook/graph", base).href);
    await page.getByRole("heading", {name: "Connections graph", level: 1}).waitFor({state: "attached"});
    console.log("connections graph drew lessons and notes, selected by point and search, and filtered views and kinds.");
  } finally {
    await page.close();
  }
}
