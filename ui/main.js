import { geometry, frameSvg } from "./frame.js";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);

const saved = JSON.parse(localStorage.getItem("settings") ?? "{}");
const state = {
  device: "iphone-16-pro", landscape: false, full: false, zoom: "fit", recent: [],
  custom: { width: 390, height: 780, dpr: 3 },
  theme: matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light",
  ...saved,
};
const save = () => localStorage.setItem("settings", JSON.stringify(state));

let devices = [];
let url = ""; // vacío mientras se muestra la pantalla de inicio
let scale = 1;

const current = () => devices.find((d) => d.id === state.device) ?? devices[0];

function customDevice() {
  const { width, height, dpr } = state.custom;
  return { id: "custom", name: "Personalizado", width, height, dpr, os: "custom", cutout: "none", radius: 18, status: 0, model: "", body: "#5a5d66" };
}

let statusTimer;
function say(text, bad = false) {
  $("status").textContent = text;
  $("status").className = bad ? "bad" : "";
  clearTimeout(statusTimer);
  if (!bad) statusTimer = setTimeout(() => ($("status").textContent = ""), 5000);
}
const attempt = (fn) => async (...args) => {
  try { return await fn(...args); } catch (e) { say(String(e), true); }
};

// --- Dibujo y posición -------------------------------------------------------

const hostOf = (address) => { try { return new URL(address).host; } catch { return ""; } };

function frameOptions() {
  const now = new Date();
  return {
    landscape: state.landscape, full: state.full, dark: state.theme === "dark", host: hostOf(url),
    time: `${now.getHours()}:${String(now.getMinutes()).padStart(2, "0")}`,
  };
}

function draw() {
  const d = current();
  const g = geometry(d, state.landscape, state.full);
  const stage = $("stage");
  const pad = 20;
  scale = state.zoom === "fit"
    ? Math.min(1, (stage.clientWidth - pad * 2) / g.totalW, (stage.clientHeight - pad * 2) / g.totalH)
    : Number(state.zoom);
  scale = Math.max(0.1, scale);
  $("phone").style.width = `${g.totalW * scale}px`;
  $("phone").style.height = `${g.totalH * scale}px`;
  $("frame").innerHTML = frameSvg(d, g, frameOptions());
  const home = $("home").style;
  home.left = `${(g.mx + g.site.x) * scale}px`;
  home.top = `${(g.my + g.site.y) * scale}px`;
  home.width = `${g.site.w * scale}px`;
  home.height = `${g.site.h * scale}px`;
  $("caption").textContent = `${d.name} · ${g.site.w} × ${g.site.h} visibles · ${d.dpr}x · ${Math.round(scale * 100)} %`;
  return { d, g };
}

function placement(g) {
  const ratio = devicePixelRatio;
  const phone = $("phone").getBoundingClientRect();
  const stage = $("stage").getBoundingClientRect();
  const x = phone.left + (g.mx + g.site.x) * scale;
  const y = phone.top + (g.my + g.site.y) * scale;
  const px = (n) => Math.round(n * ratio);
  const inner = (r) => ({
    x: px((r.x - g.site.x) * scale), y: px((r.y - g.site.y) * scale),
    w: px(r.w * scale), h: px(r.h * scale), r: px(r.r * scale),
  });
  return {
    area: { x: px(x), y: px(y), w: px(g.site.w * scale), h: px(g.site.h * scale), r: 0 },
    clip: inner({ x: 0, y: 0, w: g.W, h: g.H, r: current().radius }),
    visible: { x: px(stage.left - x), y: px(stage.top - y), w: px($("stage").clientWidth), h: px($("stage").clientHeight), r: 0 },
    holes: state.full && g.hole ? [inner(g.hole)] : [],
  };
}

// Si llegan cambios mientras se aplica uno, se hace una sola pasada más con el estado final.
let running = null;
let again = false;
let applied = "";
function layout() {
  if (!devices.length) return Promise.resolve();
  if (running) { again = true; return running; }
  running = (async () => {
    do {
      again = false;
      const { d, g } = draw();
      await invoke("place_site", { placement: placement(g) });
      const view = {
        width: g.site.w, height: g.site.h, screenWidth: g.W, screenHeight: g.H, dpr: d.dpr, zoom: scale,
        landscape: state.landscape, os: d.os, model: d.model, insets: g.safe,
      };
      const key = JSON.stringify(view);
      if (key !== applied) {
        await invoke("apply_view", { view });
        applied = key;
      }
    } while (again);
  })().catch((e) => say(String(e), true)).finally(() => (running = null));
  return running;
}

// --- Navegación --------------------------------------------------------------

const open = attempt(async (address) => {
  await layout();
  url = await invoke("navigate", { address });
  state.recent = [url, ...state.recent.filter((u) => u !== url)].slice(0, 8);
  save();
  showRecent();
  $("address").value = url;
  $("home").hidden = true;
  $("shot").disabled = false;
  await invoke("show_site", { visible: true });
  $("status").textContent = "";
  layout();
});

