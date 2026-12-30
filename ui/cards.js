// Las tarjetas alrededor del teléfono.
import { el, icon, PREFS, swatches } from "./look.js";
import { time, weight } from "./format.js";
import { PERMISSIONS, short, toneDot } from "./sheets.js";

const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));

/** Grupo de botones con una sola opción elegida. */
function picker(id, choose) {
  const group = $(id);
  for (const b of group.children) { b.type = "button"; b.setAttribute("role", "radio"); b.onclick = () => b.getAttribute("aria-checked") !== "true" && choose(b.dataset.value); }
  return (value) => { for (const b of group.children) b.setAttribute("aria-checked", b.dataset.value === value); };
}

const KINDS = { html: "HTML", css: "CSS", js: "JavaScript", img: "Imágenes", api: "APIs" };
// Umbrales públicos de Google para el LCP: web.dev/articles/lcp
const RATES = [[2500, "good", "Rápida"], [4000, "warn", "Regular"], [Infinity, "bad", "Lenta"]];

export function mountCards(app, act, layout) {
  // Dispositivo
  const devices = app.devices.map((d) => {
    const shape = el("i");
    shape.style.setProperty("--w", `${Math.round((17 * d.width) / d.height)}px`);
    shape.style.setProperty("--r", d.radius > 20 ? "3.5px" : "2px");
    const size = el("small");
    const b = el("button", { type: "button", role: "option", onclick: () => act.device(d.id) }, shape, d.name, size);
    return { id: d.id, b, size };
  });
  $("devices").replaceChildren(...devices.map((d) => d.b));
  const custom = $("custom");
  for (const [name, value] of Object.entries(app.view.custom)) custom.elements[name].value = value;
  custom.onsubmit = (e) => e.preventDefault();
  custom.oninput = () => {
    if (!custom.checkValidity()) return;
    act.custom(Object.fromEntries(["width", "height", "dpr"].map((n) => [n, Number(custom.elements[n].value)])));
  };

  // Condiciones
  const mode = picker("mode", () => act.full());
  const network = picker("network", (v) => act.network(v));
  $("watch").onclick = act.watch;
  $("group").onchange = (e) => act.prefs({ group: e.target.checked });
  $("share").onchange = (e) => act.share(e.target.checked);
  $("on-top").onchange = (e) => act.onTop(e.target.checked);

  // Aspecto
  const theme = picker("theme", (v) => act.prefs({ theme: v }));
  $("clear").oninput = (e) => act.prefs({ clear: Number(e.target.value) });
  let tone = null;

  function phones() {
    $("phones").replaceChildren(...app.phones.map((p) => {
      const self = p.id === app.id;
      const place = p.address ? short(p.address) : "sin dirección";
      const go = el("button", { type: "button", className: "go", title: self ? "" : p.open ? "Traer al frente" : "Abrir", onclick: () => act.open(p.id) },
        toneDot(p.tone, !p.open), el("span", {}, el("b", {}, p.name), el("small", {}, self ? "Este teléfono" : p.open ? place : `Cerrado · ${place}`)));
      const tool = (name, title, run) => el("button", { type: "button", className: "plain round tool", title, ariaLabel: `${title} ${p.name}`, onclick: run }, icon(name));
      return el("li", {}, go, tool("pencil", "Editar", () => act.edit(p)), p.id !== "main" && tool("trash-2", "Borrar", () => act.remove(p)));
    }));
  }

  let shown = null;
  function refresh() {
    for (const { id, b, size } of devices) {
      const d = app.devices.find((d) => d.id === id);
      b.setAttribute("aria-selected", id === app.view.device);
      size.textContent = `${d.width} × ${d.height}`;
    }
    custom.hidden = app.view.device !== "custom";
    mode(app.view.full ? "full" : "browser");
    network(app.network);
    theme(app.prefs.theme);
    $("percent").textContent = `${Math.round(app.scale * 100)} %`;
    $("fit").setAttribute("aria-pressed", app.view.zoom === "fit");
    $("on-top").checked = app.onTop;
    $("group").checked = app.prefs.group;
    $("share").checked = app.shared;
    $("together").hidden = app.phones.filter((p) => p.open).length < 2;
    const alone = !app.shared || $("together").hidden;
    // El enlace ocupa sitio en la etiqueta: hay que volver a medirla o el nombre se corta.
    if ($("linked").hidden !== alone) { $("linked").hidden = alone; queueMicrotask(() => layout()); }
    $("clear").value = app.prefs.clear ?? PREFS.clear;
    $("clear").style.setProperty("--at", `${$("clear").value * 100}%`);
    $("clear").disabled = !app.glass;
    $("clear").closest("label").title = app.glass ? "" : "Windows tiene desactivados los efectos de transparencia";
    const folder = app.watching?.split(/[\\/]/).pop();
    $("watch").replaceChildren(...(folder ? [el("span", {}, folder), icon("x")] : [el("span", {}, "Elegir carpeta")]));
    const given = app.permits.filter((p) => !p.brief).map((p) => `${PERMISSIONS[p.kind][1]}: ${p.allowed ? "sí" : "no"}`);
    const gps = { fixed: "GPS simulado", off: "GPS sin señal" }[app.view.gps.mode];
    const changes = gps ? [gps, ...given] : given;
    $("permits").textContent = changes.length > 1 ? `${changes.length} cambios` : changes[0] ?? "Preguntar";
    $("permits").title = ["Ubicación, cámara y otros permisos del sitio", ...changes].join("\n");
    if (app.phones !== shown) {
      shown = app.phones;
      phones();
      const mine = app.phones.find((p) => p.id === app.id)?.tone ?? "neutral";
      // Mientras se elige un color propio, volver a crear el selector lo cerraría.
      if (mine !== tone && !(mine[0] === "#" && $("tone").contains(document.activeElement))) $("tone").replaceChildren(swatches(mine, act.tone));
      tone = mine;
    }
  }

  // Rendimiento
  const rows = Object.entries(KINDS).map(([kind, name]) => {
    const value = el("span");
    const track = el("div", { className: "track" });
    const row = el("div", { className: "kind", role: "row" }, el("span", {}, name), value, track);
    $("flow").append(row);
    return { kind, name, row, value, track };
  });

  function perf({ vitals, summary }) {
    const { lcp } = vitals ?? {};
    const rate = lcp && RATES.find(([limit]) => lcp <= limit);
    if (rate) $("rate").className = rate[1]; else $("rate").removeAttribute("class");
    $("word").textContent = rate?.[2] ?? "";
    const done = lcp ?? summary.load;
    $("lead").textContent = lcp ? "Se ve en" : done ? "Carga en" : summary.started ? "Midiendo…" : "Abre una página para medirla";
    $("ready").textContent = done ? time(done) : "";
    $("verdict").title = "Tiempo hasta que se ve el contenido principal (LCP). Rápida hasta 2,5 s; lenta desde 4 s.";
    const end = Math.max(100, lcp ?? 0, summary.load ?? 0, ...summary.rows.flatMap((r) => r.spans.map((s) => s[1])));
    for (const { kind, name, row, value, track } of rows) {
      const r = summary.rows.find((r) => r.kind === kind);
      const size = r.cached === r.count ? "caché" : weight(r.bytes);
      value.textContent = r.count ? `${time(r.busy)} · ${size}` : "–";
      row.title = r.count
        ? `${name}: ${r.count} ${r.count === 1 ? "petición" : "peticiones"}, de ${time(r.spans[0][0])} a ${time(r.spans.at(-1)[1])}${r.cached ? `, ${r.cached} desde la caché` : ""}`
        : `${name}: ninguna petición durante la carga`;
      track.replaceChildren(...r.spans.map(([from, to]) => {
        const bar = el("i");
        bar.style.left = `${(from / end) * 100}%`;
        bar.style.width = `${((to - from) / end) * 100}%`;
        return bar;
      }));
    }
    $("end").textContent = time(end);
    const { api } = summary;
    const item = (title, content) => el("div", {}, el("dt", {}, title), el("dd", {}, content));
    $("apis").replaceChildren(...(api.count ? [
      item("API típica", time(api.typical)),
      item("Más lenta", el("button", { type: "button", title: `${api.slowest.method} ${api.slowest.url}\nVer en el inspector`, onclick: act.inspector }, time(api.slowest.ms))),
      item("Con error", api.errors ? `${api.errors} de ${api.count}` : "Ninguna"),
    ] : [item("APIs", "Sin llamadas")]));
  }

  /** Actualiza el rendimiento mientras las tarjetas están a la vista. */
  let polling = false;
  async function poll() {
    if (polling) return;
    polling = true;
    while (app.open) {
      try { perf(await invoke("perf")); } catch {}
      await sleep(500);
    }
    polling = false;
  }

  perf({ summary: { rows: Object.keys(KINDS).map((kind) => ({ kind, count: 0, cached: 0, spans: [] })), api: { count: 0 } } });
  // La lista de teléfonos o el tamaño a medida cambian el alto de las tarjetas.
  let height = 0;
  new ResizeObserver(() => {
    const now = $("left").scrollHeight * 10000 + $("right").scrollHeight;
    if (now !== height) { height = now; if (app.open) layout(); }
  }).observe($("right"));
  return { refresh, poll };
}
