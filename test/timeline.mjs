// node test/timeline.mjs — monta grabaciones inventadas y comprueba el ritmo, los cortes, la cámara y los rótulos.
import assert from "node:assert/strict";
import { edit } from "../ui/timeline.js";

const device = { id: "iphone-16-pro", name: "iPhone 16 Pro", os: "ios", cutout: "island", radius: 62, status: 62, width: 402, height: 874, dpr: 3, body: "#a89a88" };
const look = (t, extra = {}) => ({ t, phone: 0, kind: "look", device, landscape: false, full: false, dark: true, host: "localhost", name: "Ana", tone: "blue", ...extra });
let n = 0;
const frame = (t, extra = {}) => ({ t, phone: 0, kind: "frame", n: n++, w: 402, h: 678, ...extra });
let id = 0;
/** Una acción de la IA: empieza, toca y termina cuando la página se calma. */
const act = (tool, from, to, ...inside) => { id++; return [{ t: from, phone: 0, kind: "act", id, on: true, tool }, ...inside, { t: to, phone: 0, kind: "act", id, on: false }]; };
const touch = (t, ...points) => ({ t, phone: 0, kind: "touch", points });
const tap = (from, x, y, to = from + 0.6) => act("tap", from, to, touch(from + 0.2, [x, y]), touch(from + 0.29));
const script = (events, begin = 1, end = 100) => ({ begin, end, events: [look(0.1), frame(0.5), ...events] });
const near = (a, b, by = 0.06) => assert.ok(Math.abs(a - b) <= by, `${a} no es ${b}`);
/** Muchos instantes del video, para lo que debe cumplirse siempre. */
const every = (m, step = 1 / 30) => Array.from({ length: Math.floor(m.length / step) }, (_, i) => i * step);

