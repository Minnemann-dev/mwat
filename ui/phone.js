// El teléfono: estado, posición de todo, navegación y lo que se muestra en su pantalla.
import { cutoutSvg, frameSvg, geometry, screenPath } from "./frame.js";
import { applyLook, el, icon, isDark, nextTone, paintIcons, PREFS, system } from "./look.js";
import { bounds, fitScale, grow, MARGIN, plan, windowSize } from "./plan.js";
import { mountCards } from "./cards.js";
import { abandon, mountLive, produce, sharpness, skin } from "./film.js";
import * as sheets from "./sheets.js";

const { invoke } = window.__TAURI__.core;
// El `listen` global recibe los eventos de todos los teléfonos; este, solo los propios.
const webview = window.__TAURI__.webview.getCurrentWebview();
const native = window.__TAURI__.window.getCurrentWindow();
const $ = (id) => document.getElementById(id);
const body = document.body.classList;
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const calm = matchMedia("(prefers-reduced-motion: reduce)");
const fade = () => (calm.matches ? 0 : 180);

const start = await invoke("boot");

const app = {
  id: start.id, phones: start.phones, glass: start.glass, watching: start.watching, onTop: start.record.onTop,
  prefs: { ...PREFS, ...start.prefs },
  view: { device: "iphone-16-pro", landscape: false, full: false, zoom: "fit", custom: { width: 390, height: 780, dpr: 3 }, gps: { mode: "real", at: "" }, ...start.record.view },
  devices: [],
  network: "online",
  permits: [], // permisos ya decididos del sitio abierto
  url: "",
  shown: "", // dirección de la página a la vista; `url` puede ser la que se está abriendo
  loaded: false, // hay una página a la vista
  open: false, // tarjetas desplegadas
  shared: start.shared, // toques y texto se repiten en los demás teléfonos
  scale: 1,
};
const customDevice = () => ({ id: "custom", name: "A medida", os: "custom", cutout: "none", radius: 18, status: 0, model: "", body: "#5a5d66", ...app.view.custom });
app.devices = [...start.devices, customDevice()];
const current = () => app.devices.find((d) => d.id === app.view.device) ?? app.devices[0];
const mine = () => app.phones.find((p) => p.id === app.id) ?? start.record;
const hostOf = (url) => { try { return new URL(url).host; } catch { return ""; } };

const save = () => invoke("save", { view: app.view, onTop: app.onTop });
const savePrefs = () => invoke("save_prefs", { prefs: app.prefs });
const attempt = (work) => async (...args) => {
  try { return await work(...args); } catch (e) { say(String(e), true); }
};

// --- Posición ----------------------------------------------------------------

let work; // área útil de la pantalla
let win; // tamaño de la ventana y centro del teléfono
let covered = true; // el sitio está oculto detrás de una imagen o de una hoja
let turning = false; // girando: no hay cristal a la vista
let rotating = false; // desde que se pide girar hasta que termina
let toasting = false;
let filming = null; // desde cuándo se graba y si lo pidió el usuario: el sitio se dibuja oculto y aquí se ve una copia
let agent = null; // qué hace la IA que está usando este teléfono
let stopped = start.stopped; // el usuario detuvo a la IA
let lit = false; // la cápsula cuenta alguna de esas cosas

async function measure() {
  const s = await invoke("screen");
  const k = devicePixelRatio;
  const next = { x: s.x / k, y: s.y / k, w: s.w / k, h: s.h / k };
  const same = work && next.w === work.w && next.h === work.h;
  work = next;
  return !same;
}

const put = (node, r) => { for (const [side, key] of [["left", "x"], ["top", "y"], ["width", "w"], ["height", "h"]]) node.style[side] = `${r[key]}px`; };
const px = (n) => Math.round(n * devicePixelRatio);
const area = ({ x, y, w, h, r = 0 }) => ({ x: px(x), y: px(y), w: px(x + w) - px(x), h: px(y + h) - px(y), r: px(r) });

