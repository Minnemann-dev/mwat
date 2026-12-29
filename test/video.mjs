// node test/video.mjs — comprueba la estructura del MP4 y que el GIF se pueda volver a leer.
import assert from "node:assert/strict";
import { mp4 } from "../ui/mp4.js";
import { gif, palette } from "../ui/gif.js";

{
  const samples = Array.from({ length: 300 }, (_, i) => ({ size: 100 + i, duration: i % 50 === 49 ? 5 : 1, key: i % 120 === 0 }));
  const head = mp4({ width: 1080, height: 1920, scale: 60, samples, config: Uint8Array.of(1, 100, 0, 42), color: { primaries: "bt709", transfer: "bt709", matrix: "bt709", fullRange: false } });
  const view = new DataView(head.buffer);
  const boxes = (from, to) => { const out = {}; while (from < to) { const size = view.getUint32(from), name = String.fromCharCode(...head.subarray(from + 4, from + 8)); out[name] = [from + 8, from + size]; assert.ok(size >= 8, name); from += size; } return out; };
  const all = (() => { const out = {}; let at = 0; while (at < head.length) { const size = view.getUint32(at); out[String.fromCharCode(...head.subarray(at + 4, at + 8))] = [at + 8, at + size]; at += size; } return out; })();
  assert.deepEqual(Object.keys(all), ["ftyp", "moov", "mdat"], "el índice va delante");
  const inside = (box, ...names) => names.reduce((b, name) => boxes(...b)[name], box);
  const table = inside(all.moov, "trak", "mdia", "minf", "stbl"), stbl = boxes(...table);
  assert.equal(view.getUint32(stbl.stco[0] + 8), head.length, "los datos empiezan justo después");
  assert.equal(all.mdat[1] - all.mdat[0], samples.reduce((n, s) => n + s.size, 0));
  assert.equal(view.getUint32(stbl.stsz[0] + 8), 300);
  assert.deepEqual([0, 1, 2].map((i) => view.getUint32(stbl.stss[0] + 8 + i * 4)), [1, 121, 241]);
  let total = 0; const runs = view.getUint32(stbl.stts[0] + 4);
  for (let i = 0; i < runs; i++) total += view.getUint32(stbl.stts[0] + 8 + i * 8) * view.getUint32(stbl.stts[0] + 12 + i * 8);
  assert.equal(total, 324);
  assert.equal(view.getUint32(all.moov[0] + 8 + 12 + 4), 324, "duración");
}

/** Lector mínimo, para comprobar lo escrito. */
function readGif(bytes) {
  const word = (i) => bytes[i] | (bytes[i + 1] << 8), width = word(6), height = word(8), colors = bytes.subarray(13, 13 + 768);
  const screen = new Uint8Array(width * height * 3), frames = [];
  let at = 13 + 768, clear = -1, delay = 0;
  while (bytes[at] !== 0x3b) {
    if (bytes[at] === 0x21) {
      if (bytes[at + 1] === 0xf9) { clear = bytes[at + 3] & 1 ? bytes[at + 6] : -1; delay = word(at + 4); }
      for (at += 2; bytes[at]; at += bytes[at] + 1);
      at++;
      continue;
    }
    assert.equal(bytes[at], 0x2c);
    const [x, y, w, h] = [1, 3, 5, 7].map((i) => word(at + i));
    at += 11;
    const data = [];
    for (; bytes[at]; at += bytes[at] + 1) data.push(...bytes.subarray(at + 1, at + 1 + bytes[at]));
    at++;
    const pixels = []; let dict = [], size = 9, held = 0, bits = 0, old = null;
    const reset = () => { dict = Array.from({ length: 258 }, (_, i) => (i < 256 ? [i] : [])); size = 9; old = null; };
    reset();
    for (const byte of data) {
      held |= byte << bits; bits += 8;
      while (bits >= size) {
        const code = held & ((1 << size) - 1); held >>>= size; bits -= size;
        if (code === 256) { reset(); continue; }
        if (code === 257) { bits = -1e9; break; }
        const entry = dict[code] ?? [...old, old[0]];
        pixels.push(...entry);
        if (old && dict.length < 4096) dict.push([...old, entry[0]]);
        if (dict.length === 1 << size && size < 12) size++;
        old = entry;
      }
    }
    assert.equal(pixels.length, w * h, "todos los píxeles");
    pixels.forEach((p, i) => { if (p === clear) return; const to = ((y + Math.floor(i / w)) * width + x + (i % w)) * 3; for (let c = 0; c < 3; c++) screen[to + c] = colors[p * 3 + c]; });
    frames.push({ screen: screen.slice(), delay, area: w * h });
  }
  return { width, height, frames };
}
{
  const W = 97, H = 61;
  const image = (step) => { const d = new Uint8ClampedArray(W * H * 4); for (let y = 0, i = 0; y < H; y++) for (let x = 0; x < W; x++, i += 4) { const on = Math.hypot(x - 20 - step * 9, y - 30) < 12; d.set(on ? [230, 60 + step * 20, 40, 255] : [x * 2, y * 3, 90, 255], i); } return d; };
  const images = [0, 1, 2, 3].map(image), colors = palette(images), g = gif(W, H, colors);
  const parts = [g.head]; for (const i of images) parts.push(g.frame(i, 7));
  assert.equal(g.frame(images[3], 7), null, "un cuadro igual no ocupa nada");
  parts.push(g.tail);
  const { width, height, frames } = readGif(Uint8Array.from(parts.flatMap((p) => [...p])));
  assert.deepEqual([width, height, frames.length, frames[1].delay], [W, H, 4, 7]);
  assert.ok(frames[1].area < W * H, "solo se guarda lo que cambia");
  images.forEach((want, n) => { let error = 0; for (let i = 0; i < W * H; i++) for (let c = 0; c < 3; c++) error += Math.abs(want[i * 4 + c] - frames[n].screen[i * 3 + c]); assert.ok(error / (W * H * 3) < 7, `cuadro ${n}: diferencia media ${error / (W * H * 3)}`); });
  // Ruido: obliga a vaciar el diccionario varias veces.
  const noise = new Uint8ClampedArray(320 * 200 * 4); let seed = 1; for (let i = 0; i < noise.length; i++) noise[i] = (seed = (seed * 48271) % 2147483647) & 255;
  const many = palette([noise]), h = gif(320, 200, many), out = readGif(Uint8Array.from([...h.head, ...h.frame(noise, 5), ...h.tail]));
  assert.equal(out.frames.length, 1);
}
console.log("MP4 y GIF bien");
