// Todo lo que viene del sitio se escribe con textContent: nunca se interpreta como HTML.
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);
const LIMIT = 1000;

const setTheme = () => {
  const { theme } = JSON.parse(localStorage.getItem("settings") ?? "{}");
  document.documentElement.dataset.theme = theme ?? (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light");
};
setTheme();
addEventListener("storage", setTheme);

function el(tag, text, cls) {
  const node = document.createElement(tag);
  if (text != null) node.textContent = text;
  if (cls) node.className = cls;
  return node;
}

// --- Red ---------------------------------------------------------------------

const entries = new Map();
const rows = new Map();
let picked = null;
let part = "response";

const failed = (e) => !!e.error || e.status >= 400;
const isApi = (e) => ["Fetch", "XHR", "EventSource", "WebSocket"].includes(e.kind);
const size = (n) => (n == null ? "" : n < 1000 ? `${n} B` : n < 1e6 ? `${(n / 1000).toFixed(1)} kB` : `${(n / 1e6).toFixed(1)} MB`);
const time = (n) => (n == null ? "" : n < 1000 ? `${Math.round(n)} ms` : `${(n / 1000).toFixed(2)} s`);

function statusText(e) {
  if (e.status) return String(e.status);
  return e.error ? "Falló" : "…";
}
function statusClass(e) {
  if (failed(e)) return "fail";
  return e.status >= 300 ? "redirect" : e.status ? "ok" : "";
}

function visible(e) {
  const kind = $("kind").value;
  if (kind === "api" ? !isApi(e) : kind === "error" ? !failed(e) : kind !== "all" && e.kind !== kind) return false;
  const q = $("search").value.trim().toLowerCase();
  return !q || `${e.method} ${e.url} ${e.status ?? ""}`.toLowerCase().includes(q);
}

function count() {
  let shown = 0;
  for (const row of rows.values()) if (!row.hidden) shown++;
  $("count").textContent = shown === entries.size ? shown : `${shown} de ${entries.size}`;
  $("empty").hidden = shown > 0;
}

function shortUrl(url) {
  try { const u = new URL(url); return u.host + u.pathname + u.search; } catch { return url; }
}

function put(e) {
  entries.set(e.key, e);
  let row = rows.get(e.key);
  if (!row) {
    row = el("tr");
    row.onclick = () => pick(e.key);
    rows.set(e.key, row);
    $("rows").append(row);
    if (rows.size > LIMIT) {
      const oldest = rows.keys().next().value;
      rows.get(oldest).remove();
      rows.delete(oldest);
      entries.delete(oldest);
    }
  }
  const url = el("td", shortUrl(e.url));
  url.title = e.url;
  row.replaceChildren(
    el("td", statusText(e), statusClass(e)), el("td", e.method), url, el("td", e.kind),
    el("td", e.fromCache ? "caché" : size(e.size)), el("td", time(e.duration)),
  );
  row.classList.toggle("bad", failed(e));
  row.classList.toggle("picked", e.key === picked);
  row.hidden = !visible(e);
}

function refilter() {
  for (const [key, row] of rows) row.hidden = !visible(entries.get(key));
  count();
}

function pick(key) {
  rows.get(picked)?.classList.remove("picked");
  picked = key;
  rows.get(key)?.classList.add("picked");
  $("detail").hidden = key == null;
  document.querySelector(".split").classList.toggle("open", key != null);
  if (key != null) showPart();
}

/** Colorea JSON con nodos de texto. */
function jsonView(text) {
  const pre = el("pre");
  let data;
  try { data = JSON.stringify(JSON.parse(text), null, 2); } catch { pre.textContent = text; return pre; }
  // Con respuestas enormes, colorear bloquearía la ventana.
  if (data.length > 300_000) { pre.textContent = data; return pre; }
  const token = /("(?:\\.|[^"\\])*")(\s*:)?|\b(?:true|false|null)\b|-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?/g;
  let last = 0;
  for (const m of data.matchAll(token)) {
    pre.append(data.slice(last, m.index));
    pre.append(el("span", m[1] ?? m[0], m[1] ? (m[2] ? "k" : "s") : "n"));
    if (m[2]) pre.append(m[2]);
    last = m.index + m[0].length;
  }
  pre.append(data.slice(last));
  return pre;
}