/** Zona del sitio en la ventana y lo que se recorta de ella. */
function siteAreas(d, g, phone) {
  const k = phone.w / g.totalW;
  const site = { x: phone.x + (g.mx + g.site.x) * k, y: phone.y + (g.my + g.site.y) * k, w: g.site.w * k, h: g.site.h * k };
  const inside = (r) => ({ x: px((r.x - g.site.x) * k), y: px((r.y - g.site.y) * k), w: px(r.w * k), h: px(r.h * k), r: px(r.r * k) });
  const holes = g.controls || !g.hole ? [] : [inside(g.hole)];
  if (!$("dialog").hidden) {
    const { x, y, width: w, height: h } = $("dialog").getBoundingClientRect();
    holes.push(area({ x: x - site.x, y: y - site.y, w, h, r: 24 }));
  }
  if (filming) {
    const sharp = sharpness(d, g.site);
    return { site: { ...area(site), w: Math.round(g.site.w * sharp), h: Math.round(g.site.h * sharp) }, clip: null, holes: [], sharp, zoom: 1 };
  }
  // El navegador nunca dibuja más allá del tamaño simulado: agrandada, la página saldría cortada.
  // Por encima del 100 % se le da el doble de densidad, o lo que haga falta, y se reduce desde ahí. Tiene
  // que ser un entero: con decimales, la página a veces cree medir un píxel de más.
  const real = area(site);
  const sharp = k > 1 ? Math.ceil(real.w / g.site.w) : null;
  return { sharp, zoom: real.w / (sharp ?? devicePixelRatio) / g.site.w, site: real, clip: covered ? null : inside({ x: 0, y: 0, w: g.W, h: g.H, r: d.radius }), holes };
}

function compute() {
  const d = current();
  const { landscape, full, zoom } = app.view;
  app.scale = zoom === "fit" ? fitScale(d, work) : zoom;
  const natural = (id) => { $(id).style.maxHeight = "none"; return $(id).offsetHeight; };
  $("tag").style.width = "";
  win = windowSize(app.devices, work, zoom === "fit" ? [] : [[d, zoom]]);
  const p = plan({ d, landscape, scale: app.scale, work, win, left: natural("left"), right: natural("right"), tag: $("tag").offsetWidth });
  return { d, g: geometry(d, landscape, full), p };
}

const clock = () => { const now = new Date(); return `${now.getHours()}:${String(now.getMinutes()).padStart(2, "0")}`; };
const frameOptions = () => ({ landscape: app.view.landscape, full: app.view.full, dark: isDark(app.prefs), host: hostOf(app.url), time: clock() });

let noted = "";
/** Cuenta a la grabación qué aspecto tiene el teléfono, si cambió. */
function noteLook() {
  const { landscape, full, dark, host } = frameOptions();
  const event = { device: current(), landscape, full, dark, host, name: mine().name, tone: mine().tone };
  const key = JSON.stringify(event);
  if (key === noted) return;
  noted = key;
  invoke("film_note", { kind: "look", event });
}

let drawn = "";
function draw() {
  const { d, g, p } = compute();
  const k = p.phone.w / g.totalW;
  const on = (r) => ({ x: r.x * k, y: r.y * k, w: r.w * k, h: r.h * k });
  const options = frameOptions();
  const key = JSON.stringify([d, options]);
  if (key !== drawn) {
    drawn = key;
    $("frame").innerHTML = frameSvg(d, g, options);
    $("cutout").setAttribute("viewBox", `0 0 ${g.W} ${g.H}`);
    $("cutout").innerHTML = cutoutSvg(d, g, options.landscape);
  }
  put($("phone"), p.phone);
  $("phone").style.setProperty("--round", `${g.outer * k}px`);
  $("phone").style.setProperty("--edge", `${g.edge * k}px`);
  put($("screen"), on({ x: g.mx, y: g.my, w: g.W, h: g.H }));
  $("screen").style.borderRadius = `${d.radius * k}px`;
  $("screen").classList.toggle("empty", !app.loaded);
  put($("still"), on(g.site));
  put($("live"), on(g.site));
  if (filming) noteLook();
  for (const [id, { y, h }] of [["side-address", g.keys[0]], ["side-cards", g.keys[1]]]) {
    const height = Math.max(40, h * k);
    $(id).style.top = `${(y + h / 2) * k - height / 2}px`;
    $(id).style.height = `${height}px`;
  }

  const at = g.controls;
  const button = (c, w = 44) => c && { x: c.x - w / 2, y: c.y - 19, w, h: 38 };
  const zones = at && { address: { ...at.pill, w: at.pill.w - 42 }, reload: { ...at.pill, x: at.pill.x + at.pill.w - 42, w: 42 }, back: button(at.back), forward: button(at.forward) };
  for (const name of ["address", "reload", "back", "forward"]) {
    $(`zone-${name}`).hidden = !zones?.[name];
    if (zones?.[name]) put($(`zone-${name}`), on(zones[name]));
  }
  $("progress").hidden = !at;
  if (at) { $("progress").style.top = `${(at.pill.y + at.pill.h - 3) * k}px`; $("progress").style.left = `${at.pill.x * k}px`; }
  const notch = d.cutout === "none" ? 0 : d.status * k;
  $("sheet").style.setProperty("--top", `${options.landscape ? 14 : Math.max(d.status * k + 10, 18)}px`);
  $("sheet").style.paddingLeft = options.landscape && notch ? `${notch + 12}px` : "";

  put($("tag"), p.tag);
  put($("bar"), p.bar);
  put($("toast"), p.bar);
  for (const side of ["left", "right"]) {
    put($(side), p[side]);
    $(side).style.height = "";
    $(side).style.maxHeight = `${p.limit}px`;
  }
  cards.refresh();
  return { d, g, p };
}

