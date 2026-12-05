import assert from "node:assert/strict";

// ADR 0022: the agents page lists each agent with its state, shows the
// coach's suggestions or why there are none, and lets the learner switch
// the coach off (it then reads no study data) and on again.
export async function verifyAgents(author) {
  const base = new URL(author.url()).origin;
  await author.goto(new URL("/pt-BR/agents", base).href);
  await author.getByRole("heading", {name: "Agentes de IA", exact: true}).waitFor();
  assert.equal(await author.locator("script").count(), 0, "the agents page stays server-rendered");
  assert.equal(await author.locator('[data-nav="agents"][aria-current="page"]').count(), 1);
  assert.equal(await author.locator(".agent-card").count(), 6);
  assert.equal(await author.locator('.agent-card[data-soon="true"]').count(), 0, "every agent is available");
  assert.equal(await author.locator('.agent-card a[href="/pt-BR/conversation"]').count(), 1);
  assert.match(await author.locator(".agent-card").nth(1).locator(".agent-status").textContent(),
    /^(Nenhuma sugestão agora|\d+ ajustes sugeridos)$/);
  assert.match(await author.locator(".agents-activity").textContent(), /Caderno de questões criado: Licitações/);

  await author.getByRole("button", {name: "Desligar o coach e esquecer as decisões"}).click();
  await author.getByText("O coach está desligado e não lê os seus dados de estudo.").waitFor();
  assert.equal(await author.locator(".agent-card").nth(1).locator(".agent-status").textContent(), "Desligado");
  assert.equal(await author.locator(".coach-insight").count(), 0);
  await author.getByRole("button", {name: "Ligar o coach"}).click();
  await author.getByRole("button", {name: "Desligar o coach e esquecer as decisões"}).waitFor();
}
