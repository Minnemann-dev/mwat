// Montaje de una grabación: qué se ve en cada instante del video y desde dónde. Aquí solo hay
// cuentas y nada se dibuja, para poder comprobarlas aparte (test/timeline.mjs).
//
// Hay dos relojes: el de la grabación, en el que ocurrieron las cosas, y el del video, en el que
// los ratos muertos no existen. `source` pasa del segundo al primero, y `shown` al revés.
import { geometry } from "./frame.js";

export const SIZES = { tall: [1080, 1920], wide: [1920, 1080] };

const LEAD = 0.3; // lo que se ve antes de cada acción
const BREATH = 0.9; // y después
const PATIENCE = 1.2; // cuánto se espera a una página lenta a velocidad normal, y en qué queda el resto
const MOVE = 0.9; // lo que tarda la cámara en ir de un sitio a otro
const OPENING = 0.8;
const ENDING = 1.5;
const JOIN = 0.2; // fundido donde se cortó
const TURN = 0.55; // giro del teléfono
// Acercamiento a cada toque y el mayor posible, en píxeles del video por cada píxel de la página, y sus topes.
const NEAR = [2.4, 1.9];
const NEAREST = [4.2, 3.2];
const CROWDED = 1.6; // con varios teléfonos cada uno es más pequeño, y hace falta acercarse más
const DIM = 0.55; // cuánto se oscurecen los demás cuando se destaca uno
const BLEND = 0.35; // fundido entre un capítulo y el siguiente

export const clamp = (n, lo = 0, hi = 1) => Math.min(hi, Math.max(lo, n));
const mix = (a, b, k) => a + (b - a) * k;
const ease = (t) => (t < 0.5 ? 4 * t ** 3 : 1 - (2 - 2 * t) ** 3 / 2);
const last = (list, test) => { for (let i = list.length - 1; i >= 0; i--) if (test(list[i])) return list[i]; };

/** Ordena lo que se anotó: qué se vio en cada teléfono y qué se hizo. */
function read({ events, begin, end }) {
  const count = 1 + Math.max(0, ...events.map((e) => e.phone));
  const phones = Array.from({ length: count }, () => ({ frames: [], looks: [], dialogs: [], fingers: [] }));
  const held = phones.map(() => []); // dedos apoyados ahora
  const pinching = [];
  const acts = new Map(), inputs = [], cues = [], pages = [], notices = [];
  for (const e of [...events].sort((a, b) => a.t - b.t)) {
    const phone = phones[e.phone], { t } = e;
    if (e.kind === "frame") phone.frames.push(e);
    else if (e.kind === "look") phone.looks.push({ ...e, g: geometry(e.device, e.landscape, e.full) });
    else if (e.kind === "key") inputs.push(t);
    else if (e.kind === "page") pages.push(t);
    else if (e.kind === "caption" || e.kind === "camera") cues.push(e);
    else if (e.kind === "notice") notices.push(e);
    // El dedo dio en otra cosa y la página no se enteró: no se cuenta.
    else if (e.kind === "miss") phone.fingers.pop();
    else if (e.kind === "act") {
      if (e.on) acts.set(e.id, { from: t, to: end, last: t, tool: e.tool, phone: e.phone });
      else if (acts.has(e.id)) acts.get(e.id).to = t;
    } else if (e.kind === "touch") {
      inputs.push(t);
      e.points.forEach(([x, y], i) => {
        if (!held[e.phone][i]) phone.fingers.push((held[e.phone][i] = { phone: e.phone, path: [], up: end }));
        held[e.phone][i].path.push([t, x, y]);
      });
      for (const finger of held[e.phone].splice(e.points.length)) finger.up = t;
    } else if (e.kind === "pinch") {
      inputs.push(t);
      if (e.scale) pinching[e.phone] = e;
      else if (pinching[e.phone]) {
        // El navegador hizo el gesto por su cuenta: se dibujan los dedos que habrían hecho falta.
        const { t: from, x, y, scale } = pinching[e.phone];
        const [near, far] = scale > 1 ? [70 / Math.min(scale, 4), 70] : [70, 70 * Math.max(scale, 0.25)];
        for (const side of [-1, 1]) phone.fingers.push({ phone: e.phone, path: [[from, x + side * near, y], [t, x + side * far, y]], up: t });
      }
    } else if (e.kind === "dialog") {
      const open = phone.dialogs.at(-1);
      if (open && open.to === Infinity) open.to = t;
      if (e.question) phone.dialogs.push({ from: t, to: Infinity, question: e.question });
    } else if (e.kind === "answer") {
      inputs.push(t);
      if (phone.dialogs.length) {
        const asked = phone.dialogs.at(-1);
        Object.assign(asked, { pressed: t, accept: e.accept });
        // Lo escrito se ve desde que aparece el aviso: no se grabó cómo se escribía.
        if (e.text && asked.question.value !== undefined) asked.question = { ...asked.question, value: e.text };
      }
    }
  }
  // Cada acción recuerda cuándo se tocó algo por última vez: lo que siga es la página trabajando.
  const beats = [...acts.values()];
  const loose = [];
  for (const t of inputs) {
    const own = beats.find((b) => t >= b.from && t <= b.to);
    if (own) own.last = Math.max(own.last, t); else loose.push(t);
  }
  // Lo que hizo el usuario con sus manos se agrupa en gestos seguidos, hasta que la página se calma.
  const drawn = phones.flatMap((p) => p.frames.map((f) => f.t)).sort((a, b) => a - b);
  const calm = (t, most = 8) => { let at = t; for (const f of drawn) { if (f <= t) continue; if (f - at > 0.45 || f > t + most) break; at = f; } return at; };
  for (const t of loose) {
    const open = beats.at(-1);
    if (open?.tool === "hand" && t - open.last < 1.5) open.last = t;
    else beats.push({ from: t, last: t, tool: "hand" });
  }
  for (const b of beats) if (b.tool === "hand") b.to = Math.min(end, Math.max(b.last + 0.3, calm(b.last)));
  return { phones, beats: beats.sort((a, b) => a.from - b.from), cues, pages, notices, begin, end };
}