/** Piezas de cristal a la vista. El nombre permite que cambien de tamaño sin parpadear. */
function panes(open = app.open) {
  if (turning) return [];
  const rect = (node) => { const { x, y, width: w, height: h } = node.getBoundingClientRect(); return { x, y, w, h, r: Math.min(h / 2, node.classList.contains("card") ? 26 : 99) }; };
  const list = open ? [...document.querySelectorAll(".card")].map((c) => [c.id, rect(c)]) : [];
  list.push(["tag", rect($("tag"))]);
  if (open || toasting) list.push(["bottom", rect($("bar"))]);
  return list;
}

async function pass({ ms, slide, sweep }) {
  const { d, g, p } = sweep ? compute() : draw();
  const list = panes();
  const show = [p.phone, ...list.map(([, r]) => r)];
  if (sweep) {
    // Al girar, el teléfono barre un círculo.
    const size = Math.hypot(p.phone.w, p.phone.h);
    show.push({ x: win.cx - size / 2, y: win.cy - size / 2, w: size, h: size, r: size / 2 }, ...sweep);
  }
  const { sharp, zoom, ...areas } = siteAreas(d, g, p.phone);
  if (sharp !== density) {
    // Una página detenida por un aviso no contesta.
    spot = await Promise.race([invoke("scrolled").catch(() => null), sleep(400)]) ?? null;
    await invoke("density", { scale: density = sharp });
    resharpened = true;
  }
  await invoke("arrange", {
    layout: {
      size: [px(win.W), px(win.H)], center: [px(win.cx), px(win.cy)], bounds: area(bounds(show.slice(0, list.length + 1))),
      show: show.map((r) => area(grow(r, MARGIN))), panes: app.glass ? list.map(([id, r]) => ({ id, area: area(r) })) : [],
      dark: isDark(app.prefs), ms, slide, ...areas,
    },
  });
  // Una página colgada no contesta: no debe detener la interfaz.
  await Promise.race([applyView(d, g, zoom), sleep(1200)]);
}

let applied = "";
let resharpened = false;
let spot = null; // hasta dónde estaba desplazada la página antes de cambiar la densidad
let density = null; // píxeles por cada píxel CSS al grabar o agrandar; si no, los del monitor
async function applyView(d, g, zoom) {
  const view = {
    width: g.site.w, height: g.site.h, screenWidth: g.W, screenHeight: g.H, dpr: d.dpr, zoom,
    landscape: app.view.landscape, dark: isDark(app.prefs), os: d.os, model: d.model, insets: g.safe,
  };
  const key = JSON.stringify(view);
  if (key === applied && !resharpened) return;
  // Tras cambiar la densidad, el navegador a veces sigue dibujando con la escala de antes. Pedirle lo
  // mismo no hace nada: hay que pasar por otro valor.
  if (resharpened) await invoke("apply_view", { view: { ...view, zoom: zoom * 0.99 } });
  resharpened = false;
  await invoke("apply_view", { view });
  applied = key;
  if (spot) { const to = spot; spot = null; await invoke("scrolled", { to }).catch(() => {}); }
}

let running = null;
let queued = null;
/** Recoloca todo. Si llegan más peticiones mientras tanto, se hace una sola pasada más. */
function layout({ ms = 0, slide = false, sweep = null } = {}) {
  if (running) {
    queued = { ms: Math.max(ms, queued?.ms ?? 0), slide: slide || !!queued?.slide, sweep: sweep ?? queued?.sweep };
    return running;
  }
  running = (async () => {
    for (let job = { ms, slide, sweep }; job; ) {
      queued = null;
      await pass(job);
      job = queued;
    }
  })().catch((e) => console.error(e)).finally(() => (running = null));
  return running;
}

// --- Tarjetas ----------------------------------------------------------------

async function toggle(open = !app.open) {
  if (open === app.open || rotating) return;
  app.open = open;
  const title = open ? "Cerrar las opciones (F9)" : "Mostrar las opciones (F9)";
  $("side-cards").title = $("side-cards").ariaLabel = title;
  $("side-cards").replaceChildren(icon(open ? "x" : "sliders-horizontal"));
  if (open) {
    await layout({ ms: fade(), slide: true });
    if (!app.open) return;
    body.add("open");
    cards.poll();
  } else {
    body.remove("open");
    invoke("dissolve", { keep: panes().map(([id]) => id), ms: fade() });
    await sleep(fade());
    if (app.open) return;
    await layout({ slide: true });
  }
}

