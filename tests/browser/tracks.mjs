import assert from "node:assert/strict";

// ADR 0020: a learner declares a certification track with an exam date, sees
// its progress card, other learners never see it, and archiving removes it.
export async function verifyTracks(author, reader) {
  const base = new URL(author.url()).origin;
  await author.goto(new URL("/pt-BR/tracks", base).href);
  await author.getByRole("heading", {name: "Trilhas", exact: true}).waitFor();
  assert.equal(await author.locator("script").count(), 0, "tracks stay server-rendered");
  assert.equal(await author.locator('[data-nav="tracks"][aria-current="page"]').count(), 1);
  const form = author.getByRole("region", {name: "Criar ou atualizar uma trilha"});
  const certification = form.getByLabel("Certificação").locator("option", {hasNotText: "Cebraspe"}).first();
  const program = await certification.textContent();
  const programValue = await certification.getAttribute("value");
  await form.getByLabel("Certificação").selectOption(programValue);
  const exam = new Date(Date.now() + 23 * 86400000).toISOString().slice(0, 10);
  await form.getByLabel("Data da prova").fill(exam);
  await form.getByLabel("Horas por semana").fill("8");
  await form.getByRole("button", {name: "Salvar trilha"}).click();
  const card = author.locator(".track-card").first();
  await card.waitFor();
  assert.match(await card.locator(".track-kind").textContent(), /^Certificação/);
  assert.match(await card.locator(".track-when").textContent(), /^em 2[23] dias$/);
  assert(program.startsWith(await card.locator(".track-title").evaluate(h => h.firstChild.textContent)), program);
  assert.match(await card.locator(".track-progress").textContent(), /^Aulas concluídas \d+ \/ \d+ · 8 h por semana$/);

  // Saving the same program again updates the track instead of adding one.
  await form.getByLabel("Certificação").selectOption(programValue);
  await form.getByLabel("Horas por semana").fill("10");
  await form.getByRole("button", {name: "Salvar trilha"}).click();
  await author.locator(".track-card .track-progress").filter({hasText: "· 10 h por semana"}).waitFor();
  assert.equal(await author.locator(".track-card").count(), 1);

  await reader.goto(new URL("/pt-BR/tracks", base).href);
  assert.equal(await reader.locator(".track-card").count(), 0, "tracks are private");

  await card.getByRole("button", {name: "Arquivar"}).click();
  await author.getByText("Nenhuma trilha ainda.", {exact: false}).waitFor();
}
