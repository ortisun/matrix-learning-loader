// Deterministic loopback stand-in for OpenAI audio transcription. It checks
// the multipart request asks for whisper-1 with word timestamps, records the
// request size, and returns a fixed Portuguese talk with fillers and one long
// pause.
import http from "node:http";
import {appendFileSync} from "node:fs";

const [logPath] = process.argv.slice(2);
if (!logPath) {
  console.error("usage: fake-transcription.mjs log");
  process.exit(2);
}

function talk() {
  const words = [];
  let clock = 0;
  const say = (text, step) => {
    for (const word of text.split(" ")) {
      words.push({word, start: Number(clock.toFixed(2)), end: Number((clock + step * 0.8).toFixed(2))});
      clock += step;
    }
  };
  say(Array(10).fill("então a política né seleciona o pod").join(" "), 0.3);
  clock += 4;
  say(Array(4).fill("e libera o tráfego permitido").join(" "), 0.45);
  return {text: words.map(word => word.word).join(" "), duration: Number((clock + 0.5).toFixed(2)), words};
}

const server = http.createServer((request, response) => {
  const chunks = [];
  request.on("data", chunk => chunks.push(chunk));
  request.on("end", () => {
    const body = Buffer.concat(chunks).toString("latin1");
    response.setHeader("content-type", "application/json");
    if (request.method === "POST" && request.url === "/v1/audio/transcriptions"
      && /multipart\/form-data; boundary=/.test(request.headers["content-type"] ?? "")
      && body.includes('name="model"\r\n\r\nwhisper-1')
      && body.includes('name="timestamp_granularities[]"\r\n\r\nword')
      && body.includes('name="file"; filename="recording.')) {
      appendFileSync(logPath, JSON.stringify({bytes: chunks.reduce((sum, chunk) => sum + chunk.length, 0),
        language: /name="language"\r\n\r\n(\w+)/.exec(body)?.[1]}) + "\n");
      response.end(JSON.stringify({task: "transcribe", language: "portuguese", ...talk()}));
      return;
    }
    response.statusCode = 400;
    response.end("{}");
  });
});

server.listen(0, "127.0.0.1", () => {
  console.log(`http://127.0.0.1:${server.address().port}/v1/`);
});