/** Lo que hace falta para leer un rótulo, en segundos. */
const reading = (text) => Math.max(1.6, text.split(/\s+/).length * 0.3 + 0.8);

/** Quita los ratos muertos. Devuelve los trozos de grabación que quedan y dónde va cada cosa. */
function cut({ beats, cues, notices, begin, end }, { realTime, whole, zoom, first = true, final = true }) {
  if (whole) beats = [{ from: begin, last: end, to: end, tool: "hold" }];
  const pieces = [], joins = [], captions = [], cameras = [], signs = [];
  let pointed = zoom === "none"; // la cámara la lleva la IA: los avisos no la mueven
  let out = 0, at = begin;
  const add = (to, length) => { if (length > 0.001) { pieces.push({ from: at, to, start: out, end: out + length }); out += length; } at = to; };
  const play = (to, length = to - at) => { if (to > at) add(to, length); };
  /** La imagen se detiene. */
  const hold = (length) => add(at, length);
  const skip = (to) => { if (to - at < 0.4) return play(to); joins.push(out); at = to; };
  const speak = (next) => {
    const now = captions.at(-1);
    if (now?.end === Infinity) {
      now.last = next === undefined && !now.seconds;
      hold(now.start + (now.seconds ?? reading(now.text)) - out);
      now.end = now.seconds ? now.start + now.seconds : out;
    }
    if (!next) return;
    captions.push({ text: next.text, seconds: next.seconds, start: out, end: Infinity });
    hold(0.6);
  };

  hold(first ? OPENING : BLEND + 0.15);
  const items = [...beats.map((b) => ({ ...b, t: b.from })), ...cues].sort((a, b) => a.t - b.t);
  for (const item of items) {
    if (item.kind === "caption") { speak(item.text ? item : null); continue; }
    if (item.kind === "camera") { cameras.push({ t: out, zone: item.zone, spot: item.spot, phone: item.phone }); pointed = zoom === "none" || !!item.zone; hold(MOVE); continue; }
    skip(Math.max(at, item.from - LEAD));
    play(realTime || item.tool === "hold" ? item.to : Math.min(item.to, item.last + PATIENCE));
    play(item.to, Math.min(item.to - at, PATIENCE));
    if (item.tool === "hold") continue;
    const next = beats.find((b) => b.from > item.from)?.from ?? end;
    // La imagen se detiene lo que haga falta para leer lo que la página acaba de avisar.
    const news = pointed ? [] : notices.filter((n) => n.t >= item.from && n.t <= item.to + 0.05).slice(0, 2);
    const starts = out;
    for (const n of news) { const start = Math.max(out, starts); signs.push({ start, end: start + MOVE + clamp(reading(n.text), 1.2, 3), zone: n.zone, phone: n.phone, t: n.t }); if (news.length > 1) hold(signs.at(-1).end - out); }
    const before = out;
    play(Math.min(at + BREATH, Math.max(at, next)));
    hold(Math.max(BREATH - (out - before), (signs.at(-1)?.end ?? 0) - out));
  }
  speak();
  hold(final ? ENDING : 0.4);
  // El último rótulo acompaña hasta el final.
  if (captions.at(-1)?.last) captions.at(-1).end = Infinity;
  return { pieces, joins, captions, cameras, signs, length: out };
}

