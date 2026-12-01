// Loopback reverse proxy for the browser drill. Application routes and the
// gateway share an origin while running in separate processes.
import { readFileSync } from "node:fs";
import http from "node:http";
import net from "node:net";

const configuration = process.argv[2];
const controlPath = process.argv[3];
const terminalPath = "/lab-terminal/ws";
const host = "127.0.0.1";
const tunnels = new Set();

function upstreamPort(name) {
  const port = JSON.parse(readFileSync(configuration, "utf8"))[name];
  if (!Number.isInteger(port) || port < 1 || port > 65535) {
    throw new Error("Invalid local upstream port");
  }
  return port;
}

const server = http.createServer((request, response) => {
  let port;
  try {
    port = upstreamPort("application");
  } catch {
    response.writeHead(503).end();
    return;
  }
  const downstream = http.request({
    host, port, method: request.method, path: request.url, headers: request.headers,
  }, upstream => {
    response.writeHead(upstream.statusCode, upstream.headers);
    upstream.pipe(response);
  });
  downstream.on("error", () => {
    if (response.headersSent) response.destroy();
    else response.writeHead(502).end();
  });
  response.on("close", () => downstream.destroy());
  request.pipe(downstream);
});

server.on("upgrade", (request, browser, firstBytes) => {
  if (request.method !== "GET" || request.url.split("?")[0] !== terminalPath) {
    browser.end("HTTP/1.1 404 Not Found\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
    return;
  }
  let port;
  try {
    port = upstreamPort("gateway");
  } catch {
    browser.end("HTTP/1.1 503 Service Unavailable\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
    return;
  }
  const gateway = net.connect({ host, port });
  const tunnel = { browser, gateway };
  tunnels.add(tunnel);
  gateway.once("connect", () => {
    let handshake = `GET ${request.url} HTTP/1.1\r\n`;
    for (let index = 0; index < request.rawHeaders.length; index += 2) {
      const name = request.rawHeaders[index];
      if (["cookie", "authorization", "proxy-authorization"].includes(name.toLowerCase())) continue;
      handshake += `${name}: ${request.rawHeaders[index + 1]}\r\n`;
    }
    gateway.write(handshake + "\r\n");
    if (firstBytes.length > 0) gateway.write(firstBytes);
    browser.pipe(gateway);
    gateway.pipe(browser);
  });
  gateway.on("error", () => browser.destroy());
  browser.on("error", () => gateway.destroy());
  function closeTunnel() {
    tunnels.delete(tunnel);
    browser.destroy();
    gateway.destroy();
  }
  gateway.on("close", closeTunnel);
  browser.on("close", closeTunnel);
});

// The private test socket interrupts the only live upgrade without injecting
// WebSocket frames or exposing a command endpoint on the HTTP origin.
const control = net.createServer(client => {
  if (tunnels.size !== 1) {
    client.end("0\n");
    return;
  }
  const [{ browser, gateway }] = tunnels;
  browser.destroy();
  gateway.destroy();
  client.end("1\n");
});
control.listen(controlPath, () => {
  server.listen(0, host, () => console.log(`Listening on ${host}:${server.address().port}`));
});
