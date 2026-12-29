// El estudio: dibuja cada cuadro del video y lo codifica. Corre aparte para no frenar la interfaz,
// a la que pide lo que solo ella alcanza (`film.js`): cuadros, marcos de teléfono y escribir en disco.
import { screenPath } from "./frame.js";
import { gif, palette } from "./gif.js";
import { mp4 } from "./mp4.js";
import { clamp, edit, SIZES } from "./timeline.js";

const FPS = 60;
/** Bits por segundo de cada calidad. */
const RATES = { small: 2.5e6, standard: 6e6, high: 14e6 };
const AHEAD = 24; // cuadros que se van leyendo por adelantado
const LONGEST = 15; // cuadros que puede durar una imagen quieta: más, y algunos reproductores se traban
const GIF_STEP = 4; // el GIF toma uno de cada tantos

const out = (t) => 1 - (1 - t) ** 3;
const oklch = (l, c, h, a = 1) => `oklch(${l} ${c.toFixed(3)} ${h.toFixed(1)} / ${a})`;

const asking = new Map();
let asked = 0;
/** Pide algo a la interfaz. */
const ask = (what, given = {}, transfer = []) => new Promise((ok, fail) => {
  asking.set(++asked, { ok, fail });
  postMessage({ ask: what, id: asked, ...given }, transfer);
});
onmessage = ({ data }) => {
  if (data.script) return void make(data).then((made) => postMessage({ ask: "done", made }), (e) => postMessage({ ask: "failed", error: String(e?.message ?? e) }));
  const { ok, fail } = asking.get(data.id);
  asking.delete(data.id);
  if ("error" in data) fail(data.error); else ok(data.value);
};

// --- Piezas ------------------------------------------------------------------

/** Colores del fondo y del texto que va encima. */
function scenery(background, [h, c]) {
  if (background === "light") return { ink: "#16171b", flat: "#eceef2", stops: ["#f8f9fb", "#dcdfe7"] };
  if (background === "dark") return { ink: "#fff", flat: "#17181b", stops: ["#26272c", "#0c0c0f"] };
  if (background[0] === "#") {
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(background.slice(i, i + 2), 16));
    return { ink: r * 0.299 + g * 0.587 + b * 0.114 > 150 ? "#16171b" : "#fff", flat: background, stops: [background, background] };
  }
  // Un tono sin color daría un fondo gris y triste.
  if (c < 0.03) [h, c] = [264, 0.1];
  return {
    ink: "#fff", flat: oklch(0.42, c * 0.85, h), stops: [oklch(0.55, c * 0.95, h - 8), oklch(0.33, c * 0.8 + 0.01, h + 22)],
    glows: [[0.08, 0.3, 0.75, oklch(0.7, c * 0.85, h - 32, 0.55)], [1, 0.95, 0.8, oklch(0.25, c * 0.9 + 0.01, h + 48, 0.7)]],
  };
}

function backdrop(W, H, { stops, glows = [] }) {
  const canvas = new OffscreenCanvas(W, H), c = canvas.getContext("2d");
  const base = c.createLinearGradient(W * 0.3, 0, W * 0.7, H);
  stops.forEach((color, i) => base.addColorStop(i, color));
  c.fillStyle = base;
  c.fillRect(0, 0, W, H);
  for (const [x, y, size, color] of glows) {
    const glow = c.createRadialGradient(W * x, H * y, 0, W * x, H * y, Math.max(W, H) * size);
    glow.addColorStop(0, color);
    glow.addColorStop(1, color.replace(/\/ [\d.]+/, "/ 0"));
    c.fillStyle = glow;
    c.fillRect(0, 0, W, H);
  }
  if (stops[0] === stops[1]) return canvas;
  // Un grano casi invisible: sin él, el degradado se vería a franjas al comprimirlo.
  const grain = new OffscreenCanvas(256, 256), g = grain.getContext("2d"), dots = g.createImageData(256, 256);
  for (let i = 0; i < dots.data.length; i += 4) dots.data.set(Math.random() < 0.5 ? [0, 0, 0, Math.random() * 7] : [255, 255, 255, Math.random() * 7], i);
  g.putImageData(dots, 0, 0);
  c.fillStyle = c.createPattern(grain, "repeat");
  c.fillRect(0, 0, W, H);
  return canvas;
}

