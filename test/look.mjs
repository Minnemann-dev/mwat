// Contraste mínimo de 4,5:1 en el texto (3:1 en iconos), en todos los tonos, temas y
// transparencias, sobre fondos extremos.
// Usa el CSS de la app en un Edge sin ventana: node test/look.mjs [-v]
import { execFile } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import http from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const TYPES = { html: "text/html", css: "text/css", js: "text/javascript", woff2: "font/woff2" };
const server = http.createServer((req, res) => {
  try {
    const body = readFileSync(join(root, new URL(req.url, "http://x").pathname));
    res.writeHead(200, { "content-type": TYPES[req.url.split(".").pop()] ?? "text/plain" }).end(body);
  } catch { res.writeHead(404).end(); }
}).listen(0, "127.0.0.1");
await new Promise((ok) => server.once("listening", ok));

const profile = mkdtempSync(join(tmpdir(), "movilview-look-"));
const edge = join(process.env["ProgramFiles(x86)"], "Microsoft/Edge/Application/msedge.exe");
const url = `http://127.0.0.1:${server.address().port}/test/look.html`;
const args = ["--headless=new", "--disable-gpu", "--no-first-run", `--user-data-dir=${profile}`, "--virtual-time-budget=20000", "--dump-dom", url];
const html = await new Promise((ok, fail) => execFile(edge, args, { maxBuffer: 1e8 }, (e, out) => (e ? fail(e) : ok(out))));
server.close();
try { rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }); } catch {}

const found = /<pre id="out">(\{.*?\})<\/pre>/s.exec(html);
if (!found) throw Error("La página de prueba no terminó");
const worst = Object.entries(JSON.parse(found[1].replaceAll("&amp;", "&"))).sort((a, b) => a[1].value / a[1].min - b[1].value / b[1].min);
const low = worst.filter(([, w]) => w.value < w.min);
for (const [name, w] of process.argv.includes("-v") ? worst.slice(0, 20) : low) console.log(`${w.value.toFixed(2)}:1  ${name}  (tono ${w.tone}, transparencia ${w.clear}, fondo ${w.back})`);
console.log(`${worst.length} combinaciones de texto y superficie; la más justa, ${worst[0][1].value.toFixed(2)}:1${low.length ? `; ${low.length} por debajo del mínimo` : ""}`);
process.exit(low.length ? 1 : 0);
