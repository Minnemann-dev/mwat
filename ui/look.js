// Aspecto que comparten el teléfono y el inspector: tono, transparencia, tema e iconos.
import { ICONS } from "./icons.js";

/** Nombre, matiz y saturación (OKLCH) de cada tono. */
export const TONES = {
  neutral: ["Neutro", 260, 0], blue: ["Azul", 255, 0.15], teal: ["Turquesa", 195, 0.11], green: ["Verde", 150, 0.15],
  amber: ["Ámbar", 82, 0.14], orange: ["Naranja", 48, 0.16], pink: ["Rosa", 358, 0.17], violet: ["Violeta", 300, 0.16],
};
// Orden para los clones: cada uno muy distinto del anterior.
const NEXT = ["blue", "orange", "green", "pink", "teal", "amber", "violet"];
export const nextTone = (phones) => NEXT.find((t) => !phones.some((p) => p.tone === t)) ?? NEXT[phones.length % NEXT.length];

/** Matiz y saturación de un color propio en hexadecimal. */
function fromHex(hex) {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255)
    .map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const x = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
  const y = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  return [(Math.atan2(y, x) * 180) / Math.PI, Math.min(0.18, Math.hypot(x, y))];
}

/** Matiz y saturación de un tono. */
export const hueOf = (tone) => (/^#[\da-f]{6}$/i.test(tone) ? fromHex(tone) : (TONES[tone] ?? TONES.neutral).slice(1));

/** Tiñe un elemento y lo que contiene. */
export function setTone(node, tone) {
  node.classList.add("tone");
  const [h, c] = hueOf(tone);
  node.style.setProperty("--h", h.toFixed(1));
  node.style.setProperty("--c", c.toFixed(3));
  node.style.setProperty("--n", c < 0.03 ? 1 : 0);
  return node;
}

export const PREFS = { theme: "auto", clear: 0.25, recent: [], group: false };
export const system = matchMedia("(prefers-color-scheme: dark)");
export const isDark = (prefs) => (prefs.theme === "auto" ? system.matches : prefs.theme === "dark");

export function applyLook(tone, prefs, glass) {
  const root = setTone(document.documentElement, tone);
  root.dataset.theme = isDark(prefs) ? "dark" : "light";
  root.classList.toggle("solid", !glass);
  root.style.setProperty("--clear", prefs.clear);
}

export function el(tag, props = {}, ...children) {
  const node = document.createElement(tag);
  for (const [name, value] of Object.entries(props)) {
    if (name in node) node[name] = value; else node.setAttribute(name, value);
  }
  node.append(...children.filter((c) => c != null && c !== false));
  return node;
}

export function icon(name) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("class", "icon");
  svg.setAttribute("aria-hidden", "true");
  svg.innerHTML = ICONS[name];
  return svg;
}
export const paintIcons = (root = document) => {
  for (const node of root.querySelectorAll("[data-icon]")) node.prepend(icon(node.dataset.icon));
};

/** Selector de una opción entre varias. */
export function pick(label, options, value, choose) {
  const group = el("div", { className: "pick", role: "radiogroup", ariaLabel: label });
  const mark = (value) => { for (const b of group.children) b.setAttribute("aria-checked", b.dataset.value === value); };
  for (const [id, name] of Object.entries(options)) {
    const b = el("button", { type: "button", role: "radio", onclick: () => { if (b.getAttribute("aria-checked") !== "true") { mark(id); choose(id); } } }, name);
    b.dataset.value = id;
    group.append(b);
  }
  mark(value);
  return group;
}

/** Fila de tonos con uno elegido; el último es un color propio. */
export function swatches(tone, pick) {
  const row = el("div", { className: "swatches", role: "radiogroup", ariaLabel: "Tono" });
  const mark = (value) => { for (const b of row.children) b.setAttribute("aria-checked", b.dataset.tone === value || (b.dataset.tone === "own" && value[0] === "#")); };
  for (const [id, [name]] of Object.entries(TONES)) {
    const b = setTone(el("button", { type: "button", role: "radio", title: name, ariaLabel: name }), id);
    b.dataset.tone = id;
    b.onclick = () => { mark(id); pick(id); };
    row.append(b);
  }
  const input = el("input", { type: "color", value: tone[0] === "#" ? tone : "#3b82f6", ariaLabel: "Color propio" });
  const own = el("label", { title: "Color propio", role: "radio" }, input);
  own.dataset.tone = "own";
  input.oninput = () => { mark(input.value); pick(input.value); };
  row.append(own);
  mark(tone);
  return row;
}