function pairs(object) {
  const list = el("dl", null, "pairs mono");
  for (const [k, v] of Array.isArray(object) ? object : Object.entries(object ?? {})) list.append(el("dt", k), el("dd", v));
  return list;
}

let turn = 0;
async function showPart() {
  const e = entries.get(picked);
  if (!e) return;
  const mine = ++turn;
  for (const b of $("parts").children) b.setAttribute("aria-selected", b.dataset.part === part);
  const summary = [e.status && `${e.status} ${e.statusText}`.trim(), e.error, time(e.duration), size(e.size)].filter(Boolean).join(" · ");
  $("target").replaceChildren(el("strong", `${e.method} `), e.url, el("br"), el("span", summary, statusClass(e)));
  let nodes = [];
  if (part === "headers") {
    nodes = [el("h3", "Respuesta"), pairs(e.responseHeaders), el("h3", "Petición"), pairs(e.requestHeaders)];
  } else if (part === "payload") {
    let query = [];
    try { query = [...new URL(e.url).searchParams]; } catch {}
    if (query.length) nodes.push(el("h3", "Parámetros de la URL"), pairs(query));
    if (e.hasBody) {
      try {
        const body = await invoke("request_body", { key: e.key });
        nodes.push(el("h3", "Cuerpo"), jsonView(body ?? ""));
      } catch { nodes.push(el("p", "No se pudo leer el cuerpo enviado.", "empty")); }
    }
    if (!nodes.length) nodes = [el("p", "Esta petición no envió datos.", "empty")];
  } else if (e.duration == null) {
    nodes = [el("p", "Esperando la respuesta…", "empty")];
  } else {
    try {
      const { body, base64Encoded } = await invoke("response_body", { key: e.key });
      if (!body) nodes = [el("p", "La respuesta no tiene contenido.", "empty")];
      else if (base64Encoded && e.mime.startsWith("image/")) {
        const image = el("img");
        image.src = `data:${e.mime};base64,${body}`;
        nodes = [image];
      } else if (base64Encoded) nodes = [el("p", `Contenido binario (${e.mime}).`, "empty")];
      else nodes = [jsonView(body)];
    } catch {
      nodes = [el("p", e.error ? `La petición falló: ${e.error}` : "El contenido ya no está disponible. Se descarta al navegar a otra página.", "empty")];
    }
  }
  if (mine === turn) $("part").replaceChildren(...nodes);
}

const flash = (button, text) => {
  const label = button.dataset.label ??= button.textContent;
  button.textContent = text;
  setTimeout(() => (button.textContent = label), 1200);
};
const copy = (button, get) => async () => {
  try { await navigator.clipboard.writeText(await get()); flash(button, "Copiado"); } catch { flash(button, "No se pudo copiar"); }
};
$("curl").onclick = copy($("curl"), () => invoke("as_curl", { key: picked }));
$("copy").onclick = copy($("copy"), () => $("part").innerText);
$("close").onclick = () => pick(null);
$("parts").onclick = (e) => { if (e.target.dataset.part) { part = e.target.dataset.part; showPart(); } };
$("search").oninput = refilter;
$("kind").onchange = refilter;

// --- Consola -----------------------------------------------------------------

let errors = 0;
const logged = new Set();

function preview(p) {
  const prop = (x) => (x.type === "string" ? JSON.stringify(x.value) : x.valuePreview ? preview(x.valuePreview) : x.value ?? x.type);
  const more = p.overflow ? ", …" : "";
  if (p.subtype === "array") return `[${p.properties.map(prop).join(", ")}${more}]`;
  if (p.entries) return `${p.description} {${p.entries.map((x) => (x.key ? `${preview(x.key)} => ` : "") + preview(x.value)).join(", ")}${more}}`;
  if (p.type !== "object" || p.subtype) return p.description ?? String(p.type);
  const name = p.description && p.description !== "Object" ? `${p.description} ` : "";
  return `${name}{${p.properties.map((x) => `${x.name}: ${prop(x)}`).join(", ")}${more}}`;
}

function argText(a, quote) {
  if (a.type === "string") return quote ? JSON.stringify(a.value) : a.value;
  if (a.subtype === "error") return a.description;
  if (a.preview) return preview(a.preview);
  if ("value" in a) return String(a.value);
  return a.unserializableValue ?? a.description ?? a.type;
}