{ // Los ratos muertos desaparecen: tres toques separados por 20 s caben en pocos segundos.
  const m = edit(script([...tap(10, 200, 300), frame(10.4), ...tap(30, 200, 320), frame(30.4), ...tap(50, 200, 340), frame(50.4)]));
  assert.ok(m.length > 6 && m.length < 9.5, `dura ${m.length}`);
  let before = -1;
  for (const o of every(m)) { const s = m.source(o); assert.ok(s >= before - 1e-9, "el tiempo no retrocede"); before = s; }
  for (const t of [10.2, 30.2, 50.2]) near(m.source(m.shown(t)), t, 0.01);
  assert.equal(m.at(m.shown(10.35)).phones[0].fingers.length, 1, "se ve el dedo");
  assert.equal(m.at(m.shown(10.2) - 0.6).phones[0].fingers.length, 0);
}
{ // Si se actúa nada más empezar, el dedo no sale desde el primer cuadro; y si se encadenan toques, ninguno se queda pegado.
  const m = edit(script([...tap(1.02, 200, 300, 1.4), ...tap(1.45, 210, 320, 1.8), ...tap(1.85, 100, 320, 2.2)], 1, 2.3));
  assert.equal(m.at(0.1).phones[0].fingers.length, 0);
  assert.equal(m.at(m.length - 0.1).phones[0].fingers.length, 0);
  assert.ok(Math.max(...every(m).map((o) => m.at(o).phones[0].fingers.length)) <= 2);
  for (const lift of [1.31, 1.74, 2.14]) assert.equal(m.at(m.shown(lift) + 0.36).phones[0].fingers.filter((f) => f.lift).length, 0, "la onda termina");
}
{ // Una carga de 12 s se acorta, salvo que se pida el tiempo real.
  const slow = () => script([...act("tap", 10, 22, touch(10.2, [200, 300]), touch(10.3)), frame(21.5)]);
  const quick = edit(slow()), real = edit(slow(), { realTime: true });
  assert.ok(quick.length < 7, `acortada dura ${quick.length}`);
  assert.ok(real.length > 14, `real dura ${real.length}`);
}
{ // Sin quitar las pausas, dura lo que duró.
  const m = edit(script([...tap(10, 200, 300), ...tap(30, 200, 320)], 1, 35), { whole: true });
  near(m.length, 34 + 2.3, 0.1);
  near(m.source(m.shown(20)), 20, 0.01);
}
{ // Una pausa a propósito se respeta entera.
  const base = edit(script(tap(10, 200, 300))).length;
  near(edit(script([...tap(10, 200, 300), ...act("hold", 14, 17)])).length - base, 3.3, 0.35);
}
{ // Un rótulo dura lo que se tarda en leer, aunque no pase nada más.
  const text = "Escribe tu correo y entra sin contraseña en un momento";
  const m = edit(script([{ t: 5, phone: 0, kind: "caption", text }, { t: 6, phone: 0, kind: "caption", text: "Listo" }]));
  const seen = every(m).filter((o) => m.at(o).captions.some((c) => c.text === text && c.k > 0.9)).length / 30;
  assert.ok(seen > 3 && seen < 5, `se lee ${seen} s`);
  assert.ok(every(m).every((o) => m.at(o).captions.filter((c) => c.k > 0.9).length <= 1), "nunca dos a la vez");
  assert.equal(m.at(m.length - 0.01).captions[0]?.text, "Listo", "el último acompaña hasta el final");
  assert.equal(edit(script([{ t: 5, phone: 0, kind: "caption", text }, { t: 6, phone: 0, kind: "caption", text: "" }, ...tap(8, 200, 300)])).at(1e3).captions.length, 0, "salvo que se quite");
  const timed = edit(script([{ t: 5, phone: 0, kind: "caption", text: "Hola", seconds: 4 }]));
  near(timed.captions[0].end - timed.captions[0].start, 4);
  assert.ok(timed.length > 4.5);
}
{ // La cámara llega antes que el dedo, no se asoma fuera del teléfono y vuelve al final.
  for (const format of ["tall", "wide"]) {
    const m = edit(script([...tap(10, 60, 80), ...tap(30, 350, 640)]), { format });
    const { stage } = m, whole = m.at(0).view;
    assert.equal(whole.w, 1);
    for (const t of [10.2, 30.2]) {
      const o = m.shown(t), { view, phones: [p] } = m.at(o), [f] = p.fingers;
      assert.ok(view.w < 0.85, `${format}: de cerca al tocar (${view.w})`);
      const x = p.box.x + (p.box.g.mx + p.box.g.site.x + f.x) * p.box.k, y = p.box.y + (p.box.g.my + p.box.g.site.y + f.y) * p.box.k;
      assert.ok(Math.abs(x - view.cx) < (stage.area.w * view.w) / 2 && Math.abs(y - view.cy) < (stage.area.h * view.w) / 2, `${format}: el dedo está a la vista`);
    }
    near(m.at(m.length - 0.05).view.w, 1, 1e-6);
    // Sin saltos: de un cuadro al siguiente se mueve poco.
    const views = every(m, 1 / 60).map((o) => m.at(o).view);
    for (let i = 1; i < views.length; i++) assert.ok(Math.abs(views[i].w - views[i - 1].w) < 0.03 && Math.abs(views[i].cy - views[i - 1].cy) < 45, `${format}: salto en ${i / 60}`);
    const still = edit(script(tap(10, 60, 80)), { format, zoom: "none" });
    assert.ok(every(still).every((o) => still.at(o).view.w === 1), "sin zoom automático");
  }
}
{ // La cámara que pide la IA manda sobre la automática hasta que la suelta.
  const camera = (t, zone) => ({ t, phone: 0, kind: "camera", zone });
  const m = edit(script([camera(5, [20, 100, 160, 60]), ...tap(10, 350, 640), camera(20, null), ...tap(30, 60, 80)]));
  const forced = m.at(m.shown(10.2)).view;
  assert.ok(forced.w < 0.6, `más cerca que un toque (${forced.w})`);
  assert.ok(m.at(m.shown(30.2)).view.w < 0.85, "vuelve a seguir los toques");
}
{ // Desplazarse se ve con el teléfono entero.
  const swipe = act("scroll", 20, 21.5, touch(20.2, [200, 500]), touch(20.5, [200, 350]), touch(20.8, [200, 150]), touch(20.9));
  const m = edit(script([...tap(10, 60, 80), ...swipe]));
  near(m.at(m.shown(20.4)).view.w, 1, 0.02);
  const [f] = m.at(m.shown(20.35)).phones[0].fingers;
  near(f.y, 425, 12);
}
{ // Al girar, cada cuadro va con el aspecto que le toca.
  const m = edit(script([...act("configure", 10, 11.5), look(10.3, { landscape: true }), frame(10.6, { w: 750, h: 331 })]), { format: "wide" });
  const turning = m.at(m.shown(10.5)).phones[0];
  assert.ok(turning.old && turning.old.k > 0 && turning.old.k < 1, "se ve girar");
  const g = m.at(m.length).phones[0];
  assert.ok(g.look.landscape && !g.old);
}
{ // Varios teléfonos caben, no se pisan y tienen sitio para su nombre.
  for (const format of ["tall", "wide"]) for (const count of [2, 3]) {
    const others = Array.from({ length: count - 1 }, (_, i) => [look(0.1, { phone: i + 1 }), frame(0.5, { phone: i + 1 })]).flat();
    const m = edit(script([...others, { t: 5, phone: 0, kind: "caption", text: "Dos cuentas" }]), { format });
    const boxes = m.at(1).phones.map((p) => p.box);
    for (const [i, b] of boxes.entries()) {
      assert.ok(b.x >= 0 && b.x + b.w <= m.stage.W && b.y >= 60 && b.y + b.h <= m.stage.H, `${format} ${count}: dentro`);
      if (i) assert.ok(boxes[i - 1].x + boxes[i - 1].w < b.x, "sin pisarse");
    }
  }
}
{ // Lo que hace el usuario con sus manos también cuenta, y los cortes se funden.
  const m = edit(script([touch(10, [200, 300]), touch(10.1), frame(10.3), frame(10.6), touch(40, [100, 100]), touch(40.1), frame(40.2)]));
  assert.ok(m.length > 4 && m.length < 8, `dura ${m.length}`);
  assert.ok(every(m, 1 / 60).some((o) => m.at(o).phones[0].under !== undefined), "hay un fundido");
}
{ // Un aviso se ve mientras está abierto y se nota qué botón se tocó.
  const question = { kind: "confirm", message: "¿Borrar?", url: "http://localhost/" };
  const m = edit(script([...tap(10, 200, 300), { t: 10.4, phone: 0, kind: "dialog", question }, ...act("dialog", 20, 21.6, { t: 20.7, phone: 0, kind: "answer", accept: true }, { t: 21.15, phone: 0, kind: "dialog", question: null })]));
  assert.equal(m.at(m.shown(10.7)).phones[0].dialog.question.message, "¿Borrar?");
  assert.ok(m.at(m.shown(21)).phones[0].dialog.press > 0.9);
  assert.equal(m.at(m.length).phones[0].dialog, undefined);
}
{ // Una grabación en la que no pasa nada sigue siendo un video.
  const m = edit(script([]));
  assert.ok(m.length > 2 && m.at(0).phones[0].frame !== undefined && m.moments(8).length >= 2);
}
{ // Un aviso nuevo se ve de cerca y el tiempo se detiene para leerlo.
  const zone = [16, 12, 370, 44], sign = { t: 10.5, phone: 0, kind: "notice", text: "Candado asignado a Ana, ya puede abrirlo", zone };
  const plain = edit(script(tap(10, 200, 500))), m = edit(script([...tap(10, 200, 500), sign]));
  assert.ok(m.length > plain.length + 0.5, `se detiene para leer: ${m.length} y ${plain.length}`);
  const read = every(m).filter((o) => { const { view, phones: [p] } = m.at(o); const y = p.box.y + (p.box.g.my + p.box.g.site.y + 34) * p.box.k; return view.w < 0.9 && Math.abs(y - view.cy) < (m.stage.area.h * view.w) / 2; }).length / 30;
  assert.ok(read > 1.4, `se lee ${read} s`);
  const still = edit(script([...tap(10, 200, 500), sign]), { zoom: "none" });
  assert.ok(every(still).every((o) => still.at(o).view.w === 1), "sin zoom, no se mueve");
  assert.ok(m.moments(9).some((o) => m.at(o).view.w < 0.9), "la hoja lo enseña");
}
{ // El toque que no llegó a su sitio no se ve.
  const m = edit(script(act("tap", 10, 11, touch(10.2, [200, 300]), { t: 10.22, phone: 0, kind: "miss" }, touch(10.23), touch(10.5, [200, 388]), touch(10.6))));
  const fingers = every(m).flatMap((o) => m.at(o).phones[0].fingers);
  assert.ok(fingers.length && fingers.every((f) => f.y === 388), "solo el bueno");
}
{ // Un teléfono destacado: los demás a oscuras, sus toques se acercan más y después vuelve a él.
  const crew = [1, 2].flatMap((phone) => [look(0.1, { phone }), frame(0.5, { phone })]), at = (phone, events) => events.map((e) => ({ ...e, phone }));
  for (const format of ["tall", "wide"]) {
    const m = edit(script([...crew, { t: 5, phone: 1, kind: "camera", spot: true }, { t: 7, phone: 0, kind: "caption", text: "Ana" }, ...at(1, tap(10, 200, 300)), ...at(2, tap(40, 200, 300)), { t: 60, phone: 0, kind: "camera" }]), { format });
    const close = m.at(m.shown(10.2)).view, still = edit(script([...crew, { t: 5, phone: 1, kind: "camera", spot: true }, { t: 7, phone: 0, kind: "caption", text: "Ana" }]), { format }), calm = still.at(still.length - 0.05).view;
    assert.deepEqual(calm.dim.map((d) => d > 0.3), [true, false, true], `${format}: oscurece a los demás`);
    assert.ok(close.w < calm.w * 0.9 && close.dim[0] > 0.3, `${format}: el toque se ve de cerca (${close.w} y ${calm.w})`);
    const end = m.at(m.length - 0.05).view;
    near(end.w, 1); assert.deepEqual(end.dim, [0, 0, 0]);
  }
}
{ // Los capítulos van uno tras otro, cada uno con sus teléfonos, y se funden.
  const one = { ...script([{ t: 5, phone: 0, kind: "caption", text: "Uno" }, ...tap(10, 200, 300)], 1, 20), name: "uno" };
  const two = { begin: 50, end: 70, name: "dos", events: [look(50), frame(50.1), look(50, { phone: 1 }), frame(50.1, { phone: 1 }), { t: 52, phone: 0, kind: "caption", text: "Dos" }] };
  const m = edit({ chapters: [one, two] });
  assert.equal(m.starts.length, 2);
  assert.equal(m.at(1).phones.length, 1); assert.equal(m.at(m.starts[1] + 1).phones.length, 2);
  assert.ok(m.at(m.starts[1] + 0.1).over?.k > 0 && !m.at(m.starts[1] + 1).over, "se funden");
  assert.ok(!every(m).some((o) => m.at(o).captions.some((c) => c.text === "Dos") && o < m.starts[1]), "cada rótulo en su capítulo");
  const seen = m.moments(16).map((o) => m.at(o).captions[0]?.text);
  assert.ok(seen.includes("Uno") && seen.includes("Dos"), "la hoja enseña todos los rótulos");
}
{ // Con muchos rótulos, la hoja los enseña todos antes que los pasos.
  const events = Array.from({ length: 10 }, (_, i) => [{ t: 5 + i * 10, phone: 0, kind: "caption", text: `Rótulo ${i}` }, ...tap(6 + i * 10, 200, 300), ...tap(9 + i * 10, 200, 300)]).flat();
  const m = edit(script(events, 1, 120)), seen = new Set(m.moments(16).map((o) => m.at(o).captions.find((c) => c.k > 0.9)?.text));
  assert.equal([...seen].filter(Boolean).length, 10);
}
console.log("montaje bien");
