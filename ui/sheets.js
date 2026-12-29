// Lo que se muestra dentro de la pantalla del teléfono: dirección, clonar, editar y borrar.
import { el, icon, nextTone, setTone, swatches } from "./look.js";

export const short = (url) => url.replace(/^https?:\/\//, "").replace(/\/$/, "");

function header(title, close) {
  return el("header", {}, el("h1", {}, title),
    close && el("button", { type: "button", className: "round", ariaLabel: "Cerrar", title: "Cerrar (Esc)", onclick: close }, icon("x")));
}

/** Aviso de error. El color va solo en el icono: el texto se lee sobre cualquier fondo. */
function alarm(text) {
  const label = el("span");
  const node = el("p", { className: "error", role: "alert" }, icon("triangle-alert"), label);
  const set = (text) => { label.textContent = text ?? ""; node.hidden = !text; };
  set(text);
  return { node, set };
}

/** Escribir una dirección o elegir una reciente. */
export function address({ value, recent, error, close, go }) {
  const input = el("input", { value, placeholder: "3000 o ejemplo.com", spellcheck: false, autocomplete: "off", ariaLabel: "Dirección" });
  const list = el("div", { className: "recent" });
  const problem = alarm(error);
  let typed = false;
  let at = -1;
  const show = () => {
    const query = typed ? input.value.trim().toLowerCase() : "";
    at = -1;
    list.replaceChildren(...recent.filter((u) => u.toLowerCase().includes(query)).slice(0, 8)
      .map((u) => el("button", { type: "button", title: u, onclick: () => go(u) }, icon("history"), el("span", {}, short(u)))));
  };
  input.oninput = () => { typed = true; problem.set(); show(); };
  input.onkeydown = (e) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (!step || !list.children.length) return;
    e.preventDefault();
    list.children[at]?.classList.remove("on");
    at = (at + step + list.children.length) % list.children.length;
    list.children[at].classList.add("on");
    input.value = list.children[at].title;
  };
  show();
  const form = el("form", { onsubmit: async (e) => {
    e.preventDefault();
    try { await go(input.value); } catch (e) { problem.set(String(e)); }
  } }, el("div", { className: "field" }, icon("globe"), input, el("button", { className: "main", ariaLabel: "Abrir" }, icon("arrow-right"))), problem.node);
  return {
    focus: () => { input.focus(); input.select(); },
    nodes: [header(close ? "Cambiar dirección" : "¿Qué web quieres probar?", close), form, list,
      !recent.length && el("p", {}, "Para un proyecto local basta el puerto, por ejemplo 3000."),
      !close && el("p", {}, "El botón del borde derecho, o F9, muestra las opciones.")],
  };
}

export function waiting({ host, cancel }) {
  return { nodes: [el("div", { className: "waiting" }, el("span", {}, `Abriendo ${host}`), el("i"), el("button", { type: "button", onclick: cancel }, "Cambiar dirección"))] };
}

/** Nombre y tono, comunes a clonar y editar. */
function identity(name, tone, onTone) {
  const input = el("input", { value: name, maxLength: 40, required: true, autocomplete: "off", spellcheck: false, ariaLabel: "Nombre" });
  return { input, nodes: [el("div", { className: "field" }, input), swatches(tone, onTone)] };
}

export function clone({ phones, host, close, run }) {
  let tone = nextTone(phones);
  let n = 2;
  while (phones.some((p) => p.name === `Clon ${n}`)) n++;
  const { input, nodes } = identity(`Clon ${n}`, tone, (t) => (tone = t));
  const choice = (value, checked, title, text) =>
    el("label", {}, el("input", { type: "radio", name: "session", value, checked }), el("b", {}, title), el("small", {}, text));
  const problem = alarm();
  const submit = el("button", { className: "main" }, "Abrir clon");
  const form = el("form", { onsubmit: async (e) => {
    e.preventDefault();
    submit.disabled = true;
    submit.textContent = "Abriendo…";
    try { await run({ name: input.value, tone, session: form.elements.session.value === "yes" }); }
    catch (e) { problem.set(String(e)); submit.disabled = false; submit.textContent = "Abrir clon"; }
  } }, ...nodes, el("div", { className: "choices" },
    choice("yes", true, "Con esta sesión", host ? `Copia las cookies y los datos de ${host}.` : "Copia las cookies guardadas."),
    choice("no", false, "Desde cero", "Sin cookies ni datos, como un teléfono nuevo.")), problem.node, submit);
  return { focus: () => input.select(), nodes: [header("Clonar teléfono", close), form] };
}

export function edit({ phone, close, run }) {
  let { tone } = phone;
  const { input, nodes } = identity(phone.name, tone, (t) => (tone = t));
  const form = el("form", { onsubmit: (e) => { e.preventDefault(); run({ name: input.value, tone }); } }, ...nodes, el("button", { className: "main" }, "Guardar"));
  return { focus: () => input.select(), nodes: [header("Editar teléfono", close), form] };
}

export function remove({ phone, close, run }) {
  const cancel = el("button", { type: "button", onclick: close }, "Cancelar");
  return {
    focus: () => cancel.focus(),
    nodes: [header(`¿Borrar ${phone.name}?`, close), el("p", {}, "Se elimina del equipo junto con su sesión: cookies y datos guardados. No se puede deshacer."),
      el("div", { className: "buttons" }, cancel, el("button", { type: "button", className: "danger", onclick: run }, "Borrar"))],
  };
}

export const toneDot = (tone, off) => setTone(el("i", { className: off ? "dot off" : "dot" }), tone);
