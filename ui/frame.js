// Geometría y dibujo del teléfono. El mismo SVG sirve para la ventana y para las capturas.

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
  return {
    W, H, hole, safe, side, cap, home, mx, my,
    totalW: W + mx * 2,
    totalH: H + my * 2,
    site: { x: bars[3], y: bars[0], w: W - bars[1] - bars[3], h: H - bars[0] - bars[2] },
    bars,
  };
}

const esc = (s) => String(s).replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const FONT = `font-family="'Segoe UI Variable Text','Segoe UI',system-ui,sans-serif"`;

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

function addressPill(x, y, w, h, host, c) {
  const size = 15;
  const label = host.length > w / 9 ? host.slice(0, Math.floor(w / 9) - 1) + "…" : host;
  return `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${h / 2}" fill="${c.pill}"/>
    <text x="${x + w / 2}" y="${y + h / 2 + 5}" font-size="${size}" text-anchor="middle" fill="${c.ink}" ${FONT}>${esc(label)}</text>`;
}

function chrome(d, g, landscape, host, time, c) {
  const { W, H, site, home } = g;
  let out = `<rect width="${W}" height="${H}" fill="${c.bar}"/>`;
  const line = (y) => `<path d="M0 ${y}H${W}" stroke="${c.line}" stroke-width=".7"/>`;
  const clock = (x, y, size, anchor = "middle") =>
    `<text x="${x}" y="${y}" font-size="${size}" font-weight="600" text-anchor="${anchor}" fill="${c.ink}" ${FONT}>${time}</text>`;
  const stroke = `fill="none" stroke="${c.accent}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"`;

  if (d.os === "ios" && !landscape) {
    if (home) out += clock(W / 2, 15, 12) + statusIcons(W - 8, 10, c.ink);
    else {
      const cy = g.hole.y + g.hole.h / 2;
      out += clock((W - 124) / 4 + 4, cy + 6, 17) + statusIcons(W - (W - 124) / 4 + 28, cy, c.ink);
    }
    const top = site.y + site.h;
    const pill = home ? 36 : 42;
    out += line(top) + addressPill(14, top + 8, W - 28, pill, host, c);
    const y = top + pill + (home ? 29 : 28);
    const step = (W - 60) / 4;
    const at = (i) => 30 + step * i;
    out += `<g ${stroke}>
      <path d="M${at(0) + 4} ${y - 8}l-8 8 8 8"/><path d="M${at(1) - 4} ${y - 8}l8 8-8 8" opacity=".4"/>
      <path d="M${at(2)} ${y + 3}v-14m-4 4l4-4 4 4M${at(2) - 4} ${y - 3}h-3v12h14v-12h-3"/>
      <path d="M${at(3)} ${y - 6}c-3-2.5-7-2.5-10-1v14c3-1.5 7-1.5 10 1 3-2.5 7-2.5 10-1v-14c-3-1.5-7-1.5-10 1zv14"/>
      <rect x="${at(4) - 9}" y="${y - 4}" width="12" height="12" rx="2.5"/><path d="M${at(4) - 4} ${y - 8}h11v11"/></g>`;
  } else if (d.os === "ios" || d.os === "ipados") {
    const y = d.os === "ipados" ? 24 : 0;
    if (y) out += clock(20, 17, 12, "start") + statusIcons(W - 18, 13, c.ink);
    const w = Math.min(W * 0.5, 420);
    out += addressPill((W - w) / 2, y + 7, w, 36, host, c) + line(site.y);
    const x0 = Math.max(site.x, 24);
    out += `<g ${stroke}><path d="M${x0 + 8} ${y + 17}l-8 8 8 8"/><path d="M${x0 + 32} ${y + 17}l8 8-8 8" opacity=".4"/></g>`;
  } else if (d.os === "android") {
    const sy = landscape ? 14 : d.status / 2 + 2;
    const pad = Math.max(site.x, 20);
    const y = site.y - 50;
    out += clock(pad + 4, sy + 5, 13, "start") + statusIcons(W - pad, sy, c.ink);
    out += addressPill(pad - 6, y, W - pad * 2 - 34, 42, host, c);
    out += `<rect x="${W - pad - 31}" y="${y + 12}" width="18" height="18" rx="4.5" fill="none" stroke="${c.ink}" stroke-width="1.7"/>
      <text x="${W - pad - 22}" y="${y + 25}" font-size="10" font-weight="700" text-anchor="middle" fill="${c.ink}" ${FONT}>1</text>
      <g fill="${c.ink}">${[-6, 0, 6].map((dy) => `<circle cx="${W - pad + 4}" cy="${y + 21 + dy}" r="1.9"/>`).join("")}</g>`;
  }
  // Indicador de inicio
  if (!home && d.os !== "custom") {
    const w = d.os === "android" ? 110 : landscape || d.os === "ipados" ? 230 : 140;
    const bottom = d.os === "android" ? 14 : landscape || d.os === "ipados" ? 13 : 13;
    out += `<rect x="${(W - w) / 2}" y="${H - bottom}" width="${w}" height="${d.os === "android" ? 4 : 5}" rx="2.5" fill="${c.ink}"/>`;
  }
  return out;
}