function showRecent() {
  const make = (tag, set) => state.recent.map((u) => { const el = document.createElement(tag); set(el, u); return el; });
  $("recent").replaceChildren(...make("option", (el, u) => (el.value = u)));
  $("recent-home").replaceChildren(...make("button", (el, u) => {
    el.textContent = u.replace(/^https?:\/\//, "").replace(/\/$/, "");
    el.onclick = () => open(u);
  }).slice(0, 4));
}

$("go").onsubmit = (e) => { e.preventDefault(); open($("address").value); };
$("address").onfocus = () => $("address").select();
$("back").onclick = attempt(() => invoke("history_go", { delta: -1 }));
$("forward").onclick = attempt(() => invoke("history_go", { delta: 1 }));
$("reload").onclick = attempt((e) => url && invoke("reload", { hard: e.shiftKey }));
$("inspector").onclick = attempt(() => invoke("open_inspector"));

listen("url", ({ payload }) => {
  if (!url || !/^https?:/.test(payload)) return;
  url = payload;
  if (document.activeElement !== $("address")) $("address").value = url;
  draw();
});
listen("loading", ({ payload }) => document.body.classList.toggle("loading", payload && !!url));
listen("auto-reloaded", () => say("Recargado por cambios en la carpeta"));

// --- Dispositivos y opciones -------------------------------------------------

function showDevices() {
  $("devices").replaceChildren(...devices.map((d) => {
    const b = document.createElement("button");
    b.setAttribute("role", "option");
    b.setAttribute("aria-selected", d.id === state.device);
    const icon = document.createElement("i");
    icon.style.cssText = `--h:22px;--w:${Math.round((22 * d.width) / d.height)}px;--r:${d.radius > 20 ? 4 : 2}px`;
    const size = document.createElement("small");
    size.textContent = `${d.width}×${d.height}`;
    b.append(icon, d.name, size);
    b.onclick = () => choose(d.id);
    return b;
  }));
  $("custom").hidden = state.device !== "custom";
}

const choose = attempt(async (id) => {
  state.device = id;
  save();
  showDevices();
  await layout();
  // El user agent y la densidad solo se aplican del todo al volver a cargar.
  if (url) await invoke("reload", { hard: false });
});

$("custom").oninput = (e) => {
  if (!$("custom").checkValidity()) return;
  state.custom[e.target.name] = Number(e.target.value);
  devices[devices.length - 1] = customDevice();
  save();
  layout();
};
$("custom").onsubmit = (e) => e.preventDefault();
$("rotate").onclick = () => { state.landscape = !state.landscape; save(); layout(); };
$("zoom").onchange = () => { state.zoom = $("zoom").value; save(); layout(); };
$("mode").onchange = () => { state.full = $("mode").value === "full"; save(); layout(); };
$("network").onchange = attempt(() => invoke("set_network", { profile: $("network").value }));

let watching = false;
$("watch").onclick = attempt(async () => {
  if (watching) {
    await invoke("watch_stop");
    watching = false;
    $("watch").textContent = "Elegir carpeta";
    $("watch").title = "";
    return;
  }
  const path = await invoke("watch_pick");
  if (!path) return;
  watching = true;
  $("watch").textContent = `Detener: ${path.split(/[\\/]/).pop() || path}`;
  $("watch").title = path;
});

function applyTheme() {
  document.documentElement.dataset.theme = state.theme;
  $("theme").textContent = `Cambiar a tema ${state.theme === "dark" ? "claro" : "oscuro"}`;
}
$("theme").onclick = () => { state.theme = state.theme === "dark" ? "light" : "dark"; save(); applyTheme(); layout(); };

// --- Captura -----------------------------------------------------------------

const load = (src) => new Promise((ok, fail) => {
  const image = new Image();
  image.onload = () => ok(image);
  image.onerror = () => fail("No se pudo componer la captura");
  image.src = src;
});

export async function compose() {
  const d = current();
  const g = geometry(d, state.landscape, state.full);
  const shot = await load(`data:image/png;base64,${await invoke("capture")}`);
  const svg = await load(`data:image/svg+xml;charset=utf-8,${encodeURIComponent(frameSvg(d, g, frameOptions()))}`);
  const canvas = document.createElement("canvas");
  canvas.width = Math.round(g.totalW * d.dpr);
  canvas.height = Math.round(g.totalH * d.dpr);
  const c = canvas.getContext("2d");
  c.scale(d.dpr, d.dpr);
  c.drawImage(svg, 0, 0, g.totalW, g.totalH);
  c.translate(g.mx, g.my);
  const shape = new Path2D();
  shape.roundRect(0, 0, g.W, g.H, d.radius);
  if (state.full && g.hole) shape.roundRect(g.hole.x, g.hole.y, g.hole.w, g.hole.h, g.hole.r);
  c.clip(shape, "evenodd");
  c.drawImage(shot, g.site.x, g.site.y, g.site.w, g.site.h);
  return canvas;
}

$("shot").onclick = attempt(async () => {
  const canvas = await compose();
  const stamp = new Date().toISOString().slice(0, 19).replace(/[T:]/g, "-");
  const path = await invoke("save_png", {
    data: canvas.toDataURL("image/png").split(",")[1],
    name: `${current().id}-${stamp}.png`,
  });
  if (path) say(`Captura guardada en ${path}`);
});

// --- Arranque ----------------------------------------------------------------

devices = [...(await invoke("devices")), customDevice()];
applyTheme();
showDevices();
showRecent();
$("zoom").value = state.zoom;
$("mode").value = state.full ? "full" : "browser";
for (const [name, value] of Object.entries(state.custom)) $("custom").elements[name].value = value;
new ResizeObserver(() => layout()).observe($("stage"));
$("stage").onscroll = () => layout();
setInterval(() => running || draw(), 30000); // reloj de la barra de estado
layout();
$("address").focus();