/** Dónde va cada teléfono, y a qué parte del lienzo mira la cámara. */
function arrange(phones, captioned, format, many) {
  const [W, H] = SIZES[format];
  const wide = format === "wide";
  const margin = wide ? 60 : 84, gap = wide ? 90 : 40, names = many ? 78 : 0;
  // En un video ancho, si los teléfonos dejan sitio a su lado, ahí van los rótulos.
  const needs = phones.reduce((sum, p) => sum + Math.max(...p.looks.map(({ g }) => (g.totalW * (H - 2 * margin - names)) / g.totalH)), gap * (phones.length - 1));
  const side = captioned && wide && needs < W * 0.52, left = Math.min(W * 0.52, W - margin - needs);
  const area = side ? { x: left, y: margin, w: W - margin - left, h: H - 2 * margin } : { x: margin, y: margin, w: W - 2 * margin, h: H - 2 * margin };
  const words = side ? { x: 120, y: margin, w: left - 190, h: H - 2 * margin } : { x: margin, y: margin * 0.8, w: W - 2 * margin, h: wide ? 130 : 230 };
  if (captioned && !side) { const band = words.y + words.h - margin + 40; area.y += band; area.h -= band; }
  area.y += names;
  area.h -= names;

  // Cada uno en su hueco, del ancho que llegue a necesitar, y todos juntos en el centro.
  const each = (area.w - gap * (phones.length - 1)) / phones.length;
  const fit = (g) => Math.min(each / g.totalW, area.h / g.totalH);
  const widths = phones.map((p) => (many ? Math.max(...p.looks.map((l) => l.g.totalW * fit(l.g))) : area.w));
  let x = area.x + (area.w - widths.reduce((a, b) => a + b, gap * (phones.length - 1))) / 2;
  const cells = widths.map((w) => { const cell = { x, w }; x += w + gap; return cell; });
  const box = (phone, { g }) => {
    const k = fit(g), w = g.totalW * k, h = g.totalH * k;
    return { x: cells[phone].x + (cells[phone].w - w) / 2, y: area.y + (area.h - h) / 2, w, h, k, g };
  };
  return { W, H, area, words, side, box, center: { cx: area.x + area.w / 2, cy: area.y + area.h / 2 } };
}

