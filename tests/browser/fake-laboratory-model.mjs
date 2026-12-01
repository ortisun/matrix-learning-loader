// Deterministic loopback stand-in for a pinned local Ollama model. It serves the
// manifest pin and one fixed structured proposal, and records each request so
// the drill can confirm the lesson arrived as data in the user message.
import http from "node:http";

const [model, digest, logPath] = process.argv.slice(2);
if (!model || !/^[0-9a-f]{64}$/.test(digest ?? "") || !logPath) {
  console.error("usage: fake-laboratory-model.mjs model digest log");
  process.exit(2);
}
const {appendFileSync} = await import("node:fs");

const proposal = {
  title: "Confirme o pacote de política aprovado",
  context: "Antes de uma mudança, a equipe exportou duas cópias de um pacote de política de rede.",
  candidates: [
    {name: "policy-a.yaml", text: "kind: NetworkPolicy\nmetadata:\n  name: deny-all\nversion: 1\n"},
    {name: "policy-b.yaml", text: "kind: NetworkPolicy\nmetadata:\n  name: deny-all\nversion: 2\n"},
  ],
  reference: "policy-b.yaml",
};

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
      appendFileSync(logPath, JSON.stringify({
        system: parsed.messages?.[0]?.content,
        user: parsed.messages?.[1]?.content,
        schema: parsed.format,
      }) + "\n");
      response.end(JSON.stringify({
        model,
        created_at: new Date().toISOString(),
        message: {role: "assistant", content: JSON.stringify(proposal)},
        done: true,
        done_reason: "stop",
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
