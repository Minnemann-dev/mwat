// Sitio de prueba: node test-site/server.mjs [puerto]
import http from "node:http";
import { readFileSync } from "node:fs";
const port = Number(process.argv[2] ?? 4599);
const page = (name) => readFileSync(new URL(name, import.meta.url));
const TYPES = { css: "text/css", js: "text/javascript", svg: "image/svg+xml" };
const NAMES = { ana: "Ana", luis: "Luis" };

http.createServer(async (req, res) => {
  const url = new URL(req.url, "http://x");
  const send = (code, type, body, headers = {}) => { res.writeHead(code, { "content-type": type, ...headers }); res.end(body); };
  const json = (code, data, headers) => send(code, "application/json", JSON.stringify(data), headers);
  const html = (name, headers) => send(200, "text/html; charset=utf-8", page(name), headers);
  const account = /(?:^|; )cuenta=(\w+)/.exec(req.headers.cookie ?? "")?.[1];
  // ?ms=300 retrasa cualquier respuesta; ?kb=50 la rellena.
  await new Promise((ok) => setTimeout(ok, Number(url.searchParams.get("ms") ?? 0)));
  const filler = "x".repeat(1000 * Number(url.searchParams.get("kb") ?? 0));

  switch (url.pathname) {
    // X-Frame-Options comprueba que el visor no depende de un iframe.
    case "/": return html("index.html", { "x-frame-options": "DENY", "set-cookie": "sesion=abc; HttpOnly; Path=/" });
    case "/cuenta": return html("cuenta.html");
    case "/carga": return html("carga.html");
    case "/permisos": return html("permisos.html");
    case "/controles": return html("controles.html");
    case "/dificil": return html("dificil.html");
    case "/cafe": return html("cafe.html");
    case "/aviso": return send(200, "text/html; charset=utf-8", "<title>Aviso</title><script>alert('Bienvenido')</script><h1>Hola</h1>");
    case "/entrar": return json(200, { ok: true }, { "set-cookie": [`cuenta=${url.searchParams.get("quien")}; HttpOnly; SameSite=Lax; Path=/`, "recordar=si; Max-Age=86400; Path=/cuenta"] });
    case "/api/yo": return account in NAMES ? json(200, { nombre: NAMES[account] }) : json(401, { error: "sin sesión" });
    case "/api/ok": return json(200, { ok: true, items: [{ id: 1, nombre: "Café" }, { id: 2, nombre: "Té" }] });
    case "/api/error": return json(500, { error: "fallo interno" });
    case "/api/redirect": return send(302, "text/plain", "", { location: "/api/ok" });
    case "/api/echo": { let body = ""; for await (const part of req) body += part; return json(201, { recibido: JSON.parse(body) }); }
  }
  const asset = /^\/recurso\.(css|js|svg)$/.exec(url.pathname)?.[1];
  if (asset === "svg") return send(200, TYPES.svg, `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 2"><rect width="4" height="2" fill="#7fb7be"/></svg><!--${filler}-->`, { "cache-control": "max-age=600" });
  if (asset) return send(200, TYPES[asset], `/*${filler}*/`, { "cache-control": "max-age=600" });
  json(404, { error: "no existe" });
}).listen(port, "127.0.0.1", () => console.log(`http://localhost:${port}`));