/** SVG completo: cuerpo, pantalla, barras y recorte. */
export function frameSvg(d, g, { landscape, full, dark, host = "", time = "9:41", color }) {
  const c = dark
    ? { bar: "#1b1c1f", ink: "#f3f3f4", pill: "#303237", line: "#000", accent: "#6aa8ff" }
    : { bar: "#f7f7f9", ink: "#141518", pill: "#e4e5ea", line: "#c9cad0", accent: "#1d6fe8" };
  const pw = d.width + g.side * 2;
  const ph = d.height + g.cap * 2;
  const r = g.home ? 58 : d.radius + g.side;
  const b = BUTTON;

  // El cuerpo se dibuja en vertical y se gira entero.
  const button = (left, y, h) =>
    `<rect x="${left ? 0 : pw + b - 1}" y="${y}" width="${b + 1}" height="${h}" rx="1.6" fill="${d.body}"/>
     <rect x="${left ? 0 : pw + b - 1}" y="${y}" width="${b + 1}" height="${h}" rx="1.6" fill="#000" opacity=".28"/>`;
  const buttons =
    d.os === "ipados" || d.os === "custom" ? ""
    : d.os === "ios" ? button(true, ph * 0.17, 30) + button(true, ph * 0.24, 56) + button(true, ph * 0.32, 56) + button(false, ph * 0.26, 92)
    : button(false, ph * 0.2, 96) + button(false, ph * 0.35, 56);
  const body = `${buttons}
    <rect x="${b}" y="${b}" width="${pw}" height="${ph}" rx="${r}" fill="url(#metal)"/>
    <rect x="${b + 0.6}" y="${b + 0.6}" width="${pw - 1.2}" height="${ph - 1.2}" rx="${r - 0.6}" fill="none" stroke="#fff" stroke-opacity=".35" stroke-width="1"/>
    <rect x="${b + 3.5}" y="${b + 3.5}" width="${pw - 7}" height="${ph - 7}" rx="${r - 3.5}" fill="#08080a"/>
    ${g.home ? `<rect x="${b + pw / 2 - 26}" y="${b + 48}" width="52" height="6" rx="3" fill="#1d1e22"/>
      <circle cx="${b + pw / 2 - 42}" cy="${b + 51}" r="5" fill="#15161c"/>
      <circle cx="${b + pw / 2}" cy="${b + ph - g.cap / 2}" r="29" fill="#0d0d10" stroke="#3b3c42" stroke-width="2"/>` : ""}`;
  const turn = landscape ? `transform="matrix(0 -1 1 0 0 ${pw + b * 2})"` : "";

  const h = g.hole;
  const lens = h && d.cutout === "island" ? (landscape ? [h.x + h.w / 2, h.y + 18] : [h.x + h.w - 18, h.y + h.h / 2]) : h && [h.x + 10, h.y + 10];
  const cutout = h
    ? `<rect x="${h.x}" y="${h.y}" width="${h.w}" height="${h.h}" rx="${h.r}" fill="#000"/>
       <circle cx="${lens[0]}" cy="${lens[1]}" r="5" fill="#10142a"/><circle cx="${lens[0] - 1.5}" cy="${lens[1] - 1.5}" r="1.4" fill="#4a5a94"/>`
    : "";
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${g.totalW} ${g.totalH}" width="${g.totalW}" height="${g.totalH}">
    <defs><linearGradient id="metal" x1="0" x2="1" y1="0" y2="1"><stop offset="0" stop-color="${d.body}"/><stop offset=".5" stop-color="#d9d9dc" stop-opacity=".9"/><stop offset="1" stop-color="${d.body}"/></linearGradient>
    <clipPath id="screen"><rect width="${g.W}" height="${g.H}" rx="${d.radius}"/></clipPath></defs>
    <g ${turn}>${body}</g>
    <g transform="translate(${g.mx} ${g.my})"><g clip-path="url(#screen)">
      ${full ? `<rect width="${g.W}" height="${g.H}" fill="${host ? "#000" : c.bar}"/>` : chrome(d, g, landscape, host, time, c)}
      ${color ? `<rect x="${g.site.x}" y="${g.site.y}" width="${g.site.w}" height="${g.site.h}" fill="${color}"/>` : ""}
    </g>${cutout}</g></svg>`;
}
