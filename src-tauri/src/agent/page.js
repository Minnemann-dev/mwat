// Lo que la IA necesita hacer dentro de la página. Es una expresión que devuelve funciones; `agent`
// las llama con el elemento en `this`. Los textos van en inglés porque los lee la IA.
(() => {
  const frame = () => new Promise((ok) => { const t = setTimeout(ok, 60); requestAnimationFrame(() => { clearTimeout(t); ok(); }); });
  const squeeze = (text, max = 80) => { const t = (text ?? "").replace(/\s+/g, " ").trim(); return t.length > max ? `${t.slice(0, max - 1)}…` : t; };
  const element = (node) => (node.nodeType === 1 ? node : node.parentElement);
  const parent = (node) => node.parentElement ?? node.getRootNode().host ?? null;
  const name = (e) => squeeze(e.getAttribute("aria-label") || e.labels?.[0]?.innerText || e.innerText || e.getAttribute("placeholder") || e.getAttribute("alt") || e.getAttribute("title") || e.value, 60);
  const describe = (node) => {
    const e = element(node);
    const tag = e.tagName.toLowerCase();
    const id = e.id ? `#${e.id}` : e.classList[0] ? `.${e.classList[0]}` : "";
    const text = name(e);
    return `<${tag}${id}>${text ? ` "${text}"` : ""}`;
  };

  /** Lo visible de un elemento, en píxeles de la pantalla del teléfono. */
  const boxes = (node) => {
    let list = node.getClientRects?.();
    if (node.nodeType === 3) { const range = document.createRange(); range.selectNodeContents(node); list = range.getClientRects(); }
    // Un enlace con bloques dentro, o `display: contents`, no tiene caja propia.
    if (![...list].some((r) => r.width > 1 && r.height > 1) && node.children) list = [...node.children].flatMap((c) => [...c.getClientRects()]);
    return [...list].filter((r) => r.width > 1 && r.height > 1);
  };
  /** Desplazamiento de un marco dentro de la página principal. */
  const offset = (win) => {
    let [x, y] = [0, 0];
    try {
      for (let w = win; w.frameElement; w = w.parent) {
        const r = w.frameElement.getBoundingClientRect();
        x += r.left + w.frameElement.clientLeft; y += r.top + w.frameElement.clientTop;
      }
    } catch {}
    return { x, y };
  };
  const topWindow = (win) => { let w = win; try { while (w.frameElement) w = w.parent; } catch {} return w; };
  const visible = (node) => {
    const win = node.ownerDocument.defaultView, at = offset(win), v = topWindow(win).visualViewport;
    return boxes(node).map((r) => {
      const left = Math.max(r.left + at.x, v.offsetLeft), top = Math.max(r.top + at.y, v.offsetTop);
      const right = Math.min(r.right + at.x, v.offsetLeft + v.width), bottom = Math.min(r.bottom + at.y, v.offsetTop + v.height);
      return { left, top, w: right - left, h: bottom - top, part: ((right - left) * (bottom - top)) / (r.width * r.height) };
    }).filter((r) => r.w > 2 && r.h > 2);
  };
  /** Elemento más interno en un punto, atravesando marcos y componentes. */
  const under = (win, x, y) => {
    let doc = topWindow(win).document, hit = null;
    for (;;) {
      const next = doc.elementFromPoint(x, y);
      if (!next || next === hit) return hit;
      hit = next;
      if (hit.shadowRoot) { doc = hit.shadowRoot; continue; }
      let inner = null;
      try { inner = hit.contentDocument; } catch {}
      if (!inner) return hit;
      const r = hit.getBoundingClientRect();
      x -= r.left + hit.clientLeft; y -= r.top + hit.clientTop; doc = inner;
    }
  };
  const within = (outer, node) => { for (let n = node; n; n = parent(n)) if (n === outer) return true; return false; };
  /** Si tocar `hit` equivale a tocar `e`: es parte suya, lo contiene o es su etiqueta. */
  const reaches = (e, hit) => within(e, hit) || [...(e.labels ?? [])].some((l) => within(l, hit)) || (hit && within(hit, e) && !boxes(e).length);

  const scroller = (node) => {
    for (let n = node && parent(node); n; n = parent(n)) {
      const s = getComputedStyle(n);
      if (/(auto|scroll|overlay)/.test(s.overflowY) && n.scrollHeight > n.clientHeight + 2) return n;
    }
    return null;
  };
  /** Lo que se desplaza al arrastrar en la página: a veces no es el documento, sino una zona interna. */
  const mainScroller = () => {
    const root = document.scrollingElement ?? document.documentElement;
    if (root.scrollHeight > innerHeight + 2) return root;
    let best = root, most = 0;
    for (const e of document.querySelectorAll("body *")) {
      if (e.scrollHeight <= e.clientHeight + 2 || !/(auto|scroll|overlay)/.test(getComputedStyle(e).overflowY)) continue;
      const area = e.clientWidth * e.clientHeight;
      if (area > most) { most = area; best = e; }
    }
    return best;
  };
  const position = (s = mainScroller()) => ({ at: Math.round(s.scrollTop), max: Math.max(0, Math.round(s.scrollHeight - s.clientHeight)), view: s.clientHeight, x: Math.round(s.scrollLeft), maxX: Math.max(0, Math.round(s.scrollWidth - s.clientWidth)) });
  /** Espera a que algo deje de moverse. Un desplazamiento suave tarda en arrancar: necesita más calma. */
  const still = async (read, { most = 1600, calm = 40 } = {}) => {
    let last = "", since = performance.now();
    for (const end = since + most; performance.now() < end; ) {
      await frame();
      const now = JSON.stringify(read());
      if (now !== last) { last = now; since = performance.now(); }
      else if (performance.now() - since >= calm) return;
    }
  };
  const SMOOTH = { most: 3000, calm: 160 };
  /** Dónde está algo, también lo que aún no se ve o lo que está dentro de un marco. */
  const place = (node) => [offset(node.ownerDocument.defaultView), boxes(node).slice(0, 3)];

  return {
    describe() { return describe(this); },

    /** Dónde tocar un elemento, tras traerlo a la vista. */
    async aim(smooth) {
      const e = element(this);
      if (!this.isConnected) return { problem: "is no longer in the page. Read the page again" };
      // Muchas casillas son invisibles y lo que se ve y se toca es su etiqueta.
      const node = boxes(this).length ? this : [...(e.labels ?? [])].find((l) => boxes(l).length) ?? this;
      if (e.checkVisibility && !e.checkVisibility({ visibilityProperty: true }) && !boxes(node).length) return { problem: "is hidden" };
      const shown = () => visible(node).sort((a, b) => b.w * b.h - a.w * a.h);
      const spot = () => {
        const v = topWindow(e.ownerDocument.defaultView).visualViewport;
        let cover = null;
        for (const r of shown()) {
          for (const [i, j] of [[.5, .5], [.5, .25], [.5, .75], [.2, .5], [.8, .5], [.1, .1], [.9, .9]]) {
            const x = r.left + r.w * i, y = r.top + r.h * j;
            const hit = under(e.ownerDocument.defaultView, x, y);
            if (reaches(e, hit)) return { x: (x - v.offsetLeft) * v.scale, y: (y - v.offsetTop) * v.scale, w: r.w * v.scale, h: r.h * v.scale };
            cover ??= hit;
          }
        }
        return { cover };
      };
      await still(() => place(node));
      let at = spot();
      if (at.x === undefined || shown()[0].part < .6) {
        element(node).scrollIntoView({ block: "center", inline: "center", behavior: smooth ? "smooth" : "instant" });
        await still(() => place(node), smooth ? SMOOTH : {});
        at = spot();
      }
      if (at.x !== undefined) return { ...at, what: describe(this) };
      if (!shown().length) return { problem: boxes(node).length ? "can't be scrolled into view" : "has no visible area" };
      return { problem: at.cover ? `is covered by ${describe(at.cover)}` : "doesn't receive touches" };
    },

    /** Prepara un campo para escribir en él, o lo rellena si no se escribe letra a letra. */
    fill(text, append) {
      let e = element(this);
      const editable = "input, textarea, select, [contenteditable]:not([contenteditable=false])";
      e = e.closest("label")?.control ?? (e.matches(editable) ? e : e.closest("[contenteditable]:not([contenteditable=false])") ?? e.querySelector(editable) ?? e);
      if (e.disabled || e.getAttribute("aria-disabled") === "true") return { problem: `${describe(e)} is disabled` };
      if (e.readOnly && !/^(date|time|month|week|datetime-local|color|range)$/.test(e.type)) return { problem: `${describe(e)} is read-only` };
      const announce = () => { for (const type of ["input", "change"]) e.dispatchEvent(new Event(type, { bubbles: true })); };
      if (e.localName === "select") {
        const options = [...e.options];
        const plain = (t) => t.replace(/\s+/g, " ").trim().toLowerCase();
        const found = options.find((o) => plain(o.label) === plain(text)) ?? options.find((o) => o.value === text) ?? options.find((o) => plain(o.label).includes(plain(text)));
        if (!found) return { problem: `${describe(e)} has no option "${text}". Options: ${options.slice(0, 40).map((o) => squeeze(o.label, 40)).join(" | ")}` };
        if (found.disabled) return { problem: `the option "${squeeze(found.label)}" is disabled` };
        e.focus();
        if (e.multiple) found.selected = true; else e.value = found.value;
        announce();
        return { done: `Chose "${squeeze(found.label)}" in ${describe(e)}` };
      }
      if (e.localName === "input" && /^(checkbox|radio|button|submit|reset|image)$/.test(e.type)) return { problem: `${describe(e)} is a ${e.type}: use tap` };
      if (e.type === "file") return { problem: `${describe(e)} takes files: use upload` };
      if (e.localName === "input" && /^(date|time|month|week|datetime-local|color|range)$/.test(e.type)) {
        // El `value` de la clase esquiva el que vigilan bibliotecas como React.
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(e, text);
        if (e.value !== text && !(e.type === "range" && Number(e.value) === Number(text))) return { problem: `${describe(e)} did not accept "${text}". ${{ date: "Use YYYY-MM-DD", time: "Use HH:MM", month: "Use YYYY-MM", week: "Use YYYY-Www", "datetime-local": "Use YYYY-MM-DDTHH:MM", color: "Use #rrggbb", range: `Allowed: ${e.min || 0} to ${e.max || 100}, step ${e.step || 1}` }[e.type]}` };
        e.focus();
        announce();
        return { done: `Set ${describe(e)} to ${e.value}` };
      }
      if (!e.matches("input, textarea") && !e.isContentEditable) return { problem: `${describe(e)} is not a text field` };
      e.focus();
      const range = getSelection();
      if (e.isContentEditable) { range.selectAllChildren(e); if (append) range.collapseToEnd(); }
      else if (append) { try { e.setSelectionRange(e.value.length, e.value.length); } catch {} }
      else e.select();
      return { ready: true, secret: e.type === "password", what: describe(e), full: !append && !!(e.value ?? e.textContent) };
    },

    /** Zona de archivos a la que pertenece un elemento, si la hay. */
    files() {
      const e = element(this);
      const input = e.matches("input[type=file]") ? e : e.closest("label")?.control ?? e.querySelector?.("input[type=file]");
      return input?.type === "file" ? input : null;
    },

    /** Lleva a la vista el principio, el final o un elemento. */
    async reveal(to, smooth) {
      const behavior = smooth ? "smooth" : "instant";
      if (to) {
        const s = mainScroller();
        s.scrollTo({ top: to === "top" ? 0 : s.scrollHeight, behavior });
        await still(position, SMOOTH);
        return position();
      }
      const e = element(this);
      e.scrollIntoView({ block: "center", inline: "nearest", behavior });
      await still(() => place(this), smooth ? SMOOTH : {});
      return { ...position(scroller(e) ?? mainScroller()), what: describe(this) };
    },
    position: () => position(),
    /** Lo que se desplaza al arrastrar en un punto de la pantalla. */
    mover(x, y) { const v = visualViewport, hit = under(window, v.offsetLeft + x / v.scale, v.offsetTop + y / v.scale); return (hit && scroller(hit)) ?? mainScroller(); },
    /** Posición de algo que se desplaza, cuando deja de moverse. */
    async rest() { await still(() => position(this), { most: 2600, calm: 60 }); return position(this); },
    /** Dónde apoyar el dedo para arrastrarlo hacia (dx, dy), y cuánto puede recorrer. Con un elemento, dentro de él.
     *  Sin él, donde el arrastre mueva la página y no un mapa o una lista de dentro. */
    grip(dx, dy) {
      const v = visualViewport, W = v.width, H = v.height;
      const at = (x, y) => ({ x: x * v.scale, y: y * v.scale, room: ((dy < 0 ? y : dy > 0 ? H - y : dx < 0 ? x : W - x) - 8) * v.scale });
      const lean = (d) => (d < 0 ? .84 : d > 0 ? .16 : .5);
      if (this?.nodeType) {
        const [r] = visible(this).sort((a, b) => b.w * b.h - a.w * a.h);
        return r ? at(r.left + r.w * lean(dx) - v.offsetLeft, r.top + r.h * lean(dy) - v.offsetTop) : null;
      }
      const main = mainScroller(), pans = dx ? /auto|manipulation|pan-x/ : /auto|manipulation|pan-y/;
      const free = (hit) => {
        if (!hit || hit.localName === "iframe" || hit.ownerDocument !== document || hit.matches("input[type=range]") || (scroller(hit) ?? main) !== main) return false;
        for (let n = hit; n; n = parent(n)) if (!pans.test(getComputedStyle(n).touchAction)) return false;
        return true;
      };
      // El dedo va algo por delante de lo que arrastra. Si así entra en un iframe de otro sitio, el
      // navegador mezcla sus coordenadas con las de la página, y esta salta.
      const frames = [...document.querySelectorAll("iframe")].map((f) => f.getBoundingClientRect()), AHEAD = 140;
      const clear = (x, y) => !frames.some((r) => Math.min(x, x + dx * AHEAD) < r.right && Math.max(x, x + dx * AHEAD) > r.left && Math.min(y, y + dy * AHEAD) < r.bottom && Math.max(y, y + dy * AHEAD) > r.top);
      let second = null;
      for (const a of [0, -.12, .08, -.24, -.34, .16, .3]) {
        for (const b of [.5, .25, .75, .04, .96]) {
          const x = W * (dx ? lean(dx) - a * dx : b), y = H * (dy ? lean(dy) - a * dy : b);
          const px = v.offsetLeft + x, py = v.offsetTop + y;
          if (!free(under(window, px, py))) continue;
          if (clear(px, py)) return at(x, y);
          second ??= at(x, y);
        }
      }
      if (second) return second;
      return at(W * lean(dx), H * lean(dy));
    },

    /** Lo que se ve ahora: tamaño en la pantalla, y qué parte del documento es. */
    screen: () => {
      const { width, height, scale, pageLeft, pageTop } = visualViewport;
      const root = document.scrollingElement ?? document.documentElement;
      return { w: Math.round(width * scale), h: Math.round(height * scale), scale, x: pageLeft, y: pageTop, ratio: devicePixelRatio, title: document.title, url: location.href, wide: root.scrollWidth, tall: root.scrollHeight };
    },

    /** Zona de un elemento en el documento, para fotografiarla de cerca. */
    async zone() {
      const e = element(this);
      if (!boxes(this).length) return { problem: "has no visible area" };
      if (!visible(this).some((r) => r.part > .98)) { e.scrollIntoView({ block: "center", inline: "center", behavior: "instant" }); await still(() => place(this)); }
      const at = offset(e.ownerDocument.defaultView), all = boxes(this);
      const left = Math.min(...all.map((r) => r.left)) + at.x, top = Math.min(...all.map((r) => r.top)) + at.y;
      const right = Math.max(...all.map((r) => r.right)) + at.x, bottom = Math.max(...all.map((r) => r.bottom)) + at.y;
      return { x: left + scrollX, y: top + scrollY, w: right - left, h: bottom - top, what: describe(this) };
    },
    /** Lo que se ve de un elemento en la pantalla, tras traerlo a la vista. */
    async frame(smooth) {
      if (!boxes(this).length) return { problem: "has no visible area" };
      if (!visible(this).some((r) => r.part > .9)) element(this).scrollIntoView({ block: "center", inline: "center", behavior: smooth ? "smooth" : "instant" });
      await still(() => place(this), smooth ? SMOOTH : {});
      const v = visualViewport, all = visible(this);
      if (!all.length) return { problem: "can't be scrolled into view" };
      const left = Math.min(...all.map((r) => r.left)), top = Math.min(...all.map((r) => r.top));
      const right = Math.max(...all.map((r) => r.left + r.w)), bottom = Math.max(...all.map((r) => r.top + r.h));
      return { x: (left - v.offsetLeft) * v.scale, y: (top - v.offsetTop) * v.scale, w: (right - left) * v.scale, h: (bottom - top) * v.scale, what: describe(this) };
    },
    /** Pide ya las imágenes que se cargarían al llegar a ellas. */
    async eager() {
      const late = [...document.querySelectorAll("img[loading=lazy]")].filter((i) => !i.complete);
      for (const i of late) i.loading = "eager";
      await Promise.race([Promise.allSettled(late.map((i) => i.decode())), new Promise((ok) => setTimeout(ok, 3000))]);
    },

    /** Si la página se ocupa por su cuenta de los dos dedos en un punto, como hacen los mapas. Hay que llamarla
     *  antes de poner los dedos; la respuesta llega después de moverlos. */
    twoFingers(x, y) {
      const v = visualViewport;
      let own = false;
      for (let n = under(window, v.offsetLeft + x / v.scale, v.offsetTop + y / v.scale); n; n = parent(n)) own ||= !/auto|manipulation|pinch-zoom/.test(getComputedStyle(n).touchAction);
      const look = (e) => setTimeout(() => (own ||= e.defaultPrevented));
      const types = ["touchstart", "touchmove"];
      for (const type of types) addEventListener(type, look, { capture: true, passive: true });
      return new Promise((ok) => setTimeout(() => { for (const type of types) removeEventListener(type, look, { capture: true }); ok(own); }, 160));
    },

    /** Lo que hace un teléfono a los 500 ms de mantener el dedo: Android abre el menú del elemento, y ninguno
     *  da por tocado lo que se mantuvo apretado. Devuelve si la página se ocupó del menú. */
    hold(x, y, android) {
      const v = visualViewport, clientX = v.offsetLeft + x / v.scale, clientY = v.offsetTop + y / v.scale;
      const swallow = (e) => { e.stopImmediatePropagation(); e.preventDefault(); };
      addEventListener("click", swallow, { capture: true, once: true });
      const release = () => setTimeout(() => removeEventListener("click", swallow, { capture: true }), 80);
      for (const type of ["touchend", "touchcancel"]) addEventListener(type, release, { capture: true, once: true });
      const hit = android && under(window, clientX, clientY);
      return !!hit && !hit.dispatchEvent(new PointerEvent("contextmenu", { bubbles: true, cancelable: true, composed: true, clientX, clientY, screenX: x, screenY: y, pointerType: "touch", isPrimary: true, view: window }));
    },
    /** Si queda alguna animación con final por terminar. */
    moving: () => document.getAnimations().some((a) => a.playState === "running" && a.effect?.getComputedTiming().endTime < 4000),

    /** Cualquier valor, como texto legible. */
    show(max) {
      const seen = new WeakSet();
      const plain = (v, depth) => {
        if (typeof v === "function") return `ƒ ${v.name || "anonymous"}()`;
        if (typeof v === "bigint") return `${v}n`;
        if (typeof v === "symbol") return String(v);
        if (typeof v === "number" && !Number.isFinite(v)) return String(v);
        if (v === null || typeof v !== "object") return v;
        if (seen.has(v)) return "[circular]";
        seen.add(v);
        if (v.nodeType === 1) return squeeze(v.outerHTML, 300);
        if (v.nodeType) return `#${v.nodeName.replace("#", "")} ${squeeze(v.textContent, 200)}`;
        if (v instanceof Error) return v.stack ?? String(v);
        if (v instanceof Date) return v.toISOString();
        if (depth > 6) return Array.isArray(v) ? `[${v.length} items]` : "{…}";
        if (v instanceof Map) return Object.fromEntries([...v].map(([k, x]) => [String(k), plain(x, depth + 1)]));
        if (v instanceof Set || v instanceof NodeList || v instanceof HTMLCollection || Array.isArray(v) || ArrayBuffer.isView(v)) return Array.from(v, (x) => plain(x, depth + 1));
        if (typeof v.toJSON === "function") return v.toJSON();
        const own = Object.keys(v).length ? Object.keys(v) : Object.keys(Object.getPrototypeOf(v) ?? {});
        return Object.fromEntries(own.map((k) => { try { return [k, plain(v[k], depth + 1)]; } catch (e) { return [k, `[${e.name}]`]; } }));
      };
      const text = JSON.stringify(plain(this, 0), null, 1) ?? "undefined";
      return text.length > max ? `${text.slice(0, max)}\n… (${text.length} characters in total)` : text;
    },

    /** Problemas habituales de una web en el teléfono. */
    audit() {
      const found = [];
      const add = (title, items, why) => { if (items.length) found.push({ title, why, count: items.length, items: items.slice(0, 12) }); };
      const root = document.documentElement, wide = root.clientWidth || innerWidth;
      const box = (e) => { const r = e.getBoundingClientRect(); return `${Math.round(r.width)}×${Math.round(r.height)} at ${Math.round(r.left)},${Math.round(r.top + scrollY)}`; };
      const shown = (e) => e.checkVisibility?.({ visibilityProperty: true, opacityProperty: true }) !== false && boxes(e).length > 0;
      const all = [...document.querySelectorAll("body *")].filter(shown);

      const viewport = document.querySelector("meta[name=viewport]")?.content;
      if (!viewport) found.push({ title: "No viewport meta tag", why: "phones will lay the page out as a 980 px desktop", count: 1, items: [] });
      else if (/user-scalable\s*=\s*(no|0)|maximum-scale\s*=\s*1(\.0+)?\s*(,|$)/i.test(viewport)) found.push({ title: "Zoom is disabled", why: "people with low vision can't enlarge the page", count: 1, items: [viewport] });

      const clipped = (e) => { for (let n = parent(e); n && n !== document.body; n = parent(n)) if (/(hidden|auto|scroll|clip)/.test(getComputedStyle(n).overflowX)) return true; return false; };
      if (document.scrollingElement.scrollWidth > wide + 1) {
        const out = all.filter((e) => { const r = e.getBoundingClientRect(); return (r.right + scrollX > wide + 1 || r.left + scrollX < -1) && !clipped(e); });
        const outer = out.filter((e) => !out.includes(parent(e)));
        found.push({ title: `The page scrolls sideways (${document.scrollingElement.scrollWidth} px wide on a ${wide} px screen)`, why: "something is wider than the screen", count: outer.length, items: outer.slice(0, 12).map((e) => `${describe(e)} ${box(e)}`) });
      }

      const inText = (e) => e.localName === "a" && getComputedStyle(e).display === "inline" && squeeze(parent(e)?.innerText, 400).length > squeeze(e.innerText, 400).length + 12;
      const controls = all.filter((e) => e.matches("a[href], button, input:not([type=hidden]), select, textarea, summary, [role=button], [role=link], [role=tab], [role=menuitem], [role=switch], [role=checkbox], [onclick]") && !e.disabled);
      // Tocar la etiqueta de un campo también cuenta como tocarlo.
      const target = (e) => { const label = e.labels?.[0]; return label && shown(label) && label.getBoundingClientRect().height > e.getBoundingClientRect().height ? label : e; };
      const small = controls.filter((e) => !inText(e)).map((e) => { const t = target(e), r = t.getBoundingClientRect(); return [`${describe(e)} ${box(t)}`, Math.min(r.width, r.height)]; });
      add("Touch targets under 24 px", small.filter(([, s]) => s < 24).map(([text]) => text), "below the WCAG 2.2 minimum; hard to hit with a finger");
      add("Touch targets under 44 px", small.filter(([, s]) => s >= 24 && s < 44).map(([text]) => text), "smaller than Apple (44) and Google (48) recommend");
      add("Text fields under 16 px", all.filter((e) => e.matches("input:not([type=checkbox], [type=radio], [type=range], [type=button], [type=submit]), textarea, select") && parseFloat(getComputedStyle(e).fontSize) < 16).map((e) => `${describe(e)} ${getComputedStyle(e).fontSize}`), "iOS zooms the page in when they get focus");
      const own = (e) => [...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim());
      add("Text under 12 px", all.filter((e) => own(e) && parseFloat(getComputedStyle(e).fontSize) < 12).map((e) => `${describe(e)} ${getComputedStyle(e).fontSize}`), "hard to read on a phone");
      add("Controls without a name", controls.filter((e) => !name(e) && !e.getAttribute("aria-labelledby") && !e.querySelector("img[alt]:not([alt='']), svg title, [aria-label]")).map((e) => `${describe(e)} ${box(e)}`), "screen readers can't tell what they do");
      add("Images without alt text", all.filter((e) => e.localName === "img" && !e.hasAttribute("alt")).map((e) => squeeze(e.currentSrc || e.src, 120)), "screen readers read the file name instead");
      add("Images that failed to load", [...document.images].filter((e) => e.complete && !e.naturalWidth && (e.currentSrc || e.src)).map((e) => squeeze(e.currentSrc || e.src, 160)), "broken image");
      add("Images much larger than needed", all.filter((e) => e.localName === "img" && e.naturalWidth > 600 && e.naturalWidth > e.getBoundingClientRect().width * devicePixelRatio * 2).map((e) => `${squeeze((e.currentSrc || e.src).split("/").pop(), 80)}: ${e.naturalWidth} px for ${Math.round(e.getBoundingClientRect().width)} px on screen`), "wasted mobile data");
      return found;
    },
  };
})()
