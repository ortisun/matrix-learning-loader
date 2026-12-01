// Local development reverse proxy. The browser terminal needs the application
// and the terminal gateway on one origin, so this listener forwards HTTP to the
// application and upgrades /lab-terminal/ws to the gateway.
import http from "node:http";
import net from "node:net";

const [listenPort, applicationPort, gatewayPort] = process.argv.slice(2).map(Number);
for (const port of [listenPort, applicationPort, gatewayPort]) {
  if (!Number.isInteger(port) || port < 1 || port > 65535) {
    console.error("usage: proxy.mjs LISTEN_PORT APPLICATION_PORT GATEWAY_PORT");
    process.exit(2);
  }
}
const host = "127.0.0.1";
const terminalPath = "/lab-terminal/ws";

const server = http.createServer((request, response) => {
  const upstream = http.request({
    host, port: applicationPort, method: request.method, path: request.url, headers: request.headers,
  }, reply => {
    response.writeHead(reply.statusCode, reply.headers);
    reply.pipe(response);
  });
  upstream.on("error", () => {
    if (response.headersSent) response.destroy();
    else response.writeHead(502).end("Application unavailable");
  });
  response.on("close", () => upstream.destroy());
  request.pipe(upstream);
});

server.on("upgrade", (request, browser, head) => {
  if (new URL(request.url, "http://localhost").pathname !== terminalPath) {
    browser.destroy();
    return;
  }
  const gateway = net.connect(gatewayPort, host, () => {
    const lines = [`${request.method} ${request.url} HTTP/${request.httpVersion}`];
    for (let index = 0; index < request.rawHeaders.length; index += 2) {
      lines.push(`${request.rawHeaders[index]}: ${request.rawHeaders[index + 1]}`);
    }
    gateway.write(lines.join("\r\n") + "\r\n\r\n");
    if (head.length) gateway.write(head);
    gateway.pipe(browser);
    browser.pipe(gateway);
  });
  gateway.on("error", () => browser.destroy());
  browser.on("error", () => gateway.destroy());
  gateway.on("close", () => browser.destroy());
  browser.on("close", () => gateway.destroy());
});

server.listen(listenPort, host, () => console.log(`Listening on http://localhost:${listenPort}`));