let toastTimer;
function say(text, bad = false) {
  const toast = $("toast");
  toast.replaceChildren(...(bad ? [icon("triangle-alert")] : []), el("span", { title: text }, text));
  toast.hidden = false;
  $("bar").style.visibility = "hidden";
  toasting = true;
  layout({ ms: fade() });
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => {
    toast.hidden = true;
    $("bar").style.visibility = "";
    toasting = false;
    layout();
  }, bad ? 7000 : 4000);
}

/** Cambia vista o dispositivo y lo recuerda. */
async function set(change) {
  Object.assign(app.view, change);
  save();
  await layout({ slide: true });
}

// --- Cápsula: la IA y la grabación -------------------------------------------

/** Pone al día la cápsula: qué hace la IA, cuánto se lleva grabado y el botón que corresponda. */
async function status() {
  const busy = !!(stopped || agent || filming);
  $("task").hidden = !(stopped || agent);
  $("doing").textContent = $("doing").title = stopped ? "IA detenida" : agent?.doing ?? "";
  $("tape").hidden = !filming;
  if (filming) { const s = Math.floor((Date.now() - filming.since) / 1000); $("tape").textContent = `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`; }
  if (busy) $("halt").textContent = stopped ? "Reanudar" : filming?.byHand && !agent ? "Terminar" : "Detener";
  if (busy === lit) return;
  lit = busy;
  $("tag").classList.toggle("busy", lit);
  $("halt").hidden = !lit;
  await layout({ ms: fade() });
}
let quiet;
webview.listen("agent", ({ payload: { doing, who } }) => {
  clearTimeout(quiet);
  if (doing) agent = { doing, who };
  // Entre una acción y la siguiente, piensa: si la cápsula se fuera y volviera, no se podría pulsar.
  else quiet = setTimeout(() => {
    if (agent) agent.doing = agent.who;
    status();
    quiet = setTimeout(() => { agent = null; status(); }, 20000);
  }, 1200);
  status();
});
webview.listen("agent-stopped", ({ payload }) => { stopped = payload; agent = null; clearTimeout(quiet); status(); });
setInterval(() => filming && status(), 500);
$("halt").onclick = attempt(async () => {
  if (stopped) await invoke("agent_stop", { on: false });
  else if (agent || !filming?.byHand) await invoke("agent_stop", { on: true });
  else await actions.record();
});

let follow = () => {}; // quién quiere saber cómo va el montaje
const showVideo = () => show("video", {
  save: (options) => invoke("film_export", { options }), cancel: abandon, reveal: () => invoke("film_reveal"), follow: (f) => (follow = f), close: hide,
});

// --- Pantalla del teléfono ---------------------------------------------------

/** Sustituye el sitio por una imagen suya: por encima de un sitio no se puede dibujar. */
async function cover() {
  if (covered) return;
  if (filming) { covered = true; return; }
  const image = $("still");
  const shot = await Promise.race([invoke("freeze"), sleep(500)]).catch(() => null);
  if (shot) {
    image.src = `data:image/jpeg;base64,${shot}`;
    await image.decode().catch(() => {});
  }
  image.hidden = !shot;
  // Sin imagen, la hoja translúcida dejaría ver el escritorio.
  $("screen").classList.toggle("blank", !shot);
  covered = true;
  await layout();
}
async function uncover() {
  if (!app.loaded) return;
  covered = false;
  await layout();
  $("still").hidden = true;
}

let sheet = null;
async function show(name, options = {}) {
  sheet = name;
  if (name !== "waiting") await cover();
  if (sheet !== name) return;
  const close = app.loaded ? hide : null;
  const { nodes, focus } = sheets[name]({ close, ...options });
  $("sheet").replaceChildren(...nodes.filter(Boolean));
  $("sheet").hidden = false;
  $("sheet").scrollTop = 0;
  if (focus) {
    await invoke("focus", { site: false });
    focus();
  }
}
async function hide() {
  if (!sheet) return;
  if (!app.loaded) return showAddress();
  sheet = null;
  await uncover();
  if (sheet) return;
  $("sheet").hidden = true;
  invoke("focus", { site: true });
}

const showAddress = (options = {}) => show("address", { value: app.url, recent: app.prefs.recent, go: (address) => go(address, true), ...options });

/** `share`: la pidió el usuario, y los teléfonos que comparten toques también deben abrirla. */
async function go(address, share = false) {
  const url = await invoke("navigate", { address, share });
  app.url = url;
  app.prefs.recent = [url, ...app.prefs.recent.filter((u) => u !== url)].slice(0, 12);
  savePrefs();
  $("url").value = sheets.short(url);
  if (app.loaded) hide();
  else show("waiting", { host: hostOf(url), cancel: () => showAddress() });
  layout();
}

