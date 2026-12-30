import assert from "node:assert/strict";
import {execFileSync} from "node:child_process";
import {readFileSync} from "node:fs";

// ADR 0026: a learner uploads a talk with consent, the worker transcribes it
// through the model, and the page shows pace, pauses, fillers and what to
// work on. The audio stays private and can be deleted.
export async function verifySpeaking(author, reader) {
  const worker = process.env.TEST_SPEECH_WORKER_BIN;
  if (!worker) return;
  const base = new URL(author.url()).origin;
  await author.goto(new URL("/pt-BR/speaking", base).href);
  await author.getByRole("heading", {level: 1, name: "Exercícios gravados", exact: true}).waitFor();
  assert.equal(await author.locator('[data-nav="study"][aria-current="true"]').count(), 1);
  assert.equal(await author.locator('script[src="/speaking.js"]').count(), 1, "only the recorder script loads");

  await author.getByLabel("O que você vai apresentar?").fill("NetworkPolicy em 30 segundos");
  // A tiny WAV header stands in for a recording; the loopback model ignores the audio.
  const wav = Buffer.from("RIFF$\u0000\u0000\u0000WAVEfmt ", "latin1");
  await author.locator('input[name="audio"]').setInputFiles({name: "fala.wav", mimeType: "audio/wav", buffer: wav});
  await author.getByLabel(/Concordo em enviar esta gravação à OpenAI/).check();
  await author.getByRole("button", {name: "Analisar minha fala"}).click();
  await author.getByText("Aguardando transcrição").waitFor();
  const recordingUrl = author.url();

  execFileSync(worker, ["--once"], {
    env: {...process.env, DATABASE_URL: process.env.TEST_SPEECH_WORKER_DATABASE_URL,
      SPEECH_OPENAI_ORIGIN: process.env.TEST_SPEECH_MODEL_ORIGIN, MATRIX_AI_API_KEY: "sk-test-0123456789abcdefghij"},
    stdio: "pipe",
  });
  const logged = readFileSync(process.env.TEST_SPEECH_MODEL_LOG, "utf8").trim().split("\n").map(JSON.parse);
  assert.equal(logged.at(-1).language, "pt", "the language follows the talk");

  await author.reload();
  await author.getByRole("heading", {name: "O que treinar"}).waitFor();
  assert.match(await author.locator(".speak-coach").textContent(), /Troque “então”/);
  assert.match(await author.locator(".speak-coach").textContent(), /Encurte as pausas longas/);
  assert.match(await author.locator(".speak-fillers").textContent(), /“né” ×10/);
  assert.match(await author.locator(".speak-transcript").textContent(), /seleciona o pod/);

  assert.equal((await reader.request.get(recordingUrl, {failOnStatusCode: false})).status(), 404, "recordings are private");

  await (await import("./screens.mjs")).captureScreen(author, "speaking", recordingUrl);
  await author.getByRole("button", {name: "Apagar esta gravação"}).click();
  await author.getByText("Nenhuma gravação ainda.").waitFor();
}
