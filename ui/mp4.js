// Contenedor MP4 para un video H.264. El índice va delante, para que se pueda ver sin tenerlo entero.
const letters = (text) => Uint8Array.from(text, (c) => c.charCodeAt(0));
const u16 = (...all) => Uint8Array.from(all.flatMap((n) => [(n >> 8) & 255, n & 255]));
const u32 = (...all) => { const out = new Uint8Array(all.length * 4), view = new DataView(out.buffer); all.forEach((n, i) => view.setUint32(i * 4, n)); return out; };
const join = (parts) => {
  const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let at = 0;
  for (const p of parts) { out.set(p, at); at += p.length; }
  return out;
};
const box = (name, ...parts) => { const body = join(parts); return join([u32(body.length + 8), letters(name), body]); };
/** Caja con versión e indicadores. */
const full = (name, flags, ...parts) => box(name, u32(flags), ...parts);
const zeros = (n) => new Uint8Array(n);
const STRAIGHT = u32(0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x40000000);

// Códigos de color de la norma H.273.
const PRIMARIES = { bt709: 1, bt470bg: 5, smpte170m: 6, bt2020: 9, smpte432: 12 };
const TRANSFER = { bt709: 1, smpte170m: 6, linear: 8, "iec61966-2-1": 13 };
const MATRIX = { rgb: 0, bt709: 1, bt470bg: 5, smpte170m: 6, "bt2020-ncl": 9 };

/** Todo lo que va delante de los datos. `samples` son los cuadros en orden: `{ size, duration, key }`, con la
 *  duración en partes de `scale` por segundo; `config` es la descripción que da el codificador. */
export function mp4({ width, height, scale, samples, config, color }) {
  const length = samples.reduce((n, s) => n + s.duration, 0);
  const bytes = samples.reduce((n, s) => n + s.size, 0);
  const runs = [];
  for (const { duration } of samples) { if (runs.at(-1)?.[1] === duration) runs.at(-1)[0]++; else runs.push([1, duration]); }
  const keys = samples.flatMap((s, i) => (s.key ? [i + 1] : []));
  const nclx = color && box("colr", letters("nclx"), u16(PRIMARIES[color.primaries] ?? 1, TRANSFER[color.transfer] ?? 1, MATRIX[color.matrix] ?? 1), [color.fullRange ? 128 : 0]);
  const entry = box("avc1", zeros(6), u16(1), zeros(16), u16(width, height), u32(0x480000, 0x480000, 0), u16(1), zeros(32), u16(24, 0xffff), box("avcC", config), ...(nclx ? [nclx] : []));
  const type = box("ftyp", letters("isom"), u32(512), letters("isomiso2avc1mp41"));
  const index = (offset) => box("moov",
    full("mvhd", 0, u32(0, 0, scale, length, 0x10000), u16(0x100, 0), zeros(8), STRAIGHT, zeros(24), u32(2)),
    box("trak",
      full("tkhd", 3, u32(0, 0, 1, 0, length), zeros(8), u16(0, 0, 0, 0), STRAIGHT, u32(width * 0x10000, height * 0x10000)),
      box("mdia",
        full("mdhd", 0, u32(0, 0, scale, length), u16(0x55c4, 0)),
        full("hdlr", 0, zeros(4), letters("vide"), zeros(12), letters("MWAT\0")),
        box("minf",
          full("vmhd", 1, zeros(8)),
          box("dinf", full("dref", 0, u32(1), full("url ", 1))),
          box("stbl",
            full("stsd", 0, u32(1), entry),
            full("stts", 0, u32(runs.length, ...runs.flat())),
            full("stss", 0, u32(keys.length, ...keys)),
            full("stsc", 0, u32(1, 1, samples.length, 1)),
            full("stsz", 0, u32(0, samples.length), u32(...samples.map((s) => s.size))),
            full("stco", 0, u32(1, offset)))))));
  // El tamaño del índice no depende de lo que diga: se calcula una vez para saber dónde empiezan los datos.
  const start = type.length + index(0).length + 8;
  return join([type, index(start), u32(bytes + 8), letters("mdat")]);
}
