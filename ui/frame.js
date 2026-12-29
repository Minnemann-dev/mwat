// Geometría y dibujo del teléfono. El mismo SVG sirve para la ventana y para las capturas.
import { ICONS } from "./icons.js";

const BUTTON = 3; // lo que sobresalen los botones laterales

/** Medidas de la pantalla y del sitio, en píxeles CSS del dispositivo. */
export function geometry(d, landscape, full) {
  const W = landscape ? d.height : d.width;
  const H = landscape ? d.width : d.height;
  const notched = d.cutout !== "none";
  const home = d.id === "iphone-se";

  // Barras del sistema y del navegador: arriba, derecha, abajo, izquierda.
  let bars;
  if (full) bars = [0, 0, 0, 0];
  else if (d.os === "ios")
    bars = landscape
      ? [50, notched ? d.status : 0, notched ? 21 : 0, notched ? d.status : 0]
      : [d.status, 0, notched ? 134 : 94, 0];
  else if (d.os === "ipados") bars = [74, 0, 20, 0];
  else if (d.os === "android")
    bars = landscape ? [84, notched ? d.status : 0, 24, notched ? d.status : 0] : [d.status + 56, 0, 24, 0];
  else bars = [0, 0, 0, 0];

  let safe = [0, 0, 0, 0];
  if (full && d.os !== "custom") {
    const bottom = home ? 0 : d.os === "ios" ? (landscape ? 21 : 34) : 20;
    safe = landscape
      ? [0, d.os === "ios" && notched ? d.status : 0, bottom, notched ? d.status : 0]
      : [d.status, 0, bottom, 0];
  }

  // Recorte en vertical; al girar, la parte superior queda a la izquierda.
  let hole = null;
  if (d.cutout === "island") hole = { x: (d.width - 124) / 2, y: d.status > 60 ? 14 : 11, w: 124, h: 36, r: 18 };
  if (d.cutout === "hole") hole = { x: d.width / 2 - 10, y: d.status / 2 - 8, w: 20, h: 20, r: 10 };
  if (hole && landscape) hole = { x: hole.y, y: d.width - hole.x - hole.w, w: hole.h, h: hole.w, r: hole.r };

  // Grosor del marco alrededor de la pantalla, en vertical.
  const side = home ? 20 : d.os === "ipados" ? 34 : d.os === "ios" ? 13 : 11;
  const cap = home ? 98 : side;
  const mx = (landscape ? cap : side) + BUTTON;
  const my = (landscape ? side : cap) + BUTTON;
  const site = { x: bars[3], y: bars[0], w: W - bars[1] - bars[3], h: H - bars[0] - bars[2] };
  // Los botones propios van encima de los del teléfono; en horizontal, a media altura.
  const ph = d.height + cap * 2;
  const key = (top, height) => (landscape ? { y: (d.width + side * 2) / 2 - height / 2 + BUTTON, h: height } : { y: ph * top + BUTTON, h: height });
  const keys = d.os === "ios" ? [key(0.17, 46), key(0.26, 92)] : [key(0.2, 60), key(d.os === "android" ? 0.35 : 0.2, 60)];
  return {
    W, H, hole, safe, side, cap, home, mx, my, site, keys, edge: BUTTON,
    outer: home ? 58 : d.radius + side,
    totalW: W + mx * 2,
    totalH: H + my * 2,
    controls: full ? null : controls(d, W, site, home, landscape),
  };
}

/** Barra de dirección y botones del navegador simulado: los mismos datos para dibujar y tocar. */
function controls(d, W, site, home, landscape) {
  if (d.os === "custom") return null;
  if (d.os === "android") {
    const pad = Math.max(site.x, 20);
    return { pill: { x: pad - 6, y: site.y - 50, w: W - pad * 2 - 34, h: 42 } };
  }
  if (d.os === "ios" && !landscape) {
    const pill = { x: 14, y: site.y + site.h + 8, w: W - 28, h: home ? 36 : 42 };
    const at = (i) => ({ x: 30 + ((W - 60) / 4) * i, y: pill.y + pill.h + (home ? 21 : 20) });
    return { pill, back: at(0), forward: at(1), more: [at(2), at(3), at(4)] };
  }
  const top = d.os === "ipados" ? 24 : 0;
  const w = Math.min(W * 0.5, 420);
  const x = Math.max(site.x, 24);
  return { pill: { x: (W - w) / 2, y: top + 7, w, h: 36 }, back: { x: x + 4, y: top + 25 }, forward: { x: x + 36, y: top + 25 } };
}

const esc = (s) => String(s).replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const FONT = `font-family="Inter,'Segoe UI',system-ui,sans-serif"`;

