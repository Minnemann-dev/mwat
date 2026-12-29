// Dónde va cada cosa alrededor del teléfono. Todo en píxeles CSS y relativo a la ventana, que
// tiene un tamaño fijo por pantalla con el teléfono en el centro: así girar o cambiar de
// dispositivo no la redimensiona, que se vería como un salto.
import { geometry } from "./frame.js";

export const COLUMN = 272;
export const SPACE = 12;
/** Borde invisible alrededor de lo que se ve, para las sombras y para arrastrar. */
export const MARGIN = 26;
const GAP = 32; // entre el teléfono y las tarjetas: deja sitio al botón que las cierra
const TAG = 38;
const BAR = 46;
const NEAR = 16; // entre el teléfono y las cápsulas
const EDGE = 8; // aire respecto del borde de la pantalla

const even = (n) => Math.round(n / 2) * 2;
export const union = (list) => {
  const x = Math.min(...list.map((r) => r.x));
  const y = Math.min(...list.map((r) => r.y));
  return { x, y, w: Math.max(...list.map((r) => r.x + r.w)) - x, h: Math.max(...list.map((r) => r.y + r.h)) - y };
};
export const grow = (r, by) => ({ x: r.x - by, y: r.y - by, w: r.w + 2 * by, h: r.h + 2 * by, r: (r.r ?? 0) + by });

/** Escala, como mucho 100 %, a la que el teléfono cabe con sus cápsulas en ambas orientaciones. */
export function fitScale(d, work) {
  const long = geometry(d, false, false).totalH;
  return Math.min(1, (work.h - 2 * (NEAR + BAR + EDGE)) / long, (work.w - 2 * EDGE) / long);
}

/** Alto máximo de una columna de tarjetas; si piden más, la lista de dispositivos se desplaza. */
const columnLimit = (work, phoneH, below) =>
  Math.min(900, below ? Math.max(260, work.h - 2 * EDGE - TAG - BAR - 3 * NEAR - phoneH) : work.h - 2 * EDGE);

function size(d, landscape, scale) {
  const g = geometry(d, landscape, false);
  return { w: even(g.totalW * scale), h: even(g.totalH * scale), r: Math.round(g.outer * scale) };
}
const goesBelow = (w, work) => w + 2 * (GAP + COLUMN + EDGE) > work.w;

/** Lo que ocupa todo desplegado, medido desde el centro del teléfono. */
function reach(d, landscape, scale, work) {
  const { w, h } = size(d, landscape, scale);
  const below = goesBelow(w, work);
  const column = columnLimit(work, h, below);
  const side = below ? Math.max(w / 2, COLUMN + SPACE / 2) : w / 2 + GAP + COLUMN;
  const up = Math.max(h / 2 + NEAR + BAR, below ? 0 : column / 2);
  const down = below ? h / 2 + 2 * NEAR + BAR + column : up;
  return { side: Math.ceil(side + MARGIN), up: Math.ceil(up + MARGIN), down: Math.ceil(down + MARGIN) };
}

/** Tamaño de ventana en el que cabe cualquier dispositivo a su escala ajustada. */
export function windowSize(devices, work, extra = []) {
  const all = [...devices.map((d) => [d, fitScale(d, work)]), ...extra]
    .flatMap(([d, scale]) => [false, true].map((landscape) => reach(d, landscape, scale, work)));
  const most = (key) => Math.max(...all.map((r) => r[key]));
  return { W: 2 * most("side"), H: most("up") + most("down"), cx: most("side"), cy: most("up") };
}

/** `left` y `right` son las alturas que piden las columnas; `tag`, el ancho de la etiqueta. */
export function plan({ d, landscape, scale, work, win, left, right, tag }) {
  const { w, h, r } = size(d, landscape, scale);
  const { cx, cy } = win;
  const phone = { x: cx - w / 2, y: cy - h / 2, w, h, r };
  const below = goesBelow(w, work);
  const limit = columnLimit(work, h, below);
  // Las cápsulas no pueden pisar las columnas, que a veces son más altas que el teléfono.
  const wide = below ? work.w - 2 * EDGE : w + 26;
  const capsule = (width, height, y) => {
    const fit = even(Math.min(width, wide));
    return { x: cx - fit / 2, y, w: fit, h: height, r: height / 2 };
  };
  const bar = capsule(Math.min(Math.max(w * 0.94, 300), 460), BAR, phone.y + h + NEAR);
  const column = (natural, side) => {
    const height = Math.min(natural, limit);
    const x = below ? cx + (side < 0 ? -SPACE / 2 - COLUMN : SPACE / 2) : side < 0 ? phone.x - GAP - COLUMN : phone.x + w + GAP;
    const y = below ? bar.y + BAR + NEAR : height > h ? cy - height / 2 : phone.y;
    return { x, y: Math.round(y), w: COLUMN, h: height };
  };
  return {
    phone, bar, below, limit,
    tag: capsule(tag, TAG, phone.y - NEAR - TAG),
    left: column(left, -1),
    right: column(right, 1),
  };
}
export const bounds = (rects) => grow(union(rects), EDGE);