function addLog(item) {
  if (logged.has(item.key)) return;
  logged.add(item.key);
  const text = item.text ?? (item.args ?? []).map((a) => argText(a, item.level === "result")).join(" ");
  const line = el("div", null, item.level);
  const prefix = { input: "› ", result: "‹ " }[item.level] ?? "";
  line.append(el("span", prefix + text));
  if (item.source) {
    const from = el("small", `${shortUrl(item.source).split("/").pop() || shortUrl(item.source)}${item.line != null ? `:${item.line + 1}` : ""}`);
    from.title = item.source;
    line.append(from);
  }
  const log = $("log");
  const atEnd = log.scrollHeight - log.scrollTop - log.clientHeight < 40;
  log.append(line);
  if (log.childElementCount > LIMIT) log.firstElementChild.remove();
  if (atEnd || item.level === "input") log.scrollTop = log.scrollHeight;
  if (item.level === "error") { errors++; $("errors").hidden = false; $("errors").textContent = errors; }
}

const history = [];
let cursor = 0;
$("run").onsubmit = async (e) => {
  e.preventDefault();
  const code = $("code").value.trim();
  if (!code) return;
  history.push(code);
  cursor = history.length;
  $("code").value = "";
  try { await invoke("evaluate", { code }); } catch (error) { addLog({ key: `e${Date.now()}`, level: "error", text: String(error) }); }
};
$("code").onkeydown = (e) => {
  const step = { ArrowUp: -1, ArrowDown: 1 }[e.key];
  if (!step) return;
  e.preventDefault();
  cursor = Math.min(history.length, Math.max(0, cursor + step));
  $("code").value = history[cursor] ?? "";
};

// --- Storage -----------------------------------------------------------------

async function showStorage() {
  try {
    const s = await invoke("storage");
    const cookies = (s.cookies ?? []).map((c) => [c.name, [c.value, c.domain + c.path, c.httpOnly && "HttpOnly", c.secure && "Secure", c.sameSite && `SameSite=${c.sameSite}`].filter(Boolean).join(" · ")]);
    const nodes = [["localStorage", s.local ?? []], ["sessionStorage", s.session ?? []], ["Cookies", cookies]].flatMap(([name, list]) => [
      el("h3", `${name} (${list.length})`), list.length ? pairs(list) : el("p", "Vacío", "mono"),
    ]);
    $("stores").replaceChildren(...nodes);
  } catch (e) { $("stores").replaceChildren(el("p", String(e), "empty")); }
}
$("refresh").onclick = showStorage;

// --- General -----------------------------------------------------------------

function clearAll() {
  pick(null);
  entries.clear(); rows.clear(); logged.clear();
  $("rows").replaceChildren(); $("log").replaceChildren();
  errors = 0; $("errors").hidden = true;
  count();
}

for (const tab of document.querySelectorAll("[data-tab]")) {
  tab.onclick = () => {
    for (const other of document.querySelectorAll("[data-tab]")) {
      other.setAttribute("aria-selected", other === tab);
      $(other.dataset.tab).hidden = other !== tab;
    }
    if (tab.dataset.tab === "storage") showStorage();
    if (tab.dataset.tab === "console") { $("log").scrollTop = $("log").scrollHeight; $("code").focus(); }
  };
}
$("devtools").onclick = () => invoke("open_devtools");
$("clear").onclick = () => invoke("inspector_clear");
$("preserve").onchange = (e) => invoke("inspector_options", { preserve: e.target.checked });
$("pin").onchange = (e) => invoke("inspector_options", { onTop: e.target.checked });

// Primero se escucha y después se pide lo acumulado; las claves evitan duplicados.
await listen("net", ({ payload }) => {
  const before = entries.get(payload.key);
  put(payload);
  count();
  if (payload.key === picked && (before?.duration == null || part === "headers")) showPart();
});
await listen("console", ({ payload }) => addLog(payload));
await listen("cleared", clearAll);
const snapshot = await invoke("inspector_snapshot");
$("preserve").checked = snapshot.preserve;
for (const e of snapshot.entries) if (!entries.has(e.key)) put(e);
for (const c of snapshot.console) addLog(c);
count();