/** Recorrido de la cámara. Una vista es el punto que queda en el centro de `area` y `w`, la inversa del zoom. */
function shoot({ phones, beats, pages }, { cameras, signs, shown, source }, stage, zoom) {
  const { area, box, center } = stage, lit = phones.map(() => 0), whole = { ...center, w: 1, dim: lit };
  let home = whole; // adonde vuelve la cámara: la vista general o el teléfono destacado
  const reach = phones.length > 1 ? CROWDED : 1;
  const lookAt = (phone, t) => last(phones[phone].looks, (l) => l.t <= t) ?? phones[phone].looks[0];
  /** Vista que enseña de cerca una zona del sitio, sin asomarse más allá del teléfono. */
  const near = (phone, t, [x, y, w, h], [detail, most]) => {
    const b = box(phone, lookAt(phone, t)), at = (n, side, from) => from + (side + n) * b.k;
    const { g } = b, cx = at(x + w / 2, g.mx + g.site.x, b.x), cy = at(y + h / 2, g.my + g.site.y, b.y);
    const z = clamp(Math.min((area.w * 0.92) / (w * b.k), (area.h * 0.62) / (h * b.k), detail / b.k), 1, home === whole ? most * reach : most / home.w);
    const keep = (c, from, size, view) => { const half = view / 2 / z, slack = 26 / z; return size + 2 * slack <= 2 * half ? from + size / 2 : clamp(c, from + half - slack, from + size - half + slack); };
    return { cx: keep(cx, b.x, b.w, area.w), cy: keep(cy, b.y, b.h, area.h), w: 1 / z, phone, dim: home.dim, zone: { cx, cy, w: w * b.k, h: h * b.k } };
  };
  /** Un teléfono entero, lo más grande que quepa, y los demás a oscuras. */
  const spot = (phone, t) => {
    const b = box(phone, lookAt(phone, t)), z = clamp(Math.min((area.w * 0.98) / b.w, (area.h * 1.02) / b.h), 1, 4);
    return { cx: b.x + b.w / 2, cy: b.y + b.h / 2, w: 1 / z, phone, dim: phones.map((_, i) => (i === phone ? 0 : DIM)) };
  };

  const moves = [];
  let view = null, free = 0; // vista actual, si no es la general, y desde cuándo puede moverse
  const go = (t, to, by = Infinity) => {
    const start = Math.max(free, t), length = clamp(by - start, 0.45, MOVE);
    moves.push({ t: start, length, to: to ?? home });
    view = to;
    free = start + length;
  };
  const taps = zoom === "none" ? [] : phones.flatMap((p) => p.fingers).map((f) => {
    const [[t, x, y]] = f.path;
    // Mientras se escribe, la cámara se queda en el campo.
    const typing = beats.find((b) => b.tool === "type" && t >= b.from && t <= b.to);
    return { start: f.start, end: typing ? shown(typing.to) : f.end, phone: f.phone, t, x, y, far: f.path.some(([, a, b]) => Math.hypot(a - x, b - y) > 24) };
  }).sort((a, b) => a.start - b.start);
  const leaves = pages.map(shown);
  const cues = [...taps, ...signs.map((s) => ({ ...s, sign: true })), ...cameras.map((c) => ({ ...c, start: c.t, camera: true }))].sort((a, b) => a.start - b.start);
  let forced = false;
  for (const [i, p] of cues.entries()) {
    if (p.camera) {
      forced = !!p.zone;
      home = p.spot ? spot(p.phone, source(p.start)) : whole;
      go(p.start, p.zone ? near(p.phone, source(p.start), p.zone, NEAREST) : null);
      continue;
    }
    // Con un teléfono destacado, lo que pasa en los demás no mueve la cámara.
    if (forced || (home !== whole && home.phone !== p.phone)) continue;
    const wanted = p.sign ? near(p.phone, p.t, p.zone, NEAREST) : p.far ? null : near(p.phone, p.t, [p.x, p.y, 1, 1], NEAR);
    if (p.sign) {
      const { w, cx, cy } = view ?? home, { zone } = wanted;
      const hidden = (c, size, from, all) => Math.abs(c - from) + size / 2 > (all * w) / 2 + 12;
      // Solo si así se lee mejor: más cerca, o algo que desde aquí no se ve.
      if (wanted.w < w * 0.85 || hidden(zone.cx, zone.w, cx, area.w) || hidden(zone.cy, zone.h, cy, area.h)) go(p.start, wanted.w < home.w * 0.97 ? wanted : null);
    } else if (wanted?.w < home.w * 0.9) {
      // Si ya se ve bien desde donde está, la cámara no se mueve.
      const seen = view && view.phone === p.phone && Math.abs(wanted.cx - view.cx) < (area.w * view.w) / 4 && Math.abs(wanted.cy - view.cy) < (area.h * view.w) / 4;
      const late = p.start - Math.max(free, p.start - MOVE - 0.05) < 0.4;
      if (!seen && !(late && !view)) go(p.start - MOVE - 0.05, wanted, p.start - 0.05);
    } else if (view) go(p.start - MOVE, null, p.start);
    free = Math.max(free, p.end + 0.3);
    const next = cues[i + 1], leave = leaves.find((t) => t >= p.start - 0.05 && t < (next?.start ?? Infinity));
    if (view && (leave !== undefined || !next || next.start - p.end > 3.4)) go(Math.max(p.end + 0.4, leave ?? 0), null);
  }

  const at = (list, o) => {
    let v = whole;
    for (const m of list) {
      if (o < m.t) break;
      const k = ease(clamp((o - m.t) / m.length));
      v = { cx: mix(m.from.cx, m.to.cx, k), cy: mix(m.from.cy, m.to.cy, k), w: mix(m.from.w, m.to.w, k), dim: m.to.dim.map((d, i) => mix(m.from.dim[i], d, k)) };
    }
    return v;
  };
  const path = [];
  for (const m of moves) path.push({ ...m, from: at(path, m.t) });
  return (o) => at(path, o);
}