/** Sombra de un teléfono, con sitio alrededor para que se difumine. */
function shadow({ totalW, totalH, outer, edge }) {
  const k = 0.5, pad = 90;
  const canvas = new OffscreenCanvas((totalW + pad * 2) * k, (totalH + pad * 2) * k), c = canvas.getContext("2d");
  c.scale(k, k);
  for (const [blur, y, a] of [[70, 34, 0.42], [16, 6, 0.3]]) {
    // Se dibuja fuera del lienzo: dentro solo cae su sombra.
    c.shadowColor = `rgb(0 0 0 / ${a})`;
    c.shadowBlur = blur * k;
    c.shadowOffsetX = 5000 * k;
    c.shadowOffsetY = y * k;
    c.beginPath();
    c.roundRect(pad + edge - 5000, pad + edge, totalW - edge * 2, totalH - edge * 2, outer);
    c.fill();
  }
  return { canvas, pad };
}

/** Parte un texto en líneas que quepan en `width`. */
function wrap(c, text, width) {
  const rows = [];
  for (const paragraph of text.split("\n")) {
    let row = "";
    for (const word of paragraph.replace(/ ([—–-]) /g, "\u00a0$1 ").split(/[ \t]+/)) {
      const longer = row ? `${row} ${word}` : word;
      if (row && c.measureText(longer).width > width) { rows.push(row); row = word; } else row = longer;
    }
    rows.push(row);
  }
  return rows;
}

const titles = new Map();
/** El tamaño más grande con que cabe un rótulo, y sus líneas, de un largo parecido entre sí. */
function title(c, text, { w, h }, side) {
  const key = `${w}×${h} ${text}`;
  if (titles.has(key)) return titles.get(key);
  let size = side ? 92 : 74, rows, wide = w;
  for (; ; size -= 3) {
    c.font = `700 ${size}px Inter`;
    c.letterSpacing = `${-size * 0.026}px`;
    rows = wrap(c, text, w);
    const fits = rows.length * size * 1.14 <= h && rows.every((r) => c.measureText(r).width <= w);
    if (size <= 30 || (fits && rows.length <= (side ? 5 : 2)) || (fits && size <= 56)) break;
  }
  for (let less = w; less > w / 3; less -= 12) { if (wrap(c, text, less).length > rows.length) break; wide = less; }
  const found = { size, rows: wrap(c, text, wide) };
  titles.set(key, found);
  return found;
}

function finger(c, { x, y, press, lift }, [h, tint]) {
  if (tint < 0.03) [h, tint] = [264, 0.16];
  const landed = out(press), r = 21 * (1.4 - 0.4 * landed), gone = out(lift);
  c.save();
  c.translate(x, y);
  const circle = (r) => { c.beginPath(); c.arc(0, 0, r, 0, 7); };
  if (lift > 0) {
    c.globalAlpha = 1 - gone;
    circle(21 + 20 * gone);
    c.lineWidth = 2.4;
    c.strokeStyle = oklch(0.62, tint, h, 0.9);
    c.stroke();
  }
  c.globalAlpha = landed * (1 - gone);
  circle(r);
  c.fillStyle = oklch(0.55, tint, h, 0.5);
  c.fill();
  c.lineWidth = 4.4;
  c.strokeStyle = "rgb(0 0 0 / .26)";
  c.stroke();
  c.lineWidth = 2.6;
  c.strokeStyle = "rgb(255 255 255 / .96)";
  c.stroke();
  c.restore();
}

