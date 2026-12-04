// Deterministic loopback stand-in for a pinned local Ollama grading model.
// It serves the manifest pin and grades every criterion the schema names with
// half of its points, recording each request so the drill can check that the
// answer arrived as data in the user message.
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
