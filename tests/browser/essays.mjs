import assert from "node:assert/strict";
import {execFileSync} from "node:child_process";
import {readFileSync} from "node:fs";

// ADR 0025: a learner answers an essay within its line limit, consents to the
// named grading model, the worker grades it and the page shows the score per
// criterion with the model's comments. Other learners never see the answer.
export async function verifyEssays(author, reader) {
  const worker = process.env.TEST_ESSAY_WORKER_BIN;
  if (!worker) return;
  const base = new URL(author.url()).origin;
  await author.goto(new URL("/pt-BR/essays", base).href);
  await author.getByRole("heading", {name: "Discursivas", exact: true}).waitFor();
  assert.equal(await author.locator("script").count(), 0, "essays stay server-rendered");
  assert.equal(await author.locator('[data-nav="essays"][aria-current="page"]').count(), 1);
  await author.getByRole("link", {name: "Governança de dados no setor público"}).click();
  await author.getByRole("heading", {name: "Critérios"}).waitFor();
  const essayUrl = author.url();

  // Over the line limit, the draft comes back with the reason.
  const tooLong = Array.from({length: 31}, () => "x".repeat(80)).join("\n");
  await author.getByLabel(/Sua resposta/).fill(tooLong);
  await author.getByLabel(/Concordo em enviar este texto/).check();
  await author.getByRole("button", {name: "Enviar para correção"}).click();
  await author.getByRole("alert").filter({hasText: "o limite é 30"}).waitFor();

  const answer = "Governança de dados é o conjunto de papéis e políticas sobre os dados do órgão.";
  await author.getByLabel(/Sua resposta/).fill(answer);
  await author.getByLabel(/Concordo em enviar este texto/).check();
  await author.getByRole("button", {name: "Enviar para correção"}).click();
  await author.getByText("Aguardando correção").first().waitFor();
  assert.equal(await author.locator("textarea").count(), 0, "one answer waits at a time");

  execFileSync(worker, ["--once"], {
    env: {...process.env, DATABASE_URL: process.env.TEST_ESSAY_WORKER_DATABASE_URL,
      ESSAY_GRADING_OLLAMA_ORIGIN: process.env.TEST_ESSAY_MODEL_ORIGIN},
    stdio: "pipe",
  });
  const logged = readFileSync(process.env.TEST_ESSAY_MODEL_LOG, "utf8").trim().split("\n").map(JSON.parse);
  assert.equal(logged.at(-1).user.answer, answer, "the answer reaches the model as data");

  await author.reload();
  await author.locator(".essay-total").waitFor();
  assert.equal(await author.locator(".essay-total").textContent(), "20 / 40");
  assert.equal(await author.locator(".essay-criteria li").count(), 4);
  assert.match(await author.locator(".essay-disclaimer").textContent(), /Corrigida por um modelo/);

  const other = await reader.request.get(essayUrl);
  assert.equal(other.status(), 200);
  assert.doesNotMatch(await other.text(), /Governança de dados é o conjunto/, "answers are private");

  await author.goto(new URL("/pt-BR/essays", base).href);
  await author.getByText("Última nota: 20 / 40").waitFor();
}
