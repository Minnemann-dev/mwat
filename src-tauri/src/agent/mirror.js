// Lo que hace falta dentro de la página para que varios teléfonos compartan toques y texto. Es una expresión
// que devuelve funciones: `listen` corre en un mundo aparte, que la página no ve, y cuenta lo que hace el
// usuario; el resto corre en los teléfonos que lo repiten.
(() => {
  const ACTIVE = "a[href], button, label, input, select, textarea, summary, [contenteditable]:not([contenteditable=false]), [onclick], [role=button], [role=link], [role=tab], [role=menuitem], [role=switch], [role=checkbox], [role=radio], [role=option], [role=slider]";
  /** Campos con un menú propio del navegador, o que se arrastran: se copia el valor y no el gesto. */
  const CHOSEN = "select, input:is([type=date], [type=time], [type=month], [type=week], [type=datetime-local], [type=color], [type=range])";
  const TYPED = "textarea, input:not([type=checkbox], [type=radio], [type=button], [type=submit], [type=reset], [type=image], [type=file], [type=range], [type=color])";
  const ATTRIBUTES = ["data-testid", "data-test", "data-cy", "name", "aria-label", "href", "placeholder", "for"];
  const LETTERS = 300; // ms sin escribir tras los que se compara el campo

  const text = (e) => (e.getAttribute("aria-label") || (/^(button|submit|reset)$/.test(e.type) && e.value) || e.textContent || "").replace(/\s+/g, " ").trim().slice(0, 120);
  const title = (e) => (text(e) || e.labels?.[0]?.textContent || e.placeholder || e.alt || e.title || "").replace(/\s+/g, " ").trim().slice(0, 40);
  const only = (root, css) => { try { const all = root.querySelectorAll(css); return all.length === 1 ? all[0] : null; } catch { return null; } };
  const twins = (root, tag, words) => [...root.querySelectorAll(tag)].filter((e) => text(e) === words);
  const writes = (e) => e.matches?.(TYPED) || e.isContentEditable;

  // --- Reconocer el mismo elemento en otro teléfono ---------------------------

  function where(e) {
    const root = e.getRootNode(), tag = e.localName, q = CSS.escape;
    const frame = root.defaultView?.frameElement;
    const up = root.host ? where(root.host) : frame ? where(frame) : null;
    const value = e.type === "radio" ? `[value="${q(e.value)}"]` : "";
    const keys = [e.id && `#${q(e.id)}`, ...ATTRIBUTES.map((a) => e.getAttribute(a) && `${tag}[${a}="${q(e.getAttribute(a))}"]${value}`)].filter((css) => css && only(root, css) === e);
    const path = [];
    for (let n = e; n; n = n.parentElement) {
      if (n !== e && n.id && only(root, `#${q(n.id)}`) === n) { path.unshift(`#${q(n.id)}`); break; }
      const same = [...(n.parentNode?.children ?? [])].filter((o) => o.localName === n.localName);
      path.unshift(`${q(n.localName)}:nth-of-type(${same.indexOf(n) + 1})`);
    }
    const words = text(e), alike = words && e.matches(ACTIVE) ? twins(root, tag, words) : [];
    return { up, keys, tag, path: path.join(" > "), words, nth: alike.indexOf(e), of: alike.length, crowd: e.parentElement?.childElementCount ?? 0, title: title(e) };
  }

  function find(d) {
    const up = d.up && find(d.up);
    const root = d.up ? up?.shadowRoot ?? up?.contentDocument : document;
    if (!root) return null;
    if (d.doc) return root.scrollingElement;
    for (const css of d.keys) { const e = only(root, css); if (e) return e; }
    let e = null;
    try { e = root.querySelector(d.path); } catch {}
    if (e && e.localName === d.tag && text(e) === d.words) return e;
    if (d.of) { const alike = twins(root, d.tag, d.words); if (alike.length === 1) return alike[0]; if (alike.length === d.of) return alike[d.nth]; }
    // Otro texto en el mismo sitio, como «Hola, Ana» y «Hola, Luis». Si alrededor no hay lo mismo, puede ser otra cosa.
    return e && e.localName === d.tag && (e.parentElement?.childElementCount ?? 0) === d.crowd ? e : null;
  }

  // --- Contar lo que hace el usuario -------------------------------------------

  function listen() {
    globalThis.mwatStop?.();
    // Dentro de un marco de otro dominio no se sabe a qué teléfono ni a qué elemento corresponde.
    try { for (let w = window; w !== top; w = w.parent) if (!w.frameElement) return; } catch { return; }
    const off = new AbortController(), { signal } = off;
    const timers = new Set();
    globalThis.mwatStop = () => { off.abort(); timers.forEach(clearTimeout); delete globalThis.mwatStop; };
    const tell = (message) => { if (!signal.aborted) mwatShare(JSON.stringify({ ...message, at: top.location.pathname, from: location.origin })); };
    const on = (type, act) => addEventListener(type, (e) => { if (e.isTrusted) act(e); }, { capture: true, passive: true, signal });
    const later = (ms, act) => { const t = setTimeout(() => { timers.delete(t); act(); }, ms); timers.add(t); return t; };
    const origin = (e) => { const n = e.composedPath()[0]; return n.nodeType === 1 ? n : n.parentElement ?? document.documentElement; };

    // Toques. El destino se anota al bajar el dedo: al soltarlo, la página ya puede ser otra.
    let down = null, rolling = 0;
    const roll = (ms) => { rolling = Math.max(rolling, performance.now() + ms); };
    on("pointerdown", (e) => {
      down = null;
      if (!e.isPrimary || e.button) return;
      const deep = origin(e), hot = deep.closest(ACTIVE) ?? deep, field = hot.closest("label")?.control ?? hot;
      if (field.type === "file") return tell({ do: "file" });
      if (field.matches(CHOSEN)) return;
      const box = hot.getBoundingClientRect();
      down = { on: where(hot), box, x: e.clientX, y: e.clientY, since: performance.now(), path: [], far: 0 };
      step(e);
    });
    const step = (e) => {
      const { box, path, since } = down;
      down.far = Math.max(down.far, Math.hypot(e.clientX - down.x, e.clientY - down.y));
      path.push([(e.clientX - box.x) / Math.max(1, box.width), (e.clientY - box.y) / Math.max(1, box.height), Math.round(performance.now() - since)]);
    };
    on("pointermove", (e) => { if (down && e.isPrimary) step(e); });
    on("pointerup", (e) => {
      if (!down || !e.isPrimary) return;
      step(e);
      const { path, far, since } = down, held = performance.now() - since;
      if (far > 10) { const every = Math.ceil(path.length / 60); tell({ do: "drag", on: down.on, path: path.filter((_, i) => i % every === 0 || i === path.length - 1) }); }
      else tell({ do: "tap", on: down.on, path: path.slice(0, 1), hold: held > 450 ? Math.min(Math.round(held), 1500) : 0 });
      down = null;
    });
    on("pointercancel", () => {
      // El navegador se queda con el gesto: para desplazar o por ser una pulsación larga.
      if (down && down.far > 4) roll(1500);
      else if (down && performance.now() - down.since > 400) tell({ do: "tap", on: down.on, path: down.path.slice(0, 1), hold: 700 });
      down = null;
    });

    // Desplazamiento: solo el que empezó el usuario. El que provoca la página ocurre en cada teléfono.
    on("wheel", () => roll(700));
    const moved = new Map();
    on("scroll", (e) => {
      if (performance.now() > rolling) return;
      roll(250);
      const whole = e.target === document, node = whole ? document.scrollingElement : e.target;
      if (!node || moved.has(node)) return;
      moved.set(node, later(50, () => {
        moved.delete(node);
        const part = (at, all, seen) => (all - seen > 1 ? Math.min(1, Math.max(0, at / (all - seen))) : null);
        const frame = window.frameElement;
        tell({ do: "scroll", on: whole ? { doc: true, up: frame ? where(frame) : null, keys: [] } : where(node), x: part(node.scrollLeft, node.scrollWidth, node.clientWidth), y: part(node.scrollTop, node.scrollHeight, node.clientHeight) });
      }));
    });

    // Teclado. Las letras llegan por `beforeinput`, ya compuestas (á, ñ); el resto, como teclas.
    const caret = (e) => { try { return e.selectionStart == null ? null : [e.selectionStart, e.selectionEnd]; } catch { return null; } };
    const spot = (e) => (e && e !== document.body && e !== document.documentElement ? where(e) : null);
    const secret = (e) => e.type === "password";
    const waits = new Map();
    const compare = (e) => { clearTimeout(waits.get(e)); waits.set(e, later(LETTERS, () => { waits.delete(e); if (e.isConnected) tell({ do: "value", on: where(e), value: e.value, secret: secret(e) }); })); };
    on("keydown", (e) => {
      if (e.isComposing || /^(Dead|Process|Unidentified|Control|Shift|Alt|AltGraph|Meta|CapsLock|NumLock|ContextMenu)$/.test(e.key)) return;
      const target = origin(e), letter = e.key.length === 1, held = (e.ctrlKey || e.altKey || e.metaKey) && !e.getModifierState("AltGraph");
      if (letter && !held && writes(target)) return;
      if (target.matches(CHOSEN) && !/^(Tab|Enter|Escape)$/.test(e.key)) return;
      // Copiar no se comparte; pegar, cortar y deshacer se notan en el campo.
      if (held && /^[cvxzy]$/i.test(e.key)) return;
      if (/^(Arrow|Page|Home|End| )/.test(e.key) && !writes(target)) roll(700);
      const name = [held && e.ctrlKey && "Control", held && e.altKey && "Alt", held && e.metaKey && "Meta", e.shiftKey && (held || !letter) && "Shift", e.key === " " ? "Space" : e.key].filter(Boolean).join("+");
      tell({ do: "key", key: name, on: spot(target), caret: caret(target) });
    });
    on("beforeinput", (e) => {
      const e0 = origin(e), pasted = /^insertFrom(Paste|Drop)$/.test(e.inputType);
      if (e.inputType !== "insertText" && !pasted) return;
      const words = e.data ?? e.dataTransfer?.getData("text/plain");
      if (words) tell({ do: "text", text: words, whole: pasted || words.length > 2, on: where(e0.isContentEditable ? e0.closest("[contenteditable]") ?? e0 : e0), caret: caret(e0), secret: secret(e0) });
    });
    on("compositionend", (e) => { const e0 = origin(e); if (e.data) tell({ do: "text", text: e.data, whole: e.data.length > 2, on: where(e0), caret: null, secret: secret(e0) }); });

    // Valores: los de los menús del navegador y, tras escribir, el del campo por si algo difiere.
    on("input", (e) => { const e0 = origin(e); if (e0.matches(CHOSEN)) tell(chosen(e0)); else if (e0.matches(TYPED)) compare(e0); });
    on("change", (e) => { const e0 = origin(e); if (e0.matches(CHOSEN)) tell(chosen(e0)); else if (/^(checkbox|radio)$/.test(e0.type)) tell({ do: "check", on: where(e0), checked: e0.checked }); });
  }

  const chosen = (e) => ({ do: "set", on: where(e), value: e.value, picks: e.localName === "select" ? [...e.selectedOptions].map((o) => [o.value, o.label]) : null });

  // --- Repetirlo ----------------------------------------------------------------

  const rest = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const inside = (outer, n) => { for (; n; n = n.parentElement ?? n.getRootNode().host ?? null) if (n === outer) return true; return false; };
  const active = (e) => e.getRootNode().activeElement === e;
  const announce = (e) => { for (const type of ["input", "change"]) e.dispatchEvent(new Event(type, { bubbles: true, composed: true })); };
  /** Escribe el valor como si lo hiciera el navegador: React y compañía sustituyen el de cada campo. */
  const put = (e, value) => { Object.getOwnPropertyDescriptor(Object.getPrototypeOf(e), "value").set.call(e, value); announce(e); };

  /** Puntos de la pantalla que corresponden a los que se tocaron, si de verdad se puede tocar ahí. */
  async function points(e, path) {
    const win = e.ownerDocument.defaultView, box = () => e.getBoundingClientRect();
    /** Dónde empieza en la pantalla el marco que lo contiene. */
    const shift = () => { let [x, y] = [0, 0]; for (let w = win; w.frameElement; w = w.parent) { const f = w.frameElement, b = f.getBoundingClientRect(); x += b.x + f.clientLeft; y += b.y + f.clientTop; } return [x, y]; };
    const seen = (x, y) => { const [dx, dy] = shift(); return x >= 0 && y >= 0 && x < win.innerWidth && y < win.innerHeight && x + dx >= 0 && y + dy >= 0 && x + dx < innerWidth && y + dy < innerHeight; };
    const first = (r) => [r.x + r.width * path[0][0], r.y + r.height * path[0][1]];
    let r = box();
    if (r.width < 1 || r.height < 1) return { miss: "hidden" };
    let [x, y] = first(r);
    if (!seen(x, y)) e.scrollIntoView({ block: "center", inline: "nearest", behavior: "instant" });
    r = box();
    await rest(35);
    const now = box();
    if (Math.abs(now.x - r.x) + Math.abs(now.y - r.y) > 1) return { miss: "moving" };
    [x, y] = first(now);
    const hit = e.getRootNode().elementFromPoint(x, y);
    if (!inside(e, hit) && !(e.control && inside(e.control, hit))) return { miss: "covered" };
    const [dx, dy] = shift();
    return { points: path.map(([fx, fy, t]) => [now.x + now.width * fx + dx, now.y + now.height * fy + dy, t ?? 0]) };
  }

  /** Hace lo que cuenta `m`, o devuelve en `miss` por qué todavía no. `force`: aunque sea otra página. */
  async function repeat(m, force) {
    if (!force && m.at !== location.pathname) return { miss: "elsewhere" };
    if (m.secret && m.from !== location.origin) return { skip: true };
    const e = m.on ? find(m.on) : null;
    if (m.on && !e) return { miss: "absent" };
    switch (m.do) {
      case "tap": case "drag": return points(e, m.path);
      case "scroll": {
        const at = (part, all, seen, old) => (part == null ? old : part * (all - seen));
        e.scrollTo({ left: at(m.x, e.scrollWidth, e.clientWidth, e.scrollLeft), top: at(m.y, e.scrollHeight, e.clientHeight, e.scrollTop), behavior: "instant" });
        return {};
      }
      case "key": case "text": {
        if (e && !active(e)) e.focus({ preventScroll: true });
        if (e && m.caret) try { if (e.selectionStart !== m.caret[0] || e.selectionEnd !== m.caret[1]) e.setSelectionRange(...m.caret); } catch {}
        return {};
      }
      case "value": if ("value" in e && e.value !== m.value && !e.disabled && !e.readOnly) put(e, m.value); return {};
      case "check": if (e.checked !== m.checked && !e.disabled) e.click(); return {};
      case "set": {
        if (e.disabled) return {};
        if (!m.picks) { if (e.value !== m.value) put(e, m.value); return {}; }
        const mine = [...e.options], picks = m.picks.map(([value, label]) => mine.find((o) => o.value === value && o.label === label) ?? mine.find((o) => o.label === label) ?? mine.find((o) => o.value === value));
        if (picks.includes(undefined)) return { miss: "absent" };
        if (mine.some((o) => o.selected !== picks.includes(o))) { for (const o of mine) o.selected = picks.includes(o); announce(e); }
        return {};
      }
    }
    return {};
  }

  return { listen, repeat, chosen };
})()