/** El aviso que muestra la página. No sale en los cuadros, porque lo pone el teléfono. */
function notice(c, { question: { title, text, accept, refuse, value }, k, press, accept: yes }, g, dark, [h, tint]) {
  const w = Math.min(290, g.W * 0.9), inner = w - 32, ink = dark ? "#f4f4f6" : "#17181c";
  const block = (font, words) => { c.font = font; return words ? wrap(c, words, inner) : []; };
  c.letterSpacing = "0px";
  const head = block("650 14px Inter", title), body = block("400 14px Inter", text);
  const field = value === undefined ? 0 : 47, high = 18 + head.length * 20 + (body.length ? 9 + body.length * 20 : 0) + field + 14 + 42 + 15;
  c.save();
  c.globalAlpha *= out(k);
  c.translate(g.W / 2, g.H / 2);
  c.scale(0.94 + 0.06 * out(k), 0.94 + 0.06 * out(k));
  c.translate(-w / 2, -high / 2);
  const box = (x, y, w, h, r, color) => { c.beginPath(); c.roundRect(x, y, w, h, r); c.fillStyle = color; c.fill(); };
  c.shadowColor = "rgb(0 0 0 / .35)";
  c.shadowBlur = 60;
  box(0, 0, w, high, 24, dark ? oklch(0.27, tint * 0.35, h) : oklch(0.985, tint * 0.08, h));
  c.shadowColor = "transparent";
  let y = 18 + 15;
  c.fillStyle = ink;
  const write = (font, rows) => { c.font = font; for (const row of rows) { c.fillText(row, 16, y); y += 20; } };
  write("650 14px Inter", head);
  if (body.length) { y += 9; write("400 14px Inter", body); }
  if (field) { box(16, y - 6, inner, 38, 10, dark ? "rgb(255 255 255 / .1)" : "rgb(0 0 0 / .06)"); c.fillStyle = ink; c.fillText(wrap(c, value, inner - 20)[0], 26, y + 18); }
  const top = high - 15 - 42, each = refuse ? (inner - 8) / 2 : inner;
  const button = (x, words, main, pressed) => {
    box(x, top, each, 42, 13, main ? oklch(dark ? 0.82 : 0.5, tint * 0.9, h) : dark ? "rgb(255 255 255 / .1)" : "rgb(0 0 0 / .06)");
    if (pressed) box(x, top, each, 42, 13, `rgb(0 0 0 / ${0.16 * press})`);
    c.fillStyle = main ? (dark ? "#101114" : "#fff") : ink;
    c.font = `${main ? 600 : 400} 14px Inter`;
    c.textAlign = "center";
    c.fillText(words, x + each / 2, top + 26);
    c.textAlign = "start";
  };
  const right = refuse ? 16 + each + 8 : 16;
  if (refuse) button(16, refuse, false, press && !yes);
  button(right, accept, true, press && yes);
  if (press) finger(c, { x: (yes ? right : 16) + each / 2, y: top + 24, press, lift: 0 }, [h, tint]);
  c.restore();
}

// --- Montaje -----------------------------------------------------------------

