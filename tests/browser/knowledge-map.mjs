import assert from "node:assert/strict";

// The knowledge map (design "Mapa do conhecimento") shows a track's topics by
// exam domain. A learner without a track is sent to create one. Choosing a
// topic opens its panel with what to do now, and the memory forecast for the
// exam day is offered once the track has an exam date. Every choice is a link.
export async function verifyKnowledgeMap(author) {
  const base = new URL(author.url()).origin;
  await author.goto(new URL("/pt-BR/map", base).href);
  await author.waitForURL(/\/pt-BR\/tracks$/);

  const form = author.getByRole("region", {name: "Criar uma trilha"});
  const certification = form.getByLabel("Certificação").locator("option", {hasNotText: "Cebraspe"}).first();
  await form.getByLabel("Certificação").selectOption(await certification.getAttribute("value"));
  const exam = new Date(Date.now() + 30 * 86400000).toISOString().slice(0, 10);
  await form.getByLabel("Data da prova").fill(exam);
  await form.getByRole("button", {name: "Criar trilha de certificação"}).click();
  await author.locator(".track-card").first().waitFor();

  await author.goto(new URL("/pt-BR/map", base).href);
  await author.getByRole("heading", {level: 1, name: /^Mapa do conhecimento · /}).waitFor();
  assert.equal(await author.locator("script").count(), 0, "the map stays server-rendered");
  assert.equal(await author.locator('[data-nav="map"][aria-current="page"]').count(), 1);
  assert(await author.locator(".map-zone").count() > 0, "topics are grouped by domain");
  const nodes = author.locator("a.map-node");
  assert(await nodes.count() > 1, "every objective is a topic");
  const horizons = author.getByRole("navigation", {name: "Previsão da memória"});
  for (const name of ["Hoje", "Em 7 dias", "No dia da prova"]) {
    assert.equal(await horizons.getByRole("link", {name, exact: true}).count(), 1, name);
  }

  const second = nodes.nth(1);
  const label = (await second.locator(".map-label").textContent()).trim();
  await Promise.all([author.waitForNavigation(), second.click()]);
  assert.match(author.url(), /[?&]topic=/);
  await author.locator('a.map-node[aria-current="true"]').waitFor();
  const panel = author.locator("aside.map-panel");
  assert.equal((await panel.getByRole("heading", {level: 2}).textContent()).trim(), label);
  // A topic without a lesson, card or question in the locale says so;
  // otherwise exactly one action leads.
  if (await panel.locator(".map-action").count()) {
    const primary = panel.locator('.map-action[data-primary="true"]');
    assert.equal(await primary.count(), 1, "one action leads");
    assert.match(await primary.getAttribute("href"), /^\/pt-BR\/(lessons|reviews)/);
  } else {
    await panel.getByText("Este tópico ainda não tem aula, cartão nem questão neste idioma.").waitFor();
  }

  await Promise.all([author.waitForNavigation(), horizons.getByRole("link", {name: "No dia da prova"}).click()]);
  assert.match(author.url(), /horizon=exam/);
  assert.match(author.url(), /topic=/, "the forecast keeps the chosen topic");
  assert.match(await panel.locator(".map-stats").textContent(), /Memória no dia da prova/);
  assert.match(await author.locator(".map-head p").textContent(), /dia da prova/);

  await author.goto(new URL("/en-US/map", base).href);
  await author.getByRole("heading", {level: 1, name: /^Knowledge map · /}).waitFor();
  assert.equal(await author.getByRole("heading", {name: "What to do now"}).count(), 1);

  await author.goto(new URL("/pt-BR/tracks", base).href);
  await author.locator(".track-card").first().getByRole("button", {name: "Arquivar"}).click();
  await author.getByText("Nenhuma trilha ainda.", {exact: false}).waitFor();
}
