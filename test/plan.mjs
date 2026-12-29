// node test/plan.mjs — coloca todos los teléfonos en varias pantallas y comprueba que nada se
// pisa ni se sale. Las medidas se leen de devices.rs.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { geometry } from "../ui/frame.js";
import { bounds, fitScale, plan, windowSize } from "../ui/plan.js";

const source = readFileSync(new URL("../src-tauri/src/devices.rs", import.meta.url), "utf8");
const devices = [...source.matchAll(/device!\("([\w-]+)", "([^"]+)", (\d+) x (\d+) @ ([\d.]+), (\w+), (\w+), r (\d+), s (\d+)/g)].map(
  ([, id, name, w, h, dpr, os, cutout, radius, status]) =>
    ({ id, name, width: +w, height: +h, dpr: +dpr, os: os.toLowerCase(), cutout: cutout.toLowerCase(), radius: +radius, status: +status }));
assert.equal(devices.length, 11);

const screens = { "2560×1392": [2560, 1392], "1920×1032": [1920, 1032], "1536×816 (125 %)": [1536, 816], "1366×728": [1366, 728], "1080×1872 (vertical)": [1080, 1872], "1024×728": [1024, 728] };
const apart = (a, b) => a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
for (const [name, [w, h]] of Object.entries(screens)) {
  const work = { x: 0, y: 0, w, h };
  const all = windowSize(devices, work);
  let below = 0;
  for (const d of devices) for (const landscape of [false, true]) for (const zoom of ["fit", 0.4, 0.5, 1.5]) {
    const where = `${d.name} ${landscape ? "horizontal" : "vertical"} ${zoom} en ${name}`;
    const scale = zoom === "fit" ? fitScale(d, work) : zoom;
    const win = zoom === "fit" ? all : windowSize(devices, work, [[d, zoom]]);
    const p = plan({ d, landscape, scale, work, win, left: 800, right: 560, tag: zoom === 0.5 ? 380 : 190 });
    const parts = { phone: p.phone, tag: p.tag, bar: p.bar, left: p.left, right: p.right };
    below += p.below;
    for (const [a, one] of Object.entries(parts)) {
      assert.ok(one.x >= 0 && one.y >= 0 && one.x + one.w <= win.W && one.y + one.h <= win.H, `${a} se sale de la ventana: ${where}`);
      for (const [b, other] of Object.entries(parts)) if (a < b) assert.ok(apart(one, other), `${a} pisa ${b}: ${where}`);
    }
    if (zoom === "fit") {
      const seen = bounds(Object.values(parts));
      assert.ok(seen.w <= w && (seen.h <= h || p.below), `no cabe (${Math.round(seen.w)}×${Math.round(seen.h)}): ${where}`);
      assert.ok(p.phone.w <= w && p.phone.h <= h, `el teléfono no cabe: ${where}`);
    }
    const at = geometry(d, landscape, false).controls;
    assert.ok(at.pill.w > 150, `barra estrecha: ${where}`);
  }
  console.log(`${name}: ventana ${all.W}×${all.H}, escala del iPhone 16 Pro ${fitScale(devices[1], work).toFixed(2)}, tarjetas debajo en ${below} casos`);
}
