import assert from "node:assert/strict";
import {execFileSync} from "node:child_process";
import {readFileSync} from "node:fs";

// ADR 0027: a learner role-plays an interview in English, types one turn and
// records another, sees the partner's reply with a translation and a
// correction, turns the correction into a flashcard and ends with a summary.
// Sessions stay private and can be deleted.
export async function verifyConversation(author, reader) {
  const worker = process.env.TEST_CONVERSATION_WORKER_BIN;
  if (!worker) return;
  const base = new URL(author.url()).origin;
  const answer = () => execFileSync(worker, ["--once"], {
    env: {...process.env, DATABASE_URL: process.env.TEST_CONVERSATION_WORKER_DATABASE_URL,
      CONVERSATION_OLLAMA_ORIGIN: process.env.TEST_ESSAY_MODEL_ORIGIN,
      CONVERSATION_OPENAI_ORIGIN: process.env.TEST_SPEECH_MODEL_ORIGIN,
      MATRIX_AI_API_KEY: "sk-test-0123456789abcdefghij"},
    stdio: "pipe",
  });

  await author.goto(new URL("/pt-BR/conversation", base).href);
  await author.getByRole("heading", {name: "Parceiro de conversação", exact: true}).waitFor();
  assert.equal(await author.locator('[data-nav="conversation"][aria-current="page"]').count(), 1);
  await author.getByRole("heading", {name: "Praticar inglês"}).waitFor();
  await author.locator(".talk-scenario", {hasText: "Entrevista para uma vaga de engenheiro de nuvem"})
    .getByRole("button", {name: "Começar"}).click();
  await author.getByRole("heading", {name: "Entrevista para uma vaga de engenheiro de nuvem"}).waitFor();
  assert.equal(await author.locator('script[src="/conversation.js"]').count(), 1);
  const sessionUrl = author.url();

  await author.getByLabel("Ou digite").fill("I has five years of experience with Kubernetes.");
  await author.getByRole("button", {name: "Enviar", exact: true}).click();
  await author.getByText("Seu parceiro está respondendo.").waitFor();
  answer();
  const logged = readFileSync(process.env.TEST_ESSAY_MODEL_LOG, "utf8").trim().split("\n").map(JSON.parse);
  assert.equal(logged.at(-1).user.learner_last_message, "I has five years of experience with Kubernetes.",
    "the learner's words travel as data");
  // The pending page reloads itself. A competing goto can interrupt either navigation.
  await author.locator(".talk-correction").waitFor();
  assert.match(await author.locator(".talk-correction").textContent(), /I has → I have/);
  assert.match(await author.locator(".talk-translation").last().textContent(), /obrigado, conte mais/);

  await author.getByRole("button", {name: "Criar flashcard"}).click();
  await author.getByText("Salva como flashcard.").waitFor();

  // A tiny WAV header stands in for a recording; the stand-in ignores the audio.
  const wav = Buffer.from("RIFF$\u0000\u0000\u0000WAVEfmt ", "latin1");
  await author.locator('.talk-voice input[name="audio"]').setInputFiles({name: "turn.wav", mimeType: "audio/wav", buffer: wav});
  await author.getByLabel(/Concordo em enviar esta gravação à OpenAI/).check();
  await author.getByRole("button", {name: "Enviar gravação"}).click();
  await author.getByText("Seu parceiro está respondendo.").waitFor();
  answer();
  const heard = readFileSync(process.env.TEST_SPEECH_MODEL_LOG, "utf8").trim().split("\n").map(JSON.parse);
  assert.equal(heard.at(-1).language, "en", "a recorded turn is transcribed in the target language");
  const history = readFileSync(process.env.TEST_ESSAY_MODEL_LOG, "utf8").trim().split("\n").map(JSON.parse).at(-1).user;
  assert.equal(history.conversation.length, 1, "the earlier exchange travels with the turn");
  await author.getByText("Transcrito da sua voz").waitFor();

  assert.equal((await reader.request.get(sessionUrl, {failOnStatusCode: false})).status(), 404, "sessions are private");

  await (await import("./screens.mjs")).captureScreen(author, "conversation", sessionUrl);
  await author.getByRole("button", {name: "Encerrar e ver resumo"}).click();
  await author.getByRole("heading", {name: "Resumo"}).waitFor();
  assert.match(await author.locator(".talk-summary").textContent(), /rollout/);
  assert.equal(await author.getByLabel("Ou digite").count(), 0, "an ended session takes no more turns");

  await author.getByRole("button", {name: "Apagar esta conversa"}).click();
  await author.getByText("Nenhuma conversa ainda.").waitFor();
}