webview.listen("url", ({ payload }) => {
  app.url = app.shown = payload;
  readPermits();
  if (document.activeElement !== $("url")) $("url").value = sheets.short(payload);
  if (app.loaded) return void layout();
  app.loaded = true;
  hide();
});
/** Explica por qué no se pudo abrir una página. */
function trouble(url, reason) {
  const host = hostOf(url);
  if (app.network === "offline") return "Estás simulando estar sin red.";
  if (reason.includes("INTERNET_DISCONNECTED")) return "Este equipo no tiene conexión.";
  if (reason.includes("CERT_")) return `El certificado de ${host} no es válido.`;
  if (reason.includes("NAME_NOT_RESOLVED")) return `No existe ${host}. Revisa la dirección.`;
  if (reason.includes("SSL_")) return `${host} no responde por https. Prueba con http.`;
  return `No responde ${host}. ¿Está encendido el servidor?`;
}
webview.listen("unreachable", ({ payload: { url, reason } }) => {
  app.loaded = false;
  covered = true;
  $("still").hidden = true;
  showAddress({ value: url, error: trouble(url, reason) });
});
/** Dibuja lo que pregunta la página: alert(), confirm(), prompt() o un permiso. */
async function question(asked) {
  const { title, text, value, accept, refuse } = sheets.wording(asked);
  const leaving = asked.kind === "leave", permit = !!asked.permission;
  const always = permit && el("input", { type: "checkbox", className: "switch", role: "switch" });
  const input = value !== undefined && el("input", { value, ariaLabel: text });
  const answer = (accept) => {
    if (leaving && !accept) { app.url = app.shown; $("url").value = sheets.short(app.url); }
    invoke("answer_dialog", { reply: { accept, text: input ? input.value : "", remember: !!always?.checked } }).then(() => permit && readPermits());
  };
  const yes = el("button", { className: "main" }, accept);
  const no = refuse && el("button", { type: "button", onclick: () => answer(false) }, refuse);
  $("dialog").replaceChildren(...[
    el("strong", {}, title),
    permit ? el("label", { className: "row" }, el("span", {}, "No volver a preguntar"), always) : el("p", {}, text),
    input, el("div", { className: "buttons" }, ...[no, yes].filter(Boolean)),
  ].filter(Boolean));
  $("dialog").onsubmit = (e) => { e.preventDefault(); answer(true); };
  $("dialog").onkeydown = (e) => { if (e.key === "Escape") { e.stopPropagation(); answer(false); } };
  $("dialog").hidden = false;
  await layout();
  await invoke("focus", { site: false });
  if (input) input.select(); else yes.focus();
}
webview.listen("dialog", ({ payload }) => {
  if (payload) return void question(payload);
  $("dialog").hidden = true;
  layout();
  if (!sheet) invoke("focus", { site: true });
});
webview.listen("loading", ({ payload }) => body.toggle("loading", payload));
webview.listen("share", ({ payload }) => { app.shared = payload; layout(); });
webview.listen("notice", ({ payload }) => say(payload, true));
webview.listen("auto-reloaded", () => say("Recargado al guardar"));

// --- Permisos ----------------------------------------------------------------

async function readPermits() {
  app.permits = (await invoke("permissions")).decisions;
  cards.refresh();
}
async function locate(gps) {
  app.view.gps = gps;
  save();
  await invoke("set_location", { gps: { mode: gps.mode, ...sheets.coordinates(gps.at) } });
  cards.refresh();
}
/** Cambia un permiso del sitio abierto; sin `kind`, vuelve a preguntarlos todos. */
async function decide(kind, state) {
  for (const k of kind ? [kind] : Object.keys(sheets.PERMISSIONS)) await invoke("set_permission", { kind: k, state: state ?? "ask" });
  await readPermits();
  if (!kind) showPermits();
}
/** Si el navegador deja que la página pida ubicación, cámara y demás. */
const isSecure = (url) => { try { const { protocol, hostname } = new URL(url); return protocol === "https:" || /^(.+\.)?localhost$|^127\.|^\[::1\]$/.test(hostname); } catch { return null; } };
function showPermits() {
  if (!app.loaded) return say("Abre primero una página", true);
  return show("permissions", {
    host: hostOf(app.url), secure: isSecure(app.url), decisions: app.permits, gps: app.view.gps, decide: attempt(decide), locate: attempt(locate),
    reload: async () => { await hide(); actions.reload(); },
  });
}

// --- Girar -------------------------------------------------------------------

async function rotate() {
  if (rotating) return;
  rotating = true;
  try { await (calm.matches ? set({ landscape: !app.view.landscape }) : spinAround()); } finally { rotating = false; }
}

