// Grabar. Mientras dura, el sitio se dibuja oculto y más grande de lo que se ve, para que el video
// salga nítido, y el teléfono muestra una copia en vivo que también se puede tocar.
import { frameSvg, geometry } from "./frame.js";
import { hueOf } from "./look.js";
import { wording } from "./sheets.js";

const { invoke } = window.__TAURI__.core;

/** Densidad a la que se graba un sitio: nítida, pero sin pasar de lo que se puede dibujar con fluidez. */
export const sharpness = (d, site) => Math.min(d.dpr, 2.5, Math.sqrt(2.2e6 / (site.w * site.h)));

const load = (src) => new Promise((ok, fail) => {
  const image = new Image();
  image.onload = () => ok(image);
  image.onerror = () => fail("no se pudo dibujar el teléfono");
  image.src = src;
});
const dataUrl = (blob) => new Promise((ok) => { const reader = new FileReader(); reader.onload = () => ok(reader.result); reader.readAsDataURL(blob); });
let font;
/** Dibuja un teléfono vacío a `scale` píxeles por cada píxel CSS. */
export async function skin(d, g, scale, options) {
  // Un SVG usado como imagen no puede cargar tipografías: tiene que llevarla dentro.
  font ??= await dataUrl(await (await fetch("fonts/inter.woff2")).blob());
  const style = `@font-face{font-family:Inter;font-weight:100 900;src:url(${font})}`;
  const svg = await load(`data:image/svg+xml;charset=utf-8,${encodeURIComponent(frameSvg(d, g, { ...options, style, cutout: true }))}`);
  const canvas = document.createElement("canvas");
  canvas.width = Math.round(g.totalW * scale);
  canvas.height = Math.round(g.totalH * scale);
  canvas.getContext("2d").drawImage(svg, 0, 0, canvas.width, canvas.height);
  return canvas;
}

let editing = null; // cómo interrumpir el montaje en curso
export const abandon = () => editing?.("se canceló");

/** Monta la última grabación y escribe sus archivos. Devuelve sus medidas y una hoja con sus momentos.
 *  `report` se entera de cuánto lleva, de 0 a 1. */
export async function produce(options, report) {
  if (editing) throw "ya se está preparando un video";
  const worker = new Worker("studio.js", { type: "module" });
  const work = {
    frame: ({ n }) => invoke("film_frame", { n }),
    write: ({ name, data }) => invoke("film_write", data, { headers: { "x-file": name } }),
    progress: ({ done }) => { report(done); return invoke("film_progress", { done }); },
    async skin({ look: { device, landscape, full, dark, host }, scale }) {
      return createImageBitmap(await skin(device, geometry(device, landscape, full), scale, { landscape, full, dark, host }));
    },
  };
  try {
    const script = await invoke("film_script");
    if (options.chapters) script.chapters = options.chapters.map((name) => script.chapters.find((c) => c.name === name)).filter(Boolean);
    // Lo que el estudio no puede averiguar por su cuenta: el color de cada tono y lo que dicen los avisos.
    for (const chapter of script.chapters) chapter.events = chapter.events.map((e) => (e.kind === "look" ? { ...e, hue: hueOf(e.tone) } : e.kind === "dialog" && e.question ? { ...e, question: wording(e.question) } : e));
    return await new Promise((ok, fail) => {
      editing = fail;
      worker.onerror = (e) => fail(e.message || "el estudio no arrancó");
      worker.onmessage = async ({ data: { ask, id, ...given } }) => {
        if (ask === "done") return ok(given.made);
        if (ask === "failed") return fail(given.error);
        try {
          const value = await work[ask](given);
          worker.postMessage({ id, value }, value instanceof ArrayBuffer || value instanceof ImageBitmap ? [value] : []);
        } catch (e) { worker.postMessage({ id, error: String(e) }); }
      };
      worker.postMessage({ script, options });
    });
  } finally {
    editing = null;
    worker.terminate();
  }
}

/** Copia en vivo del sitio. `where` da el tamaño del sitio en píxeles CSS. */
export function mountLive(canvas, where) {
  const c = canvas.getContext("2d");
  let on = false;
  async function paint(jpeg) {
    const width = Math.round(canvas.offsetWidth * devicePixelRatio), height = Math.round(canvas.offsetHeight * devicePixelRatio);
    const picture = await createImageBitmap(new Blob([jpeg], { type: "image/jpeg" }), { resizeWidth: width, resizeHeight: height, resizeQuality: "medium" }).catch(() => null);
    if (!picture) return;
    if (canvas.width !== width || canvas.height !== height) { canvas.width = width; canvas.height = height; }
    c.drawImage(picture, 0, 0);
    picture.close();
  }
  async function project() {
    while (on) {
      const data = await invoke("live").catch(() => null);
      if (on && data?.byteLength) await paint(data);
      else await new Promise((ok) => setTimeout(ok, 50));
    }
  }

  // Los toques van en fila: si se adelantaran unos a otros, el gesto sería otro.
  let turn = Promise.resolve(), next = null, down = false;
  const at = (e) => { const r = canvas.getBoundingClientRect(), { w, h } = where(); return [((e.clientX - r.x) / r.width) * w, ((e.clientY - r.y) / r.height) * h]; };
  const touch = (kind, points) => { turn = turn.then(() => invoke("finger", { kind, points })).catch(() => {}); };
  canvas.onpointerdown = (e) => {
    if (e.button !== 0) return;
    down = true;
    canvas.setPointerCapture(e.pointerId);
    touch("touchStart", [at(e)]);
  };
  canvas.onpointermove = (e) => {
    if (!down) return;
    // Los movimientos que se acumulen se resumen en el último.
    if (!next) turn = turn.then(() => { const points = [next]; next = null; return invoke("finger", { kind: "touchMove", points }); }).catch(() => {});
    next = at(e);
  };
  const lift = (kind) => () => { if (down) { down = false; touch(kind, []); invoke("focus", { site: true }); } };
  canvas.onpointerup = lift("touchEnd");
  canvas.onpointercancel = lift("touchCancel");
  canvas.onwheel = (e) => { const [x, y] = at(e); invoke("wheel", { x, y, dx: e.deltaX, dy: e.deltaY }); };

  return {
    /** `first` es la página tal como está: se ve hasta que llegue el primer cuadro. */
    async start(first) {
      if (on) return;
      on = true;
      canvas.hidden = false;
      if (first) await paint(Uint8Array.fromBase64?.(first) ?? Uint8Array.from(atob(first), (x) => x.charCodeAt(0)));
      project();
    },
    stop() { on = false; canvas.hidden = true; },
  };
}