/** Todo el montaje. `at(o)` describe lo que se ve en el segundo `o` del video. Los capítulos se montan por
 *  separado, cada uno con sus teléfonos, y se funden uno con otro. */
export function edit(script, options = {}) {
  const chapters = script.chapters ?? [script];
  const captioned = chapters.some((c) => c.events.some((e) => e.kind === "caption" && e.text));
  // Con el nombre puesto, si en algún capítulo hay varios: así se sabe siempre de quién es cada teléfono.
  const many = chapters.some((c) => c.events.some((e) => e.phone > 0));
  const parts = chapters.map((c, i) => part(c, { format: "tall", zoom: "auto", ...options, captioned, many, first: i === 0, final: i === chapters.length - 1 }));
  let length = 0;
  for (const p of parts) { p.start = length; length += p.length; }
  const which = (o) => Math.max(0, parts.findLastIndex((p) => p.start <= o));
  if (parts.length === 1) return parts[0];
  return {
    length, many, starts: parts.map((p) => p.start), looks: parts.flatMap((p) => p.looks), captions: parts.flatMap((p) => p.captions),
    moments: (most) => thin(parts.flatMap((p) => p.marks.map((m) => ({ ...m, t: m.t + p.start }))), most),
    at(o) {
      const i = which(o), t = o - parts[i].start, scene = parts[i].at(t);
      if (i && t < BLEND) scene.over = { scene: parts[i - 1].at(parts[i - 1].length - 1e-3), k: 1 - ease(t / BLEND) };
      return scene;
    },
  };
}

/** Deja como mucho `most` momentos: primero sobran los pasos sin nada que leer. */
function thin(marks, most) {
  let list = [...marks].sort((a, b) => a.t - b.t);
  list = list.filter((m, i) => !(m.plain && list.some((o, j) => j !== i && Math.abs(o.t - m.t) < 0.6 && (!o.plain || j < i))));
  while (list.length > most) {
    const plain = list.filter((m, i) => m.plain && i && i < list.length - 1), pool = plain.length ? plain : list.slice(1, -1);
    // Sale el que está más cerca de sus vecinos.
    const gap = (m) => { const i = list.indexOf(m); return list[i + 1].t - list[i - 1].t; };
    list.splice(list.indexOf(pool.reduce((a, b) => (gap(b) < gap(a) ? b : a))), 1);
  }
  return list.map((m) => m.t);
}