async function spinAround() {
  const { landscape } = app.view;
  await cover();
  const before = panes().map(([, r]) => r);
  turning = true;
  body.add("turning");
  body.remove("open");
  invoke("dissolve", { keep: [], ms: 120 });
  app.view.landscape = !landscape;
  save();
  // La página se recoloca oculta mientras el teléfono gira.
  const ready = layout({ sweep: before });
  const spin = $("phone").animate([{ rotate: "0deg" }, { rotate: `${landscape ? 90 : -90}deg` }], { duration: 360, easing: "cubic-bezier(.4,.05,.15,1)", fill: "forwards" });
  await Promise.all([spin.finished, ready]);
  spin.cancel();
  turning = false;
  body.remove("turning");
  if (sheet) await layout({ ms: fade(), slide: true });
  else await uncover().then(() => layout({ ms: fade(), slide: true }));
  if (app.open) body.add("open");
}

// --- Captura -----------------------------------------------------------------

const load = (src) => new Promise((ok, fail) => {
  const image = new Image();
  image.onload = () => ok(image);
  image.onerror = () => fail("No se pudo componer la captura");
  image.src = src;
});

export async function compose() {
  const d = current();
  const { landscape, full } = app.view;
  const g = geometry(d, landscape, full);
  const shot = await load(`data:image/png;base64,${await invoke("capture")}`);
  const canvas = await skin(d, g, d.dpr, frameOptions());
  const c = canvas.getContext("2d");
  c.scale(d.dpr, d.dpr);
  c.translate(g.mx, g.my);
  c.clip(screenPath(d, g, full), "evenodd");
  c.drawImage(shot, g.site.x, g.site.y, g.site.w, g.site.h);
  return canvas;
}

const stamp = () => new Date().toLocaleString("sv").replace(/[ :]/g, "-");
const png = (canvas) => canvas.toDataURL("image/png").split(",")[1];

async function capture() {
  if (!app.loaded) return say("Abre primero una página", true);
  const path = await invoke("save_png", { data: png(await compose()), name: `${current().id}-${stamp()}.png` });
  if (path) say(`Captura guardada: ${path.split(/[\\/]/).pop()}`);
}

// --- Acciones ----------------------------------------------------------------

/** Lo que se hace con el tamaño de uno, se hace con todos. */
const grouped = () => app.prefs.group && app.phones.filter((p) => p.open).length > 1;
const zoomBy = (step) => grouped() ? invoke("group_zoom", { step }) : set({ zoom: Math.min(1.5, Math.max(0.4, Math.round((app.scale + step * 0.1) * 10) / 10)) });
const actions = {
  address: () => (sheet === "address" ? hide() : showAddress()),
  cards: () => toggle(),
  rotate,
  capture,
  full: () => set({ full: !app.view.full }),
  back: () => invoke("history_go", { delta: -1 }),
  forward: () => invoke("history_go", { delta: 1 }),
  reload: () => app.url && invoke("reload", { hard: false, share: true }),
  "reload-hard": () => app.url && invoke("reload", { hard: true, share: true }),
  inspector: () => invoke("open_inspector"),
  devtools: () => invoke("open_devtools"),
  bigger: () => zoomBy(1),
  smaller: () => zoomBy(-1),
  fit: () => (grouped() ? actions["fit-all"]() : set({ zoom: "fit" })),
  align: () => invoke("group_align", { fit: false }),
  "fit-all": () => invoke("group_align", { fit: true }),
  share: (on) => invoke("share", { on }),
  unshare: () => invoke("share", { on: false }),
  "minimize-all": () => invoke("group_minimize"),
  close: () => native.close(),
  clone: () => show("clone", {
    phones: app.phones, host: app.loaded ? hostOf(app.url) : "", close: hide,
    run: async (options) => { await invoke("clone_phone", { ...options, width: px($("phone").offsetWidth) }); hide(); },
  }),
  /** El sitio cambió de user agent o densidad, que solo se aplican del todo al recargar. */
  async device(id) {
    await set({ device: id });
    if (app.loaded) await invoke("reload", { hard: false, share: false });
  },
  async custom(size) {
    app.view.custom = size;
    app.devices[app.devices.length - 1] = customDevice();
    await set({});
  },
  onTop(value) { app.onTop = value; return save(); },
  prefs(change) { Object.assign(app.prefs, change); savePrefs(); },
  tone: (tone) => invoke("edit_phone", { id: app.id, name: mine().name, tone }),
  async network(profile) { await invoke("set_network", { profile }); app.network = profile; cards.refresh(); },
  async watch() {
    if (app.watching) { await invoke("watch_stop"); app.watching = null; }
    else app.watching = await invoke("watch_pick");
    layout();
  },
  permissions: () => (sheet === "permissions" ? hide() : showPermits()),
  async record() {
    if (filming) { await invoke("record", { on: false }); return showVideo(); }
    if (!app.loaded) return say("Abre primero una página", true);
    if (sheet) await hide();
    await toggle(false);
    await invoke("record", { on: true });
  },
  async connect() {
    if (sheet === "connect") return hide();
    await show("connect", {
      status: await invoke("connect_status"), wsl: (name = null, on = false) => invoke("connect_wsl", { name, on }), code: (on) => invoke("connect_code", { on }), desktop: () => invoke("connect_desktop"),
      copy: (text) => navigator.clipboard.writeText(text), close: hide,
    });
  },
  open: (id) => invoke("open_phone", { id }),
  edit: (phone) => show("edit", { phone, close: hide, run: async (o) => { await invoke("edit_phone", { id: phone.id, ...o }); hide(); } }),
  remove: (phone) => show("remove", { phone, close: hide, run: async () => { await invoke("delete_phone", { id: phone.id }); hide(); } }),
};
for (const [name, work] of Object.entries(actions)) actions[name] = attempt(work);

