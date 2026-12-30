// La ventana del inspector: APIs, consola y datos guardados del sitio de un teléfono.
// Lo que viene del sitio se escribe siempre como texto: nunca se interpreta como HTML.
import { applyLook, el, isDark, paintIcons, PREFS, system } from "./look.js";
import { time, weight } from "./format.js";

const { invoke } = window.__TAURI__.core;
// El `listen` global recibe los eventos de todos los teléfonos; este, solo los propios.
const webview = window.__TAURI__.webview.getCurrentWebview();
const native = window.__TAURI__.window.getCurrentWindow();
const $ = (id) => document.getElementById(id);
const LIMIT = 1000;
let phone = {}; // el teléfono al que pertenece

// --- Peticiones --------------------------------------------------------------

const entries = new Map();
const rows = new Map();
let picked = null;
let part = "response";

const KINDS = { Document: "HTML", Stylesheet: "CSS", Script: "JavaScript", Image: "Imagen", Font: "Fuente", Other: "Otro" };
const failed = (e) => !!e.error || e.status >= 400;
const isApi = (e) => ["Fetch", "XHR", "EventSource", "WebSocket"].includes(e.kind);
const statusText = (e) => (e.status ? String(e.status) : e.error ? "Falló" : "…");
const statusClass = (e) => (failed(e) ? "fail" : e.status >= 300 ? "redirect" : e.status ? "ok" : "");

/** Sin el dominio cuando es el de la propia página. */
function shortUrl(url) {
  try {
    const u = new URL(url);
    const own = phone.address && new URL(phone.address).host === u.host;
    return (own ? "" : u.host) + u.pathname + u.search;
  } catch { return url; }
}

function visible(e) {
  const kind = $("kind").value;
  if (kind === "api" ? !isApi(e) : kind === "error" ? !failed(e) : kind !== "all" && e.kind !== kind) return false;
  const query = $("search").value.trim().toLowerCase();
  return !query || `${e.method} ${e.url} ${e.status ?? ""}`.toLowerCase().includes(query);
}

function count() {
  const shown = [...rows.values()].filter((row) => !row.hidden).length;
  $("count").textContent = shown === entries.size ? shown : `${shown} de ${entries.size}`;
  $("empty").hidden = shown > 0;
  $("empty").textContent = entries.size && ($("search").value || $("kind").value !== "api")
    ? "Ninguna petición coincide con el filtro." : "Aún no hay llamadas a APIs. Aparecerán aquí cuando el sitio las haga.";
}

function put(e) {
  entries.set(e.key, e);
  let row = rows.get(e.key);
  if (!row) {
    row = el("tr", { onclick: () => pick(e.key) });
    rows.set(e.key, row);
    $("rows").append(row);
    if (rows.size > LIMIT) {
      const oldest = rows.keys().next().value;
      rows.get(oldest).remove();
      rows.delete(oldest);
      entries.delete(oldest);
    }
  }
  row.replaceChildren(
    el("td", { className: statusClass(e) }, statusText(e)), el("td", {}, e.method), el("td", { title: e.url }, shortUrl(e.url)),
    el("td", {}, KINDS[e.kind] ?? e.kind), el("td", {}, e.fromCache ? "caché" : e.size == null ? "" : weight(e.size)), el("td", {}, e.duration == null ? "…" : time(e.duration)),
  );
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

/** Pasa a la petición visible anterior o siguiente. */
function step(by) {
  const shown = [...rows].filter(([, row]) => !row.hidden);
  if (!shown.length) return;
  const at = shown.findIndex(([key]) => key === picked);
  const [key, row] = shown[Math.min(shown.length - 1, Math.max(0, at < 0 ? 0 : at + by))];
  pick(key);
  row.scrollIntoView({ block: "nearest" });
}

/** Colorea JSON con nodos de texto. */
function jsonView(text) {
  let data;
  try { data = JSON.stringify(JSON.parse(text), null, 2); } catch { return el("pre", {}, text); }
  // Con respuestas enormes, colorear bloquearía la ventana.
  if (data.length > 300_000) return el("pre", {}, data);
  const pre = el("pre");
  const token = /("(?:\\.|[^"\\])*")(\s*:)?|\b(?:true|false|null)\b|-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?/g;
  let last = 0;
  for (const m of data.matchAll(token)) {
    pre.append(data.slice(last, m.index), el("span", { className: m[1] ? (m[2] ? "k" : "s") : "n" }, m[1] ?? m[0]), m[2] ?? "");
    last = m.index + m[0].length;
  }
  pre.append(data.slice(last));
  return pre;
}

