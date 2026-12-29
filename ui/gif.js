// GIF animado con una sola paleta. De cada cuadro se guarda solo lo que cambió respecto del anterior.

const CLEAR = 255; // índice que deja ver el cuadro anterior
const bin = (r, g, b) => ((r >> 3) << 10) | ((g >> 3) << 5) | (b >> 3);

/** Paleta de 255 colores para unas imágenes RGBA de muestra: divide el espacio por donde hay más colores distintos. */
export function palette(images) {
  const count = new Float64Array(32768);
  for (const data of images) for (let i = 0; i < data.length; i += 4) count[bin(data[i], data[i + 1], data[i + 2])]++;
  const colors = [];
  // La raíz evita que un fondo enorme se lleve toda la paleta.
  for (let i = 0; i < 32768; i++) if (count[i]) colors.push([(i >> 10) * 8 + 4, ((i >> 5) & 31) * 8 + 4, (i & 31) * 8 + 4, Math.sqrt(count[i])]);
  const spread = (list) => {
    let best = [0, 0];
    for (let c = 0; c < 3; c++) {
      let lo = 255, hi = 0, weight = 0;
      for (const p of list) { lo = Math.min(lo, p[c]); hi = Math.max(hi, p[c]); weight += p[3]; }
      const score = (hi - lo) * [0.8, 1, 0.6][c] * Math.cbrt(weight);
      if (hi > lo && score > best[1]) best = [c, score];
    }
    return best;
  };
  const boxes = [{ list: colors, by: spread(colors) }];
  while (boxes.length < CLEAR) {
    const next = boxes.reduce((a, b) => (b.by[1] > a.by[1] ? b : a));
    if (!next.by[1]) break;
    const list = next.list.sort((a, b) => a[next.by[0]] - b[next.by[0]]), half = list.reduce((n, p) => n + p[3], 0) / 2;
    let cut = 0;
    for (let sum = 0; cut < list.length - 1 && sum + list[cut][3] <= half; cut++) sum += list[cut][3];
    cut = Math.max(1, cut);
    boxes.splice(boxes.indexOf(next), 1, ...[list.slice(0, cut), list.slice(cut)].map((l) => ({ list: l, by: spread(l) })));
  }
  const out = new Uint8Array(768);
  boxes.forEach(({ list }, i) => {
    const total = list.reduce((n, p) => n + p[3], 0) || 1;
    for (let c = 0; c < 3; c++) out[i * 3 + c] = Math.round(list.reduce((n, p) => n + p[c] * p[3], 0) / total);
  });
  return { table: out, size: boxes.length };
}

/** Compresión LZW del formato. `table` y `stamps` se reutilizan entre cuadros. */
const table = new Uint16Array(1 << 20), stamps = new Uint32Array(1 << 20);
let stamp = 0;
function pack(pixels) {
  let out = new Uint8Array(pixels.length + 1024), size = 0, bits = 0, held = 0, width = 9, next = 258;
  const write = (code) => {
    held |= code << bits;
    bits += width;
    while (bits >= 8) {
      if (size === out.length) { const more = new Uint8Array(size * 2); more.set(out); out = more; }
      out[size++] = held & 255;
      held >>>= 8;
      bits -= 8;
    }
  };
  stamp++;
  write(256);
  let prefix = pixels[0];
  for (let i = 1; i < pixels.length; i++) {
    const key = (prefix << 8) | pixels[i];
    if (stamps[key] === stamp) { prefix = table[key]; continue; }
    write(prefix);
    if (next === 4096) { write(256); stamp++; width = 9; next = 258; }
    else { stamps[key] = stamp; table[key] = next; if (next++ === 1 << width) width++; }
    prefix = pixels[i];
  }
  write(prefix);
  write(257);
  if (bits) { width = 8 - bits; write(0); }
  // El formato quiere los datos en bloques de hasta 255 bytes.
  const blocks = new Uint8Array(size + Math.ceil(size / 255) + 1);
  let at = 0;
  for (let i = 0; i < size; i += 255) { const block = out.subarray(i, Math.min(size, i + 255)); blocks[at++] = block.length; blocks.set(block, at); at += block.length; }
  return blocks.subarray(0, at + 1);
}

/** Devuelve `frame(rgba, centésimas)`, que da los bytes de cada cuadro, y los de `head` y `tail`. */
export function gif(width, height, { table: colors, size }) {
  const nearest = new Int16Array(32768).fill(-1);
  const color = (r, g, b) => {
    const at = bin(r, g, b);
    if (nearest[at] >= 0) return nearest[at];
    let best = 0, most = Infinity;
    for (let i = 0; i < size; i++) {
      const d = 3 * (r - colors[i * 3]) ** 2 + 6 * (g - colors[i * 3 + 1]) ** 2 + (b - colors[i * 3 + 2]) ** 2;
      if (d < most) { most = d; best = i; }
    }
    return (nearest[at] = best);
  };
  const word = (n) => [n & 255, n >> 8];
  const shown = new Uint8ClampedArray(width * height * 4); // lo que se está viendo
  let first = true;
  return {
    head: Uint8Array.from([..."GIF89a"].map((c) => c.charCodeAt(0)).concat(word(width), word(height), [0xf7, 0, 0], [...colors], [0x21, 0xff, 11], [..."NETSCAPE2.0"].map((c) => c.charCodeAt(0)), [3, 1, 0, 0, 0])),
    tail: Uint8Array.of(0x3b),
    /** `null` si no cambió nada: entonces hay que alargar el cuadro anterior. */
    frame(data, delay) {
      // Las diferencias mínimas son ruido de la compresión y no se notan.
      const same = (i) => !first && Math.abs(data[i] - shown[i]) + Math.abs(data[i + 1] - shown[i + 1]) + Math.abs(data[i + 2] - shown[i + 2]) < 18;
      let left = width, right = -1, top = height, bottom = -1;
      for (let y = 0, i = 0; y < height; y++) for (let x = 0; x < width; x++, i += 4) {
        if (same(i)) continue;
        if (x < left) left = x;
        if (x > right) right = x;
        if (y < top) top = y;
        bottom = y;
      }
      if (right < 0) return null;
      const w = right - left + 1, h = bottom - top + 1, pixels = new Uint8Array(w * h);
      for (let y = 0, p = 0; y < h; y++) for (let x = 0; x < w; x++, p++) {
        const i = ((top + y) * width + left + x) * 4;
        if (same(i)) { pixels[p] = CLEAR; continue; }
        pixels[p] = color(data[i], data[i + 1], data[i + 2]);
        shown[i] = data[i]; shown[i + 1] = data[i + 1]; shown[i + 2] = data[i + 2];
      }
      first = false;
      const packed = pack(pixels);
      const out = new Uint8Array(19 + packed.length);
      out.set([0x21, 0xf9, 4, 0x05, ...word(delay), CLEAR, 0, 0x2c, ...word(left), ...word(top), ...word(w), ...word(h), 0, 8]);
      out.set(packed, 19);
      return out;
    },
  };
}