webview.listen("action", ({ payload }) => actions[payload]());
document.addEventListener("click", (e) => {
  const button = e.target.closest("[data-do]");
  if (button) actions[button.dataset.do]();
});
/** El nombre se cambia ahí mismo: Enter o salir lo guarda, Escape lo deja como estaba. */
function rename() {
  if (!$("rename").hidden) return;
  $("rename").value = mine().name;
  $("rename").hidden = false;
  $("tag").classList.add("naming");
  layout();
  invoke("focus", { site: false }).then(() => $("rename").select());
}
const renamed = attempt(async (keep) => {
  if ($("rename").hidden) return;
  const name = $("rename").value.trim();
  $("rename").hidden = true;
  $("tag").classList.remove("naming");
  if (keep && name && name !== mine().name) {
    $("name").textContent = name;
    await invoke("edit_phone", { id: app.id, name, tone: mine().tone }).catch((e) => { restyle(); throw e; });
  }
  await layout();
});
let grabbed; // al arrastrar el teléfono por el nombre no se quiere cambiarlo
$("name").onmousedown = (e) => (grabbed = [e.screenX, e.screenY]);
$("name").onclick = (e) => Math.hypot(e.screenX - grabbed[0], e.screenY - grabbed[1]) < 4 && rename();
$("name").onkeydown = (e) => { if (e.key === "Enter" || e.key === "F2") { e.preventDefault(); rename(); } };
$("rename").onblur = () => renamed(true);
$("rename").onkeydown = (e) => {
  if (e.key !== "Enter" && e.key !== "Escape") return;
  e.preventDefault(); e.stopPropagation();
  renamed(e.key === "Enter");
};
$("minimize").onclick = () => native.minimize();
$("bar").onsubmit = attempt(async (e) => { e.preventDefault(); $("url").blur(); await go($("url").value, true); });
$("url").onfocus = () => { $("url").value = app.url; $("url").select(); };
$("url").onblur = () => { $("url").value = sheets.short(app.url); };
addEventListener("keydown", (e) => {
  if (e.key !== "Escape") return;
  if (document.activeElement === $("url")) $("url").blur();
  else if (sheet && app.loaded) hide();
  else toggle(false);
});
addEventListener("mousedown", (e) => {
  // Las piezas del marco son SVG y no tienen `clientWidth`.
  const onScrollbar = e.target.clientWidth > 0 && e.offsetX > e.target.clientWidth;
  if (e.button === 0 && !onScrollbar && !e.target.closest("button, input, label, #live")) invoke("drag");
});
addEventListener("contextmenu", (e) => {
  if (e.target.matches("input")) return;
  e.preventDefault();
  if (e.target.closest("#phone")) toggle();
});

// --- Control por IA ----------------------------------------------------------