async function make({ script, options }) {
  const font = new FontFace("Inter", "url(fonts/inter.woff2)", { weight: "100 900" });
  fonts.add(await font.load());
  const film = edit(script, options), { length, many } = film, [W, H] = SIZES[options.format];
  const first = film.at(0).phones[0].look;

  const colors = scenery(options.background, first.hue), scenic = backdrop(W, H, colors);
  // El fondo otra vez, pero solo bajo los rótulos: tapa el teléfono cuando se acerca a ellos.
  const veils = new Map();
  function veil(stage) {
    if (veils.has(stage)) return veils.get(stage);
    const { area, words } = stage, canvas = new OffscreenCanvas(W, H), v = canvas.getContext("2d");
    v.drawImage(scenic, 0, 0);
    v.globalCompositeOperation = "destination-in";
    const [from, to] = stage.side ? [words.x + words.w * 0.75, area.x + 10] : [words.y + words.h - 6, words.y + words.h + 90];
    const edge = stage.side ? v.createLinearGradient(from, 0, to, 0) : v.createLinearGradient(0, from, 0, to);
    edge.addColorStop(0, "#000");
    edge.addColorStop(1, "transparent");
    v.fillStyle = edge;
    v.fillRect(0, 0, W, H);
    veils.set(stage, canvas);
    return canvas;
  }

  // Cada aspecto del teléfono se dibuja una vez, con el detalle que pida el acercamiento mayor.
  let near = 1;
  for (let o = 0; o < length; o += 0.1) near = Math.max(near, 1 / film.at(o).view.w);
  const skins = new Map();
  for (const { look, k } of film.looks) {
    const { g } = look, scale = Math.min(4, k * near);
    skins.set(look, { image: await ask("skin", { look: { ...look, g: undefined }, scale }), shadow: shadow(g), path: screenPath(look.device, g, look.full) });
  }

  // Los cuadros se leen por adelantado y se sueltan en cuanto dejan de hacer falta.
  const pictures = new Map(), ready = new Map();
  const uses = (scene) => [...scene.phones.flatMap((p) => [p.frame, p.under, p.old?.frame]).filter((n) => n !== undefined), ...(scene.over ? uses(scene.over.scene) : [])];
  const want = (n) => {
    if (!pictures.has(n)) pictures.set(n, ask("frame", { n }).then((data) => createImageBitmap(new Blob([data], { type: "image/jpeg" }))).then((image) => ready.set(n, image)));
    return pictures.get(n);
  };
  const keep = (needed) => { for (const n of ready.keys()) if (!needed.has(n)) { ready.get(n).close(); ready.delete(n); pictures.delete(n); } };

  /** Un teléfono con su página. `alpha` y `turn` son para cuando cambia de aspecto. */
  function draw(c, { look, box, frame, under, fade = 1 }, { k = box.k, turn = 0, alpha = 1, rest } = {}) {
    const { g } = look, { image, shadow, path } = skins.get(look), { site } = g;
    c.save();
    c.translate(box.x + box.w / 2, box.y + box.h / 2);
    c.rotate(turn);
    c.scale(k, k);
    c.translate(-g.totalW / 2, -g.totalH / 2);
    c.globalAlpha *= alpha;
    c.drawImage(shadow.canvas, -shadow.pad, -shadow.pad, g.totalW + shadow.pad * 2, g.totalH + shadow.pad * 2);
    c.drawImage(image, 0, 0, g.totalW, g.totalH);
    c.translate(g.mx, g.my);
    c.save();
    c.clip(path, "evenodd");
    const opaque = c.globalAlpha;
    for (const [n, a] of [[under, 1], [frame, fade]]) {
      if (!ready.has(n)) continue;
      c.globalAlpha = opaque * a;
      c.drawImage(ready.get(n), site.x, site.y, site.w, site.h);
    }
    c.restore();
    rest?.(g);
    c.restore();
  }

  function paint(c, scene, scale = 1, flat = false) {
    c.setTransform(scale, 0, 0, scale, 0, 0);
    if (flat) { c.fillStyle = colors.flat; c.fillRect(0, 0, W, H); } else c.drawImage(scenic, 0, 0);
    const { stage } = scene, { words } = stage, { cx, cy, w, dim } = scene.view;
    c.save();
    c.translate(stage.center.cx, stage.center.cy);
    c.scale(1 / w, 1 / w);
    c.translate(-cx, -cy);
    for (const [i, phone] of scene.phones.entries()) {
      const { look, old, box, dialog, fingers } = phone;
      const over = (g) => {
        if (dialog) notice(c, dialog, g, look.dark, look.hue);
        c.translate(g.site.x, g.site.y);
        for (const f of fingers) finger(c, f, look.hue);
      };
      if (old) {
        // El nuevo aspecto aparece sobre el viejo, y este se va después: nunca se transparentan los dos.
        const angle = old.look.landscape === look.landscape ? 0 : look.landscape ? -Math.PI / 2 : Math.PI / 2;
        const k = old.box.k + (box.k - old.box.k) * old.k;
        draw(c, old, { k, turn: angle * old.k, alpha: clamp(2 - old.k * 2) });
        draw(c, phone, { k, turn: angle * (old.k - 1), alpha: clamp(old.k * 2), rest: over });
      } else draw(c, phone, { rest: over });
      if (dim[i] > 0.01) {
        const { g } = look;
        c.beginPath();
        c.roundRect(box.x + g.edge * box.k, box.y + g.edge * box.k, box.w - 2 * g.edge * box.k, box.h - 2 * g.edge * box.k, g.outer * box.k);
        c.fillStyle = `rgb(0 0 0 / ${dim[i]})`;
        c.fill();
      }
      if (many) {
        // El nombre se desvanece antes de que lo corte el velo del rótulo.
        const top = stage.center.cy + (box.y - 70 - cy) / w, said = stage.side || w > 0.99 ? 0 : Math.max(0, ...scene.captions.map((x) => x.k));
        c.globalAlpha = 1 - said * (1 - clamp((top - words.y - words.h - 40) / 50));
        label(c, look, box);
        c.globalAlpha = 1;
      }
    }
    c.restore();
    for (const { text, k, age } of scene.captions) {
      c.save();
      // El velo solo hace falta si el teléfono puede llegar hasta el texto.
      c.globalAlpha = k * clamp((1 / w - 1) / 0.12);
      if (c.globalAlpha && !flat) c.drawImage(veil(stage), 0, 0);
      const { size, rows } = title(c, text, words, stage.side);
      c.font = `700 ${size}px Inter`;
      c.letterSpacing = `${-size * 0.026}px`;
      c.fillStyle = colors.ink;
      c.globalAlpha = k;
      c.textAlign = stage.side ? "left" : "center";
      const x = stage.side ? words.x : words.x + words.w / 2, step = size * 1.14;
      rows.forEach((row, i) => c.fillText(row, x, words.y + words.h / 2 + (i - (rows.length - 1) / 2) * step + size * 0.36 + 26 * (1 - out(age))));
      c.restore();
    }
    if (scene.over) {
      // El capítulo anterior se va por encima del nuevo.
      const last = new OffscreenCanvas(Math.round(W * scale), Math.round(H * scale));
      paint(last.getContext("2d", { alpha: false }), scene.over.scene, scale, flat);
      c.setTransform(1, 0, 0, 1, 0, 0);
      c.globalAlpha = scene.over.k;
      c.drawImage(last, 0, 0);
      c.globalAlpha = 1;
    }
  }

  /** De quién es cada teléfono, cuando hay varios. */
  function label(c, { name, hue: [h, tint] }, { x, y, w }) {
    c.font = "600 25px Inter";
    c.letterSpacing = "-.3px";
    const wide = Math.min(w, c.measureText(name).width + 68), left = x + (w - wide) / 2, top = y - 70;
    c.beginPath();
    c.roundRect(left, top, wide, 48, 24);
    c.fillStyle = oklch(0.2, tint * 0.4, h, 0.78);
    c.fill();
    c.beginPath();
    c.arc(left + 25, top + 24, 7, 0, 7);
    c.fillStyle = oklch(0.76, tint, h);
    c.fill();
    c.fillStyle = "#fff";
    c.fillText(name, left + 43, top + 33, wide - 60);
  }

  const canvas = new OffscreenCanvas(W, H), c = canvas.getContext("2d", { alpha: false });
  c.imageSmoothingQuality = "high";
  const text = async (canvas, type, quality) => {
    const blob = await canvas.convertToBlob({ type, quality });
    return new Promise((ok) => { const reader = new FileReader(); reader.onload = () => ok(reader.result.split(",")[1]); reader.readAsDataURL(blob); });
  };
  if (options.still !== undefined) {
    const at = clamp(options.still, 0, length - 0.02), scene = film.at(at);
    await Promise.all(uses(scene).map(want));
    paint(c, scene);
    return { at, seconds: length, picture: await text(canvas, "image/jpeg", 0.9), png: options.png ? await text(canvas, "image/png") : null };
  }
  const tiny = options.gif ? new OffscreenCanvas(...(W > H ? [640, 360] : [360, 640])) : null, t = tiny?.getContext("2d", { alpha: false, willReadFrequently: true });
  if (t) t.imageSmoothingQuality = "high";
  const pixels = () => t.getImageData(0, 0, tiny.width, tiny.height).data;

  // Primero, las hojas con los momentos: cuatro en cada una, para que se lean. De ellos sale también la paleta del GIF.
  const EACH = 4, moments = film.moments(4 * EACH), columns = W > H ? 2 : 4, cell = W > H ? { w: 620, h: 349 } : { w: 324, h: 576 };
  const sheets = [], samples = [];
  let s;
  for (const [n, at] of moments.entries()) {
    const i = n % EACH;
    if (!i) {
      const count = Math.min(EACH, moments.length - n);
      const sheet = new OffscreenCanvas(Math.min(columns, count) * (cell.w + 8) + 8, Math.ceil(count / columns) * (cell.h + 34) + 8);
      sheets.push(sheet);
      s = sheet.getContext("2d");
      s.fillStyle = "#15161a";
      s.fillRect(0, 0, sheet.width, sheet.height);
      s.imageSmoothingQuality = "high";
    }
    const scene = film.at(at);
    await Promise.all(uses(scene).map(want));
    paint(c, scene);
    const x = 8 + (i % columns) * (cell.w + 8), y = 8 + Math.floor(i / columns) * (cell.h + 34);
    s.drawImage(canvas, x, y, cell.w, cell.h);
    s.font = "600 17px Inter";
    s.fillStyle = "#fff";
    s.fillText(`${at.toFixed(1)} s`, x + 4, y + cell.h + 21);
    if (tiny) { paint(t, scene, tiny.width / W, true); samples.push(pixels()); }
    keep(new Set());
  }

  const chunks = [], track = [];
  let details, broken;
  const encoder = new VideoEncoder({
    output(chunk, { decoderConfig } = {}) {
      details ??= decoderConfig;
      const data = new Uint8Array(chunk.byteLength);
      chunk.copyTo(data);
      chunks.push(data);
      track.push({ i: Math.round((chunk.timestamp * FPS) / 1e6), size: data.length, key: chunk.type === "key" });
    },
    error: (e) => (broken = e),
  });
  encoder.configure({ codec: "avc1.64002A", width: W, height: H, framerate: FPS, bitrate: RATES[options.quality] ?? RATES.standard, latencyMode: "quality", avc: { format: "avc" } });

  const total = Math.round(length * FPS), queue = [];
  const animation = tiny && gif(tiny.width, tiny.height, palette(samples));
  let ahead = 0, seen = "", since = -LONGEST, key = -Infinity, held = null, hundredths = 0, small = "";
  const packed = animation ? [animation.head] : [];
  const shorten = (n) => (typeof n === "number" ? Math.round(n * 2000) / 2000 : n);
  for (;;) {
    for (; queue.length < AHEAD && ahead < total; ahead++) {
      const scene = film.at(ahead / FPS);
      queue.push({ i: ahead, scene, needs: uses(scene) });
      queue.at(-1).needs.forEach(want);
    }
    const now = queue.shift();
    if (!now) break;
    const { i, scene } = now;
    await Promise.all(now.needs.map(want));
    if (broken) throw broken;
    // Dos cuadros iguales son uno que dura más.
    const summary = (s) => [s.view, s.captions, s.phones.map(({ look, box, old, ...p }) => [look.t, p, old?.k, old?.frame]), s.over && [s.over.k, summary(s.over.scene)]];
    const state = JSON.stringify(summary(scene), (_, v) => shorten(v));
    if (state !== seen || i - since >= LONGEST) {
      if (state !== seen) paint(c, scene);
      seen = state;
      since = i;
      const frame = new VideoFrame(canvas, { timestamp: Math.round((i * 1e6) / FPS), duration: 1e6 / FPS });
      const first = i - key >= FPS * 2;
      if (first) key = i;
      encoder.encode(frame, { keyFrame: first });
      frame.close();
      while (encoder.encodeQueueSize > 6 && !broken) await new Promise((ok) => encoder.addEventListener("dequeue", ok, { once: true }));
    }
    if (animation && i % GIF_STEP === 0) {
      const until = Math.round(((i + GIF_STEP) * 100) / FPS), delay = until - hundredths;
      hundredths = until;
      let data = null;
      if (state !== small) { paint(t, scene, tiny.width / W, true); data = animation.frame(pixels(), delay); }
      small = state;
      if (data) { if (held) packed.push(held.data); held = { data, delay }; }
      else { held.delay += delay; held.data[4] = held.delay & 255; held.data[5] = held.delay >> 8; }
    }
    keep(new Set(queue.flatMap((q) => q.needs)));
    if (i % 30 === 0) ask("progress", { done: i / total });
  }
  await encoder.flush();
  if (broken) throw broken;
  encoder.close();
  if (held) packed.push(held.data, animation.tail);

  if (track.some((s, n) => n && s.i <= track[n - 1].i)) throw Error("el codificador de este equipo desordena los cuadros");
  const list = track.map((s, n) => ({ ...s, duration: (track[n + 1]?.i ?? total) - s.i }));
  await save("mp4", [mp4({ width: W, height: H, scale: FPS, samples: list, config: new Uint8Array(details.description), color: details.colorSpace }), ...chunks]);
  if (animation) await save("gif", packed);
  const pictures64 = await Promise.all(sheets.map((sheet) => text(sheet, "image/jpeg", 0.84)));
  return { seconds: total / FPS, width: W, height: H, sheets: pictures64, chapters: script.chapters.map(({ name }, i) => ({ name, at: film.starts[i] })) };
}

/** Escribe un archivo por partes. */
async function save(name, parts) {
  const blob = new Blob(parts), STEP = 4 << 20;
  for (let at = 0; at < blob.size; at += STEP) {
    const data = await blob.slice(at, at + STEP).arrayBuffer();
    await ask("write", { name, data }, [data]);
  }
}