function part(script, options) {
  const { format, zoom, captioned, many } = options;
  const film = read(script);
  const { pieces, joins, captions, cameras, signs, length } = cut(film, options);
  const piece = (o) => { let lo = 0, hi = pieces.length - 1; while (lo < hi) { const m = (lo + hi + 1) >> 1; if (pieces[m].start <= o) lo = m; else hi = m - 1; } return pieces[lo]; };
  const source = (o) => { const p = piece(o); return mix(p.from, p.to, clamp((o - p.start) / (p.end - p.start))); };
  const shown = (t) => { const p = pieces.find((p) => p.to >= t && p.to > p.from); return p ? mix(p.start, p.end, clamp((t - p.from) / (p.to - p.from))) : length; };
  // Lo que dibuja el montaje se mueve con el reloj del video: aunque la página esté detenida, un dedo termina de irse.
  for (const { fingers, looks, dialogs } of film.phones) {
    for (const f of fingers) Object.assign(f, { start: shown(f.path[0][0]), end: shown(f.up) });
    for (const l of looks) l.start = shown(l.t);
    for (const d of dialogs) Object.assign(d, { start: shown(d.from), push: d.pressed && shown(d.pressed) });
  }
  const stage = arrange(film.phones, captioned, format, many);
  const camera = shoot(film, { cameras, signs, shown, source }, stage, zoom);

  /** Último cuadro dibujado antes de `t` que corresponde a ese aspecto del teléfono. */
  const frame = (phone, look, t) => {
    const fits = (f) => Math.abs(f.w - look.g.site.w) < 2 && Math.abs(f.h - look.g.site.h) < 2;
    const frames = film.phones[phone].frames;
    let lo = 0, hi = frames.length;
    while (lo < hi) { const m = (lo + hi) >> 1; if (frames[m].t <= t) lo = m + 1; else hi = m; }
    for (let i = lo - 1; i >= 0; i--) if (fits(frames[i])) return frames[i].n;
    return frames.slice(lo).find(fits)?.n;
  };

  function phoneAt(i, o, s, before, fade) {
    const { looks, dialogs, fingers } = film.phones[i];
    const n = Math.max(0, looks.findLastIndex((l) => l.t <= s)), look = looks[n];
    const turn = n > 0 ? clamp((o - look.start) / TURN) : 1;
    const dialog = dialogs.find((d) => d.from <= s && s < d.to);
    return {
      look, box: stage.box(i, look), frame: frame(i, look, s), fade,
      // Lo que se veía antes de un corte, que se funde con lo de ahora.
      under: fade < 1 ? frame(i, look, before) : undefined,
      old: turn < 1 ? { look: looks[n - 1], box: stage.box(i, looks[n - 1]), frame: frame(i, looks[n - 1], look.t), k: ease(turn) } : undefined,
      dialog: dialog && { ...dialog, k: clamp((o - dialog.start) / 0.16), press: dialog.push ? clamp((o - dialog.push) / 0.2) : 0 },
      fingers: fingers.filter((f) => o > f.start - 0.22 && o < f.end + 0.34).map(({ path, start, end }) => {
        const j = path.findIndex(([t]) => t > s);
        const [t0, x0, y0] = path[j < 0 ? path.length - 1 : Math.max(0, j - 1)], [t1, x1, y1] = path[j < 0 ? path.length - 1 : j];
        const k = t1 > t0 ? clamp((s - t0) / (t1 - t0)) : 0;
        return { x: mix(x0, x1, k), y: mix(y0, y1, k), press: clamp(1 - (start - o) / 0.22), lift: clamp((o - end) / 0.34) };
      }),
    };
  }

  /** Momentos que resumen el video: cada rótulo, cada aviso y cómo quedó la pantalla tras cada acción. */
  const marks = [
    { t: 0, plain: true }, { t: length - 0.1, plain: true },
    ...film.beats.filter((b) => b.tool !== "hold").map((b) => ({ t: clamp(shown(b.to) + BREATH * 0.7, 0, length - 0.1), plain: true })),
    // Un rótulo se mira al final, cuando ya pasó lo que anuncia.
    ...captions.map((c) => ({ t: clamp(Math.min(c.end, length) - 0.3, c.start + 0.4, length - 0.1) })),
    ...signs.map((s) => ({ t: Math.min(length - 0.1, s.end - 0.3) })),
  ];

  return {
    length, stage, many, captions, marks, moments: (most) => thin(marks, most), starts: [0], source, shown,
    looks: film.phones.flatMap((p, i) => p.looks.map((look) => ({ look, k: stage.box(i, look).k }))),
    at(o) {
      const s = source(o), join = last(joins, (j) => j <= o);
      const fade = join === undefined ? 1 : clamp((o - join) / JOIN);
      const before = fade < 1 ? last(pieces, (p) => p.end <= join + 1e-6)?.to ?? s : s;
      return {
        view: camera(o), stage,
        phones: film.phones.map((_, i) => phoneAt(i, o, s, before, fade)),
        captions: captions.filter((c) => o >= c.start && o < c.end + 0.25).map((c) => ({ text: c.text, k: Math.min(clamp((o - c.start) / 0.35), 1 - clamp((o - c.end) / 0.25)), age: clamp((o - c.start) / 0.5) })),
      };
    },
  };
}