/** Lo que `agent` pide a la interfaz. A diferencia de `actions`, los fallos llegan a quien llama. */
const control = {
  state() {
    const { id, name, width, height, dpr } = current();
    const { landscape, full, gps } = app.view;
    const { site } = geometry(current(), landscape, full);
    return {
      device: { id, name, width, height, dpr }, landscape, full, gps, area: [site.w, site.h], dark: isDark(app.prefs), network: app.network, watching: app.watching,
      loaded: app.loaded, secure: isSecure(app.url), nextTone: nextTone(app.phones), wide: px($("phone").offsetWidth),
    };
  },
  /** Lo que mide el teléfono al 100 %, en píxeles de la pantalla, y a qué tamaño está. */
  extent() {
    const { totalW, totalH } = geometry(current(), app.view.landscape, app.view.full);
    return { w: totalW * devicePixelRatio, h: totalH * devicePixelRatio, scale: app.scale, ratio: devicePixelRatio };
  },
  /** Cambia de tamaño y va al sitio que ya se le dio. */
  async resize(zoom, close) {
    while (rotating) await sleep(20);
    if (close) await toggle(false);
    await set({ zoom });
  },
  /** Deja el sitio a la vista. Devuelve si hay una página abierta. */
  async ready() {
    while (rotating) await sleep(20);
    if (sheet && app.loaded) await hide();
    await running;
    return app.loaded;
  },
  go: (address) => go(address),
  locate,
  permits: readPermits,
  stamp,
  produce: (options) => produce(options, (done) => {
    follow(done);
    if (agent && sheet !== "video") { agent.doing = `Prepara el video · ${Math.round(done * 100)} %`; status(); }
  }),
  abandon,
  /** La página con su teléfono, a tamaño completo y reducida. */
  async portrait() {
    const full = await compose();
    const small = document.createElement("canvas");
    small.width = Math.round(full.width / current().dpr);
    small.height = Math.round(full.height / current().dpr);
    const c = small.getContext("2d");
    c.imageSmoothingQuality = "high";
    c.drawImage(full, 0, 0, small.width, small.height);
    return { full: png(full), small: png(small) };
  },
  /** Empieza o termina de dibujar el sitio como lo necesita una grabación. */
  async film(on, byHand) {
    while (rotating) await sleep(20);
    // La copia queda debajo del sitio hasta que este se oculta, y al revés: así no se ve ningún salto.
    if (on) await live.start(await invoke("freeze").catch(() => null));
    filming = on ? { since: Date.now(), byHand } : null;
    noted = "";
    status();
    await layout();
    if (!on) live.stop();
  },
  /** Cambia solo lo que se pide. Devuelve si hubo que recargar la página. */
  async configure({ device, width, height, dpr, landscape, full, theme, network, zoom, onTop, cards: open, watching }) {
    while (rotating) await sleep(20);
    const given = (o) => Object.fromEntries(Object.entries(o).filter(([, v]) => v != null));
    const before = JSON.stringify(current());
    if (theme) { app.prefs.theme = theme; savePrefs(); restyle(); }
    if (width || height || dpr) app.view.custom = { ...app.view.custom, ...given({ width, height, dpr }) };
    app.devices[app.devices.length - 1] = customDevice();
    if (watching !== null) app.watching = watching?.[0] ?? null;
    if (onTop != null) app.onTop = onTop;
    if (network) { await invoke("set_network", { profile: network }); app.network = network; }
    await set(given({ device, full, zoom }));
    if (landscape != null && landscape !== app.view.landscape) await rotate();
    if (open != null) await toggle(open);
    if (!app.loaded || before === JSON.stringify(current())) return false;
    await invoke("reload", { hard: false, share: false });
    return true;
  },
};

// --- Cambios que llegan de fuera ---------------------------------------------

function restyle() {
  const { name, tone } = mine();
  applyLook(tone, app.prefs, app.glass);
  $("name").textContent = name;
  $("tag").classList.toggle("first", app.id === "main");
}
webview.listen("phones", ({ payload }) => { app.phones = payload; restyle(); layout(); });
webview.listen("prefs", ({ payload }) => { app.prefs = { ...PREFS, ...payload }; restyle(); layout(); });
webview.listen("glass", ({ payload }) => { app.glass = payload; restyle(); layout(); });
system.addEventListener("change", () => { restyle(); layout(); });
const remeasure = async (late) => { if (await measure() || late) layout({ slide: true }); };
webview.listen("moved", ({ payload }) => remeasure(payload));
let ratio = devicePixelRatio;
addEventListener("resize", () => { if (ratio !== devicePixelRatio) { ratio = devicePixelRatio; work = null; remeasure(); } });
setInterval(() => layout(), 30000); // reloj de la barra de estado

// --- Arranque ----------------------------------------------------------------

paintIcons();
$("version").textContent = `MWAT ${start.version}`;
const cards = mountCards(app, actions, layout);
if (stopped) status();
const live = mountLive($("live"), () => geometry(current(), app.view.landscape, app.view.full).site);
restyle();
await document.fonts.load("13px Inter");
await measure();
if (start.record.address) await show("waiting", { host: hostOf(start.record.address), cancel: () => showAddress() });
else await showAddress();
// La simulación tiene que estar puesta antes de cargar la primera página.
await layout();
if (app.view.gps.mode !== "real") await locate(app.view.gps);
if (start.record.address) await go(start.record.address).catch(() => showAddress());
if (start.lost.length) say(`No se pudo copiar: ${start.lost.join(", ")}`, true);
// Quien maneje la app desde fuera espera a que exista: antes, el arranque pisaría lo que pida.
globalThis.mwat = control;
