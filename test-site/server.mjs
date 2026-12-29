// Sitio de prueba: node test-site/server.mjs [puerto]
import http from "node:http";
import { readFileSync } from "node:fs";
const port = Number(process.argv[2] ?? 4599);
http.createServer((req, res) => {
  const { pathname } = new URL(req.url, "http://x");
  const json = (code, data) => { res.writeHead(code, { "content-type": "application/json" }); res.end(JSON.stringify(data)); };
  if (pathname === "/") {
    // X-Frame-Options comprueba que el visor no depende de un iframe.
    res.writeHead(200, { "content-type": "text/html; charset=utf-8", "x-frame-options": "DENY", "set-cookie": "sesion=abc; HttpOnly; Path=/" });
    return res.end(readFileSync(new URL("index.html", import.meta.url)));
  }
  if (pathname === "/api/ok") return json(200, { ok: true, items: [{ id: 1, nombre: "Café" }, { id: 2, nombre: "Té" }] });
  if (pathname === "/api/error") return json(500, { error: "fallo interno" });
  if (pathname === "/api/redirect") { res.writeHead(302, { location: "/api/ok" }); return res.end(); }
  if (pathname === "/api/echo") { let body = ""; req.on("data", (c) => (body += c)); return req.on("end", () => json(201, { recibido: JSON.parse(body) })); }
  json(404, { error: "no existe" });
}).listen(port, "127.0.0.1", () => console.log(`http://localhost:${port}`));