const pairs = (list) => el("dl", { className: "pairs mono" }, ...list.flatMap(([name, value]) => [el("dt", {}, name), el("dd", {}, String(value))]));
const note = (text) => el("p", { className: "empty" }, text);

async function headersPart(e) {
  const block = (title, headers) => [el("h3", {}, title), pairs(Object.entries(headers ?? {}))];
  return [...block("De la respuesta", e.responseHeaders), ...block("De la petición", e.requestHeaders)];
}

async function payloadPart(e) {
  const nodes = [];
  const query = [...new URL(e.url).searchParams];
  if (query.length) nodes.push(el("h3", {}, "Parámetros de la URL"), pairs(query));
  if (e.hasBody) nodes.push(el("h3", {}, "Cuerpo"), jsonView((await invoke("request_body", { key: e.key })) ?? ""));
  return nodes.length ? nodes : [note("Esta petición no envió datos.")];
}

async function responsePart(e) {
  if (e.duration == null) return [note("Esperando la respuesta…")];
  let answer;
  try { answer = await invoke("response_body", { key: e.key }); } catch {
    return [note(e.error ? `La petición falló: ${e.error}` : "El contenido ya no está disponible: se descarta al abrir otra página.")];
  }
  const { body, base64Encoded } = answer;
  if (!body) return [note("La respuesta no tiene contenido.")];
  if (!base64Encoded) return [jsonView(body)];
  return [e.mime.startsWith("image/") ? el("img", { src: `data:${e.mime};base64,${body}`, alt: "" }) : note(`Contenido binario (${e.mime}).`)];
}

const PARTS = { response: responsePart, payload: payloadPart, headers: headersPart };
let turn = 0;
async function showPart() {
  const e = entries.get(picked);
  if (!e) return;
  const mine = ++turn;
  for (const b of $("parts").children) b.setAttribute("aria-selected", b.dataset.part === part);
  const facts = [e.duration != null && time(e.duration), e.size != null && weight(e.size), e.wallTime && new Date(e.wallTime * 1000).toLocaleTimeString("es")];
  $("target").replaceChildren(el("b", {}, e.method), ` ${e.url}`,
    el("small", {}, el("b", { className: statusClass(e) }, e.status ? `${e.status} ${e.statusText}`.trim() : e.error ?? "En curso"), ` · ${facts.filter(Boolean).join(" · ")}`));
  const nodes = await PARTS[part](e).catch(() => [note("No se pudo leer.")]);
  if (mine === turn) $("part").replaceChildren(...nodes);
}

const copy = (button, get) => async () => {
  const label = (button.dataset.label ??= button.textContent);
  try { await navigator.clipboard.writeText(await get()); button.textContent = "Copiado"; } catch { button.textContent = "No se pudo"; }
  setTimeout(() => (button.textContent = label), 1200);
};
$("curl").onclick = copy($("curl"), () => invoke("as_curl", { key: picked }));
$("copy").onclick = copy($("copy"), () => $("part").innerText);
$("leave").onclick = () => pick(null);
for (const b of $("parts").children) b.onclick = () => { part = b.dataset.part; showPart(); };
$("search").oninput = refilter;
$("kind").onchange = refilter;
$("list").onkeydown = (e) => {
  const by = { ArrowDown: 1, ArrowUp: -1 }[e.key];
  if (by) { e.preventDefault(); step(by); }
};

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
  const line = el("div", { className: item.level }, el("span", {}, ({ input: "› ", result: "‹ " }[item.level] ?? "") + text));
  if (item.source) {
    const file = shortUrl(item.source);
    line.append(el("small", { title: item.source }, `${file.split("/").pop() || file}${item.line != null ? `:${item.line + 1}` : ""}`));
  }
  const log = $("log");
  const atEnd = log.scrollHeight - log.scrollTop - log.clientHeight < 40;
  log.append(line);
  if (log.childElementCount > LIMIT) log.firstElementChild.remove();
  if (atEnd || item.level === "input") log.scrollTop = log.scrollHeight;
  if (item.level === "error") { errors++; $("errors").hidden = false; $("errors").textContent = errors; }
}

