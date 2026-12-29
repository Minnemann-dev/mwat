// Copia los datos que un sitio guarda en el navegador. Se ejecuta en un mundo aislado de la
// página: comparte su almacenamiento, pero no sus variables. `session.rs` llama a `read` y `write`.
(() => {
  const LIMIT = 50e6; // bytes; por encima no es una sesión, es una base de datos
  const PIECE = 0x8000;
  const pack = (buffer) => {
    const b = new Uint8Array(buffer);
    let s = "";
    for (let i = 0; i < b.length; i += PIECE) s += String.fromCharCode(...b.subarray(i, i + PIECE));
    return btoa(s);
  };
  const unpack = (s) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));
  const each = async (list, f) => { const out = []; for (const x of list) out.push(await f(x)); return out; };
  const done = (request) => new Promise((ok, fail) => {
    request.onsuccess = () => ok(request.result);
    request.onerror = () => fail(request.error);
  });

  // IndexedDB guarda más tipos que JSON: los que no existen en JSON viajan como {$: tipo, v: valor}.
  async function encode(v) {
    if (v === null || typeof v === "string" || typeof v === "boolean") return v;
    if (typeof v === "number") return Number.isFinite(v) ? v : { $: "number", v: String(v) };
    if (v === undefined) return { $: "undefined" };
    if (typeof v === "bigint") return { $: "bigint", v: String(v) };
    if (v instanceof Date) return { $: "date", v: v.getTime() };
    if (v instanceof RegExp) return { $: "regexp", v: [v.source, v.flags] };
    if (v instanceof ArrayBuffer) return { $: "buffer", v: pack(v) };
    if (ArrayBuffer.isView(v)) return { $: "view", k: v.constructor.name, v: pack(v.buffer.slice(v.byteOffset, v.byteOffset + v.byteLength)) };
    if (v instanceof Blob) return { $: "blob", t: v.type, n: v.name, v: pack(await v.arrayBuffer()) };
    if (v instanceof Map) return { $: "map", v: await each(v, encode) };
    if (v instanceof Set) return { $: "set", v: await each(v, encode) };
    if (Array.isArray(v)) return each(v, encode);
    // CryptoKey, ImageBitmap y otros objetos del navegador no se pueden leer.
    if (typeof v !== "object" || Object.prototype.toString.call(v) !== "[object Object]") throw Error("tipo no copiable");
    return { $: "object", v: await each(Object.entries(v), encode) };
  }
  function decode(v) {
    if (Array.isArray(v)) return v.map(decode);
    if (v === null || typeof v !== "object") return v;
    switch (v.$) {
      case "number": return Number(v.v);
      case "undefined": return undefined;
      case "bigint": return BigInt(v.v);
      case "date": return new Date(v.v);
      case "regexp": return new RegExp(...v.v);
      case "buffer": return unpack(v.v).buffer;
      case "view": { const { buffer } = unpack(v.v); return v.k === "Uint8Array" ? new Uint8Array(buffer) : new globalThis[v.k](buffer); }
      case "blob": return v.n == null ? new Blob([unpack(v.v)], { type: v.t }) : new File([unpack(v.v)], v.n, { type: v.t });
      case "map": return new Map(v.v.map(decode));
      case "set": return new Set(v.v.map(decode));
      default: return Object.fromEntries(v.v.map(decode));
    }
  }

  async function readBase({ name }) {
    const base = await done(indexedDB.open(name));
    try {
      const stores = await each(base.objectStoreNames, async (title) => {
        const store = base.transaction(title).objectStore(title);
        const indexes = [...store.indexNames].map((n) => store.index(n))
          .map((i) => ({ name: i.name, path: i.keyPath, unique: i.unique, multi: i.multiEntry }));
        // Todo a la vez: la transacción se cierra al esperar algo que no sea IndexedDB.
        const [keys, values] = await Promise.all([done(store.getAllKeys()), done(store.getAll())]);
        const rows = await each(keys.map((k, i) => [k, values[i]]), encode);
        return { name: title, path: store.keyPath, auto: store.autoIncrement, indexes, rows };
      });
      return { name, version: base.version, stores };
    } finally { base.close(); }
  }
  async function writeBase({ name, version, stores }) {
    const request = indexedDB.open(name, version);
    request.onupgradeneeded = () => {
      for (const s of stores) {
        const store = request.result.createObjectStore(s.name, { keyPath: s.path, autoIncrement: s.auto });
        for (const i of s.indexes) store.createIndex(i.name, i.path, { unique: i.unique, multiEntry: i.multi });
      }
    };
    const base = await done(request);
    try {
      for (const s of stores.filter((s) => s.rows.length)) {
        const work = base.transaction(s.name, "readwrite");
        const finished = new Promise((ok, fail) => { work.oncomplete = ok; work.onabort = () => fail(work.error); });
        for (const [key, value] of s.rows.map(decode)) {
          if (s.path === null) work.objectStore(s.name).put(value, key); else work.objectStore(s.name).put(value);
        }
        await finished;
      }
    } finally { base.close(); }
  }

  const AREAS = ["localStorage", "sessionStorage"];
  return {
    async read() {
      const out = { origin: location.origin, areas: {}, bases: [], lost: [] };
      for (const area of AREAS) {
        try { out.areas[area] = Object.entries(globalThis[area]); } catch { out.lost.push(area); }
      }
      let list = [];
      try { list = await indexedDB.databases(); } catch {}
      const used = list.length ? (await navigator.storage?.estimate?.())?.usage ?? 0 : 0;
      for (const base of list) {
        try {
          if (used > LIMIT) throw Error("demasiado grande");
          out.bases.push(await readBase(base));
        } catch { out.lost.push(`IndexedDB «${base.name}»`); }
      }
      return out;
    },
    async write({ areas, bases }) {
      const lost = [];
      for (const [area, entries] of Object.entries(areas)) {
        try { for (const [key, value] of entries) globalThis[area].setItem(key, value); } catch { lost.push(area); }
      }
      for (const base of bases) {
        try { await writeBase(base); } catch { lost.push(`IndexedDB «${base.name}»`); }
      }
      return lost;
    },
  };
})()