function statusIcons(right, cy, ink) {
  const bars = [4, 6, 8.5, 11]
    .map((h, i) => `<rect x="${right - 66 + i * 4.6}" y="${cy + 5.5 - h}" width="3" height="${h}" rx="1"/>`)
    .join("");
  const wx = right - 36;
  return `<g fill="${ink}">${bars}
    <path d="M${wx - 8} ${cy - 1.5}a11.5 11.5 0 0 1 16 0l-2 2.1a8.6 8.6 0 0 0-12 0zM${wx - 4.6} ${cy + 2}a6.6 6.6 0 0 1 9.2 0L${wx} ${cy + 6.2}z"/>
    <rect x="${right - 23}" y="${cy - 5}" width="17" height="8" rx="2" transform="translate(1.5 1.5)"/></g>
    <rect x="${right - 23}" y="${cy - 5}" width="20" height="11" rx="3.4" fill="none" stroke="${ink}" stroke-opacity=".45"/>
    <rect x="${right - 1.8}" y="${cy - 1.6}" width="1.6" height="4" rx=".8" fill="${ink}" fill-opacity=".5"/>`;
}

function addressPill({ x, y, w, h }, host, c) {
  const room = Math.floor((w - 70) / 8.4);
  const label = host.length > room ? host.slice(0, room - 1) + "…" : host || "Escribe una dirección";
  return `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${h / 2}" fill="${c.pill}"/>
    <text x="${x + w / 2}" y="${y + h / 2 + 5}" font-size="15" text-anchor="middle" fill="${c.ink}" ${FONT}>${esc(label)}</text>
    ${host && glyph("rotate-cw", x + w - 22, y + h / 2, 17, c.ink)}`;
}
const glyph = (name, x, y, size, ink, opacity = 1) =>
  `<g transform="translate(${x - size / 2} ${y - size / 2}) scale(${size / 24})" fill="none" stroke="${ink}" stroke-opacity="${opacity}" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</g>`;

function chrome(d, g, landscape, host, time, c) {
  const { W, H, site, home, controls: at } = g;
  let out = `<rect width="${W}" height="${H}" fill="${c.bar}"/>`;
  if (!at) return out;
  const line = (y) => `<path d="M0 ${y}H${W}" stroke="${c.line}" stroke-width=".7"/>`;
  const clock = (x, y, size, anchor = "middle") =>
    `<text x="${x}" y="${y}" font-size="${size}" font-weight="600" text-anchor="${anchor}" fill="${c.ink}" ${FONT}>${time}</text>`;
  const arrows = () => glyph("chevron-left", at.back.x, at.back.y, 27, c.accent) + glyph("chevron-right", at.forward.x, at.forward.y, 27, c.accent);

  if (d.os === "ios" && !landscape) {
    if (home) out += clock(W / 2, 15, 12) + statusIcons(W - 8, 10, c.ink);
    else {
      const cy = g.hole.y + g.hole.h / 2;
      out += clock((W - 124) / 4 + 4, cy + 6, 17) + statusIcons(W - (W - 124) / 4 + 28, cy, c.ink);
    }
    const [share, book, tabs] = at.more;
    out += line(site.y + site.h) + arrows() + `<g fill="none" stroke="${c.accent}" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round">
      <path d="M${share.x} ${share.y + 3}v-14m-4 4l4-4 4 4M${share.x - 4} ${share.y - 3}h-3v12h14v-12h-3"/>
      <path d="M${book.x} ${book.y - 6}c-3-2.5-7-2.5-10-1v14c3-1.5 7-1.5 10 1 3-2.5 7-2.5 10-1v-14c-3-1.5-7-1.5-10 1zv14"/>
      <rect x="${tabs.x - 9}" y="${tabs.y - 4}" width="12" height="12" rx="2.5"/><path d="M${tabs.x - 4} ${tabs.y - 8}h11v11"/></g>`;
  } else if (d.os === "android") {
    const cy = landscape ? 14 : d.status / 2 + 2;
    const pad = Math.max(site.x, 20);
    const y = at.pill.y + at.pill.h / 2;
    out += clock(pad + 4, cy + 5, 13, "start") + statusIcons(W - pad, cy, c.ink);
    out += `<rect x="${W - pad - 31}" y="${y - 9}" width="18" height="18" rx="4.5" fill="none" stroke="${c.ink}" stroke-width="1.7"/>
      <text x="${W - pad - 22}" y="${y + 4}" font-size="10" font-weight="700" text-anchor="middle" fill="${c.ink}" ${FONT}>1</text>
      <g fill="${c.ink}">${[-6, 0, 6].map((dy) => `<circle cx="${W - pad + 4}" cy="${y + dy}" r="1.9"/>`).join("")}</g>`;
  } else {
    if (d.os === "ipados") out += clock(20, 17, 12, "start") + statusIcons(W - 18, 13, c.ink);
    out += line(site.y) + arrows();
  }
  out += addressPill(at.pill, host, c);
  // Indicador de inicio
  if (!home) {
    const w = d.os === "android" ? 110 : landscape || d.os === "ipados" ? 230 : 140;
    const bottom = d.os === "android" ? 14 : landscape || d.os === "ipados" ? 13 : 13;
    out += `<rect x="${(W - w) / 2}" y="${H - bottom}" width="${w}" height="${d.os === "android" ? 4 : 5}" rx="2.5" fill="${c.ink}"/>`;
  }
  return out;
}

