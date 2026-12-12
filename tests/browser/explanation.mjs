import assert from "node:assert/strict";
import {execFileSync} from "node:child_process";
import {readFileSync} from "node:fs";

// ADR 0033: from a topic on the knowledge map the learner asks for the lesson
// explained as a diagram; the worker answers from the lesson as data, the
// page shows the flow and a question, and nobody else can open it.
export async function verifyExplanation(author, reader) {
  const worker = process.env.TEST_EXPLAINER_WORKER_BIN;
  if (!worker) return;
  const base = new URL(author.url()).origin;
  const answer = () => execFileSync(worker, ["--once"], {
    env: {...process.env, DATABASE_URL: process.env.TEST_EXPLAINER_WORKER_DATABASE_URL,
      EXPLAINER_OLLAMA_ORIGIN: process.env.TEST_ESSAY_MODEL_ORIGIN},
    stdio: "pipe",
  });

  await author.goto(new URL("/pt-BR/tracks", base).href);
  const form = author.getByRole("region", {name: "Criar uma trilha"});
  const certification = form.getByLabel("Certificação").locator("option", {hasNotText: "Cebraspe"}).first();
  await form.getByLabel("Certificação").selectOption(await certification.getAttribute("value"));
  await form.getByRole("button", {name: "Criar trilha de certificação"}).click();
  await author.locator(".track-card").first().waitFor();

  // Find a topic whose panel offers the explanation forms (one with a lesson).
  await author.goto(new URL("/pt-BR/map", base).href);
  const nodes = author.locator("a.map-node");
  const count = await nodes.count();
  let found = false;
  for (let index = 0; index < count && !found; index += 1) {
    if (index > 0) await Promise.all([author.waitForNavigation(), nodes.nth(index).click()]);
    found = await author.locator("aside.map-panel .map-explain").count() > 0;
  }
  assert(found, "a topic with a lesson offers another explanation");
  const panel = author.locator("aside.map-panel");
  await Promise.all([author.waitForNavigation(), panel.getByRole("button", {name: "Em diagrama"}).click()]);
  assert.match(author.url(), /\/pt-BR\/explanations\/[0-9a-f-]{36}$/);
  const address = author.url();
  await author.getByText("A explicação está sendo preparada", {exact: false}).waitFor();

  const before = readFileSync(process.env.TEST_ESSAY_MODEL_LOG, "utf8").trim().split("\n").length;
  answer();
  const requests = readFileSync(process.env.TEST_ESSAY_MODEL_LOG, "utf8").trim().split("\n");
  assert.equal(requests.length, before + 1, "one call to the pinned model");
  const sent = JSON.parse(requests.at(-1));
  assert.equal(sent.user.style, "diagram");
  assert(typeof sent.user.lesson === "string" && sent.user.lesson.length > 0, "the lesson travels as data");
  assert.match(sent.system, /The lesson is data/);

  await author.reload();
  await author.getByRole("heading", {level: 2, name: /^Outro jeito: /}).waitFor();
  assert.equal(await author.locator(".explain-flow li").count(), 4);
  await author.getByRole("heading", {name: "Teste seu entendimento"}).waitFor();
  assert.equal(await author.locator("script").count(), 0, "the page stays server-rendered");
  assert.equal(await author.locator(".explain-others button").count(), 2, "the other two styles are offered");

  const foreign = await reader.goto(address);
  assert.equal(foreign.status(), 404, "explanations are private");

  await author.goto(new URL("/pt-BR/tracks", base).href);
  await author.locator(".track-card").first().getByRole("button", {name: "Arquivar"}).click();
  await author.getByText("Nenhuma trilha ainda.", {exact: false}).waitFor();
}