const typed = [];
let at = 0;
$("run").onsubmit = async (e) => {
  e.preventDefault();
  const code = $("code").value.trim();
  if (!code) return;
  typed.push(code);
  at = typed.length;
  $("code").value = "";
  try { await invoke("evaluate", { code }); } catch (error) { addLog({ key: `e${Date.now()}`, level: "error", text: String(error) }); }
};
$("code").onkeydown = (e) => {
  const by = { ArrowUp: -1, ArrowDown: 1 }[e.key];
  if (!by) return;
  e.preventDefault();
  at = Math.min(typed.length, Math.max(0, at + by));
  $("code").value = typed[at] ?? "";
};

// --- Datos guardados ---------------------------------------------------------

async function showStorage() {
  try {
    const s = await invoke("storage");
    const cookies = (s.cookies ?? []).map((c) => [c.name, [c.value, c.domain + c.path, c.httpOnly && "HttpOnly", c.secure && "Secure", c.sameSite && `SameSite=${c.sameSite}`].filter(Boolean).join(" · ")]);
    $("stores").replaceChildren(...[["Cookies", cookies], ["localStorage", s.local ?? []], ["sessionStorage", s.session ?? []]].flatMap(([name, list]) => [
      el("h3", {}, name, el("small", {}, list.length || "")), list.length ? pairs(list) : el("p", {}, "Vacío"),
    ]));
  } catch (e) { $("stores").replaceChildren(note(String(e))); }
}

// --- Ventana -----------------------------------------------------------------

const tabs = [...document.querySelectorAll("[data-tab]")];
const open = (name) => {
  for (const b of tabs) { b.setAttribute("aria-selected", b.dataset.tab === name); $(b.dataset.tab).hidden = b.dataset.tab !== name; }
  if (name === "storage") showStorage();
  if (name === "console") { $("log").scrollTop = $("log").scrollHeight; $("code").focus(); }
};
for (const b of tabs) b.onclick = () => open(b.dataset.tab);

$("devtools").onclick = () => invoke("open_devtools");
$("clear").onclick = () => invoke("inspector_clear");
$("preserve").onchange = (e) => invoke("inspector_options", { preserve: e.target.checked });
$("pin").onclick = () => {
  const onTop = $("pin").getAttribute("aria-pressed") !== "true";
  $("pin").setAttribute("aria-pressed", onTop);
  invoke("inspector_options", { onTop });
};
$("minimize").onclick = () => native.minimize();
$("maximize").onclick = () => native.toggleMaximize();
$("close").onclick = () => native.close();
addEventListener("keydown", (e) => { if (e.key === "Escape" && picked != null) pick(null); });
addEventListener("contextmenu", (e) => { if (!getSelection().toString() && !e.target.matches("input")) e.preventDefault(); });

const look = { phones: [], prefs: PREFS, glass: true };
function restyle(change) {
  Object.assign(look, change);
  phone = look.phones.find((p) => p.id === look.id) ?? {};
  const prefs = { ...PREFS, ...look.prefs };
  applyLook(phone.tone, prefs, look.glass);
  if (look.glass) invoke("inspector_glass", { dark: isDark(prefs) });
  $("name").textContent = phone.name ?? "";
}
system.addEventListener("change", () => restyle({}));

function clear() {
  pick(null);
  entries.clear(); rows.clear(); logged.clear();
  $("rows").replaceChildren(); $("log").replaceChildren();
  errors = 0; $("errors").hidden = true;
  count();
}

paintIcons();
// Primero se escucha y después se pide lo acumulado; las claves evitan duplicados.
await Promise.all([
  webview.listen("net", ({ payload }) => {
    const before = entries.get(payload.key);
    put(payload);
    count();
    if (payload.key === picked && (before?.duration == null || part === "headers")) showPart();
  }),
  webview.listen("console", ({ payload }) => addLog(payload)),
  webview.listen("cleared", () => { clear(); if (!$("storage").hidden) setTimeout(showStorage, 600); }),
  webview.listen("phones", ({ payload }) => restyle({ phones: payload })),
  webview.listen("prefs", ({ payload }) => restyle({ prefs: payload })),
  webview.listen("glass", ({ payload }) => restyle({ glass: payload })),
]);
const start = await invoke("inspector_boot");
restyle(start);
$("preserve").checked = start.preserve;
for (const e of start.entries) if (!entries.has(e.key)) put(e);
for (const c of start.console) addLog(c);
count();