/** Cuerpo, pantalla y barras. La isla o cámara va aparte porque queda por encima del sitio. */
export function frameSvg(d, g, { landscape, full, dark, host = "", time = "9:41", style = "", cutout = false }) {
  const c = dark
    ? { bar: "#1b1c1f", ink: "#f3f3f4", pill: "#303237", line: "#000", accent: "#6aa8ff" }
    : { bar: "#f7f7f9", ink: "#141518", pill: "#e4e5ea", line: "#c9cad0", accent: "#1d6fe8" };
  const pw = d.width + g.side * 2;
  const ph = d.height + g.cap * 2;
  const r = g.outer;
  const b = BUTTON;

  // El cuerpo se dibuja en vertical y se gira entero.
  const button = (left, y, h) =>
    `<rect x="${left ? 0 : pw + b - 1}" y="${y}" width="${b + 1}" height="${h}" rx="1.6" fill="${d.body}"/>
     <rect x="${left ? 0 : pw + b - 1}" y="${y}" width="${b + 1}" height="${h}" rx="1.6" fill="#000" opacity=".28"/>`;
  const buttons =
    d.os === "ipados" || d.os === "custom" ? ""
    : d.os === "ios" ? button(true, ph * 0.17, 30) + button(true, ph * 0.24, 56) + button(true, ph * 0.32, 56) + button(false, ph * 0.26, 92)
    : button(false, ph * 0.2, 96) + button(false, ph * 0.35, 56);
  const ring = (inset, attrs) => `<rect x="${b + inset}" y="${b + inset}" width="${pw - inset * 2}" height="${ph - inset * 2}" rx="${r - inset}" ${attrs}/>`;
  const body = `${buttons}${ring(0, `fill="${d.body}"`)}${ring(0, 'fill="url(#frame-sheen)"')}
    ${ring(0.4, 'fill="none" stroke="#000" stroke-opacity=".4" stroke-width=".8"')}${ring(1.4, 'fill="none" stroke="#fff" stroke-opacity=".4" stroke-width=".9"')}
    ${ring(4, 'fill="#050506"')}${ring(4.6, 'fill="none" stroke="#fff" stroke-opacity=".1" stroke-width=".8"')}
    ${g.home ? `<rect x="${b + pw / 2 - 26}" y="${b + 48}" width="52" height="6" rx="3" fill="#1d1e22"/>
      <circle cx="${b + pw / 2 - 42}" cy="${b + 51}" r="5" fill="#15161c"/>
      <circle cx="${b + pw / 2}" cy="${b + ph - g.cap / 2}" r="29" fill="#0d0d10" stroke="#3b3c42" stroke-width="2"/>` : ""}`;
  const turn = landscape ? `transform="matrix(0 -1 1 0 0 ${pw + b * 2})"` : "";
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${g.totalW} ${g.totalH}" width="${g.totalW}" height="${g.totalH}">
    <defs>${style && `<style>${style}</style>`}<linearGradient id="frame-sheen" x1="0" x2="1" y1="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".55"/><stop offset=".14" stop-color="#fff" stop-opacity=".05"/><stop offset=".45" stop-color="#000" stop-opacity=".3"/><stop offset=".8" stop-color="#fff" stop-opacity=".08"/><stop offset="1" stop-color="#fff" stop-opacity=".45"/></linearGradient>
    <clipPath id="frame-screen"><rect width="${g.W}" height="${g.H}" rx="${d.radius}"/></clipPath></defs>
    <g ${turn}>${body}</g>
    <g transform="translate(${g.mx} ${g.my})"><g clip-path="url(#frame-screen)">
      ${full ? `<rect width="${g.W}" height="${g.H}" fill="${host ? "#000" : c.bar}"/>` : chrome(d, g, landscape, host, time, c)}
    </g>${cutout ? cutoutSvg(d, g, landscape) : ""}</g></svg>`;
}

/** Lo que se ve de la pantalla: sin las esquinas ni, si la página llega hasta arriba, la isla o cámara. */
export function screenPath(d, g, full) {
  const shape = new Path2D();
  shape.roundRect(0, 0, g.W, g.H, d.radius);
  if (full && g.hole) shape.roundRect(g.hole.x, g.hole.y, g.hole.w, g.hole.h, g.hole.r);
  return shape;
}

/** Isla dinámica o cámara, en coordenadas de la pantalla. */
export function cutoutSvg(d, g, landscape) {
  const h = g.hole;
  if (!h) return "";
  const [x, y] = d.cutout !== "island" ? [h.x + 10, h.y + 10] : landscape ? [h.x + h.w / 2, h.y + 18] : [h.x + h.w - 18, h.y + h.h / 2];
  return `<rect x="${h.x}" y="${h.y}" width="${h.w}" height="${h.h}" rx="${h.r}" fill="#000"/>
    <circle cx="${x}" cy="${y}" r="5" fill="#10142a"/><circle cx="${x - 1.5}" cy="${y - 1.5}" r="1.4" fill="#4a5a94"/>`;
}
