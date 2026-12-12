// Deterministic loopback stand-in for pinned local Ollama models. It serves
// the manifest pin, grades every essay criterion the schema names with half
// of its points, answers conversation partner turns and topic explanations, and records each
// request so the drill can check that the answer arrived as data in the user
// message.
import http from "node:http";
import {appendFileSync} from "node:fs";

const [model, digest, logPath] = process.argv.slice(2);
if (!model || !/^[0-9a-f]{64}$/.test(digest ?? "") || !logPath) {
  console.error("usage: fake-essay-model.mjs model digest log");
  process.exit(2);
}

const server = http.createServer((request, response) => {
  let body = "";
  request.setEncoding("utf8");
  request.on("data", chunk => { body += chunk; });
  request.on("end", () => {
    response.setHeader("content-type", "application/json");
    if (request.method === "GET" && request.url === "/api/tags") {
      response.end(JSON.stringify({models: [{name: model, model, digest}]}));
      return;
    }
    if (request.method === "POST" && request.url === "/api/chat") {
      const parsed = JSON.parse(body);
      const user = JSON.parse(parsed.messages[1].content);
      appendFileSync(logPath, JSON.stringify({system: parsed.messages[0].content, user}) + "\n");
      if (typeof user.lesson === "string" && typeof user.style === "string") {
        // ADR 0033: explain the lesson as a four-step flow.
        const explanation = {
          title: `Outro jeito: ${user.lesson_title}`,
          paragraphs: ["Pense no tópico como uma sequência de decisões.", "Cada passo depende do anterior."],
          steps: [1, 2, 3, 4].map(n => ({label: `Passo ${n}`, detail: `O que acontece no passo ${n}.`})),
          check: "Qual passo vem antes do último?",
        };
        response.end(JSON.stringify({
          model, created_at: new Date().toISOString(),
          message: {role: "assistant", content: JSON.stringify(explanation)}, done: true, done_reason: "stop",
        }));
        return;
      }
      if (typeof user.learner_last_message === "string") {
        // ADR 0027: answer as the conversation partner, correcting "I has".
        const wrong = user.learner_last_message.includes("I has");
        const reply = {
          reply: `Turn ${user.conversation.length + 1}: thanks, tell me more.`,
          reply_translation: `Fala ${user.conversation.length + 1}: obrigado, conte mais.`,
          correction: {has_error: wrong, original: wrong ? "I has" : "", corrected: wrong ? "I have" : "",
            explanation: wrong ? "Com I, use have." : ""},
          vocabulary: [{term: "rollout", meaning: "implantação gradual"}],
        };
        response.end(JSON.stringify({
          model, created_at: new Date().toISOString(),
          message: {role: "assistant", content: JSON.stringify(reply)}, done: true, done_reason: "stop",
        }));
        return;
      }
      const grade = {
        criteria: user.criteria.map(criterion => ({
          id: criterion.id, score: criterion.points / 2, comment: `Metade dos pontos em ${criterion.id}.`,
        })),
        summary: "Correção de teste determinística.",
      };
      response.end(JSON.stringify({
        model, created_at: new Date().toISOString(),
        message: {role: "assistant", content: JSON.stringify(grade)}, done: true, done_reason: "stop",
      }));
      return;
    }
    response.statusCode = 404;
    response.end("{}");
  });
});

server.listen(0, "127.0.0.1", () => {
  console.log(`http://127.0.0.1:${server.address().port}/`);
});
