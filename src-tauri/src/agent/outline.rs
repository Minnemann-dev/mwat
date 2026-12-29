//! La página en texto, como la describe el navegador a un lector de pantalla. Es lo que lee la IA y
//! donde busca lo que debe tocar.
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// Lo que se puede tocar o rellenar.
const USABLE: &[&str] = &[
    "button", "link", "textbox", "searchbox", "checkbox", "radio", "combobox", "listbox", "option", "menuitem",
    "menuitemcheckbox", "menuitemradio", "tab", "switch", "slider", "spinbutton", "treeitem", "DisclosureTriangle", "Date",
    "DateTime", "InputTime", "ColorWell", "PopUpButton", "Video", "Audio", "clickable",
];
/// Agrupaciones que ayudan a entender la página.
const GROUPS: &[&str] = &[
    "alert", "alertdialog", "article", "banner", "complementary", "contentinfo", "dialog", "figure", "form", "grid", "group",
    "list", "listitem", "log", "main", "menu", "menubar", "navigation", "radiogroup", "region", "row", "search", "status",
    "table", "tablist", "tabpanel", "toolbar", "tree", "Iframe",
];

/// Caja de un elemento en la pantalla del teléfono, y si muestra la mano al pasar por encima.
#[derive(Clone, Copy, Default, Debug)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub pointer: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Item {
    /// `backendNodeId` del navegador: vale mientras el elemento exista.
    pub id: u64,
    pub role: String,
    pub name: String,
    pub notes: Vec<String>,
    /// Hacia dónde queda, si no está a la vista.
    pub away: Option<char>,
}

#[derive(Clone, Debug, Default)]
pub struct Branch {
    pub item: Item,
    pub children: Vec<Branch>,
}

/// Árbol de un marco, y de los marcos que contiene.
pub struct Tree<'a> {
    nodes: HashMap<&'a str, &'a Value>,
    root: &'a str,
    /// Marcos interiores, por el elemento que los contiene.
    frames: &'a HashMap<u64, Vec<Branch>>,
    places: &'a HashMap<u64, Place>,
    screen: (f64, f64),
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key]["value"].as_str().unwrap_or_default()
}

fn squeeze(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Minúsculas y sin tildes, para comparar lo que escribe una persona.
pub fn fold(s: &str) -> String {
    squeeze(s)
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201c}' | '\u{201d}' => '"',
            c => c,
        })
        .collect()
}

impl Item {
    pub fn usable(&self) -> bool {
        USABLE.contains(&self.role.as_str())
    }

    /// Cómo nombrarlo en un mensaje.
    pub fn title(&self) -> String {
        format!("{} \"{}\"", self.role.to_lowercase(), shorten(&self.name, 60))
    }

    pub fn line(&self) -> String {
        let role = match self.role.as_str() {
            "listitem" => "item",
            "contentinfo" => "footer",
            "banner" => "header",
            "image" => "img",
            r => r,
        };
        let mut out = role.to_lowercase();
        if self.role == "text" {
            return format!("text: {}{}", self.name, self.away.map(|a| format!(" {a}")).unwrap_or_default());
        }
        if !self.name.is_empty() {
            out += &format!(" \"{}\"", self.name);
        }
        if self.usable() || self.role == "Iframe" {
            out += &format!(" [e{}]", self.id);
        }
        for note in &self.notes {
            out += &format!(" {note}");
        }
        if let Some(away) = self.away {
            out += &format!(" {away}");
        }
        out
    }
}

impl Branch {
    fn text(&self) -> String {
        let mut all = vec![self.item.name.clone()];
        if self.item.name.is_empty() {
            all.extend(self.children.iter().map(Branch::text));
        }
        squeeze(&all.join(" "))
    }

    fn any(&self, test: &impl Fn(&Item) -> bool) -> bool {
        test(&self.item) || self.children.iter().any(|c| c.any(test))
    }

    /// Recorre el árbol con el camino de cada elemento.
    pub fn each<'a>(&'a self, path: &mut Vec<&'a Item>, visit: &mut impl FnMut(&'a Item, &[&'a Item])) {
        visit(&self.item, path);
        path.push(&self.item);
        for child in &self.children {
            child.each(path, visit);
        }
        path.pop();
    }

    fn write(&self, depth: usize, out: &mut Vec<String>) {
        out.push(format!("{}- {}", "  ".repeat(depth), self.item.line()));
        for child in &self.children {
            child.write(depth + 1, out);
        }
    }
}

pub fn lines(branches: &[Branch]) -> Vec<String> {
    let mut out = vec![];
    for b in branches {
        b.write(0, &mut out);
    }
    out
}

impl<'a> Tree<'a> {
    pub fn new(nodes: &'a [Value], frames: &'a HashMap<u64, Vec<Branch>>, places: &'a HashMap<u64, Place>, screen: (f64, f64)) -> Self {
        let id = |n: &'a Value| n["nodeId"].as_str().unwrap_or_default();
        Self { root: nodes.first().map(id).unwrap_or_default(), nodes: nodes.iter().map(|n| (id(n), n)).collect(), frames, places, screen }
    }

    pub fn branches(&self) -> Vec<Branch> {
        self.nodes.get(self.root).map(|n| self.children(n)).unwrap_or_default()
    }

    fn children(&self, node: &'a Value) -> Vec<Branch> {
        let mut all: Vec<Branch> = vec![];
        for child in node["childIds"].as_array().into_iter().flatten() {
            let Some(child) = child.as_str().and_then(|id| self.nodes.get(id)) else { continue };
            for next in self.branch(child) {
                match all.last_mut() {
                    // Los trozos de una misma frase, como «Hola <b>Ana</b>», van en una línea.
                    Some(last) if last.item.role == "text" && next.item.role == "text" && self.same_line(last.item.id, next.item.id) => {
                        last.item.name = squeeze(&format!("{} {}", last.item.name, next.item.name));
                    }
                    _ => all.push(next),
                }
            }
        }
        all
    }

    fn same_line(&self, a: u64, b: u64) -> bool {
        match (self.places.get(&a), self.places.get(&b)) {
            (Some(a), Some(b)) => a.y < b.y + b.h - 2.0 && b.y < a.y + a.h - 2.0 || (b.y - a.y - a.h).abs() < 1.0 && b.x < a.x,
            _ => false,
        }
    }

    fn away(&self, id: u64) -> Option<char> {
        let p = self.places.get(&id).filter(|p| p.w > 0.0 && p.h > 0.0)?;
        let (w, h) = self.screen;
        match () {
            _ if p.y >= h - 2.0 => Some('↓'),
            _ if p.y + p.h <= 2.0 => Some('↑'),
            _ if p.x >= w - 2.0 => Some('→'),
            _ if p.x + p.w <= 2.0 => Some('←'),
            _ => None,
        }
    }

    fn branch(&self, node: &'a Value) -> Vec<Branch> {
        let id = node["backendDOMNodeId"].as_u64().unwrap_or(0);
        let ignored = node["ignored"].as_bool().unwrap_or(false);
        let role = if ignored { "generic" } else { text(node, "role") };
        let name = squeeze(text(node, "name"));
        let item = |role: &str, name: String, notes| Item { id, role: role.into(), name, notes, away: self.away(id) };
        match role {
            "InlineTextBox" | "LineBreak" | "ListMarker" => return vec![],
            "StaticText" if name.is_empty() => return vec![],
            "StaticText" => return vec![Branch { item: item("text", name, vec![]), children: vec![] }],
            _ => {}
        }
        if USABLE.contains(&role) {
            let children = if matches!(role, "listbox" | "treeitem") { self.children(node) } else { vec![] };
            // Dentro de un enlace o de una pestaña puede haber otros controles.
            let inner = if matches!(role, "link" | "option" | "menuitem" | "tab" | "listbox" | "treeitem" | "combobox") && children.is_empty() {
                self.children(node).into_iter().filter(|c| role != "combobox" && c.any(&Item::usable)).collect()
            } else {
                children
            };
            let named = if name.is_empty() { squeeze(&self.children(node).iter().map(Branch::text).collect::<Vec<_>>().join(" ")) } else { name };
            return vec![Branch { item: item(role, named, notes(node, role)), children: inner }];
        }
        if role == "Iframe" {
            let children = self.frames.get(&id).cloned();
            let notes = if children.is_none() { vec!["(another site: its content can't be read; use a screenshot and x,y)".into()] } else { vec![] };
            return vec![Branch { item: item(role, name, notes), children: children.unwrap_or_default() }];
        }
        let children = self.children(node);
        if role == "heading" {
            return vec![Branch { item: item(role, name, notes(node, role)), children: children.into_iter().filter(|c| c.any(&Item::usable)).collect() }];
        }
        if matches!(role, "img" | "image" | "SvgRoot" | "Canvas" | "progressbar" | "meter") {
            let role = if role == "SvgRoot" { "image" } else { role };
            let known = !name.is_empty() || matches!(role, "Canvas" | "progressbar" | "meter");
            return if known { vec![Branch { item: item(role, name, notes(node, role)), children: vec![] }] } else { children };
        }
        // Lo que muestra la mano y no tiene un papel declarado también se puede tocar.
        let labelled = role == "LabelText" && children.iter().any(|c| c.any(&Item::usable));
        if self.places.get(&id).is_some_and(|p| p.pointer) && !labelled && !children.is_empty() {
            let name = squeeze(&children.iter().map(Branch::text).collect::<Vec<_>>().join(" "));
            let inner = children.into_iter().filter(|c| c.any(&Item::usable)).collect();
            return vec![Branch { item: item("clickable", shorten(&name, 100), vec![]), children: inner }];
        }
        if !GROUPS.contains(&role) {
            return children;
        }
        match children.len() {
            0 if name.is_empty() => vec![],
            // Un grupo sin nombre con una sola cosa no aporta nada.
            1 if name.is_empty() && !matches!(role, "dialog" | "alertdialog" | "alert" | "status") => children,
            _ => vec![Branch { item: item(role, name, notes(node, role)), children }],
        }
    }
}

pub fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max { s.into() } else { s.chars().take(max - 1).chain(['…']).collect() }
}

/// Estado del elemento: marcado, desactivado, abierto…
fn notes(node: &Value, role: &str) -> Vec<String> {
    let mut out = vec![];
    let value = match &node["value"]["value"] {
        Value::String(s) => squeeze(s),
        Value::Null => String::new(),
        other => other.to_string(),
    };
    if !value.is_empty() && !matches!(role, "option" | "radio" | "button") {
        out.push(format!("= \"{}\"", shorten(&value, 200)));
    }
    for p in node["properties"].as_array().into_iter().flatten() {
        let v = &p["value"]["value"];
        let on = *v == true || *v == "true";
        match p["name"].as_str().unwrap_or_default() {
            "level" if role == "heading" => out.push(format!("level {v}")),
            "checked" => out.push(if on { "checked" } else if *v == "mixed" { "partly checked" } else { "unchecked" }.into()),
            "expanded" => out.push(if on { "expanded" } else { "collapsed" }.into()),
            "invalid" if *v != "false" && *v != false => out.push("invalid".into()),
            name @ ("disabled" | "pressed" | "selected" | "required" | "readonly" | "focused" | "busy") if on => out.push(name.into()),
            _ => {}
        }
    }
    out
}

/// Sitio y cursor de cada elemento, según `DOMSnapshot.captureSnapshot` con el estilo `cursor`. `width` es
/// lo que mide la página para sí misma: al grabar con más densidad, el navegador da todo agrandado.
pub fn places(snapshot: &Value, width: f64) -> HashMap<u64, Place> {
    let doc = &snapshot["documents"][0];
    let (nodes, layout) = (&doc["nodes"], &doc["layout"]);
    let hand = snapshot["strings"].as_array().and_then(|s| s.iter().position(|s| s == "pointer"));
    let index = |v: &Value| v.as_u64().map(|n| n as usize);
    let html = snapshot["strings"].as_array().and_then(|s| s.iter().position(|s| s == "HTML"));
    let root = layout["nodeIndex"].as_array().into_iter().flatten().position(|n| html.is_some() && index(n).is_some_and(|n| index(&nodes["nodeName"][n]) == html));
    let k = root.and_then(|i| layout["bounds"][i][2].as_f64()).map(|w| w / width).filter(|k| k.is_finite() && *k > 0.0).unwrap_or(1.0);
    let mut boxes: HashMap<usize, Place> = HashMap::new();
    for (i, node) in layout["nodeIndex"].as_array().into_iter().flatten().enumerate() {
        let (Some(node), b) = (index(node), &layout["bounds"][i]) else { continue };
        let n = |at: usize| b[at].as_f64().unwrap_or(0.0);
        let (sx, sy) = (doc["scrollOffsetX"].as_f64().unwrap_or(0.0), doc["scrollOffsetY"].as_f64().unwrap_or(0.0));
        let pointer = hand.is_some() && index(&layout["styles"][i][0]) == hand;
        boxes.entry(node).or_insert(Place { x: (n(0) - sx) / k, y: (n(1) - sy) / k, w: n(2) / k, h: n(3) / k, pointer });
    }
    // El cursor se hereda: solo cuenta el elemento más externo que lo pone.
    let hands: HashSet<usize> = boxes.iter().filter(|b| b.1.pointer).map(|b| *b.0).collect();
    boxes
        .into_iter()
        .filter_map(|(i, mut p)| {
            p.pointer = p.pointer && nodes["nodeType"][i] == 1 && !index(&nodes["parentIndex"][i]).is_some_and(|up| hands.contains(&up));
            Some((nodes["backendNodeId"][i].as_u64()?, p))
        })
        .collect()
}

/// Algo que coincide con un texto.
#[derive(Clone, Copy, Debug)]
pub struct Hit<'a> {
    pub item: &'a Item,
    /// Cuanto menor, mejor coincide.
    pub rank: u8,
    /// Está en una ventana de la página.
    pub dialog: bool,
}

/// Lo que coincide con un texto.
pub fn matching<'a>(branches: &'a [Branch], wanted: &str) -> Vec<Hit<'a>> {
    let (exact, loose) = (squeeze(wanted), fold(wanted));
    let mut all = vec![];
    for b in branches {
        b.each(&mut vec![], &mut |item, path| {
            if item.name.is_empty() || GROUPS.contains(&item.role.as_str()) {
                return;
            }
            let name = fold(&item.name);
            let how = match () {
                _ if item.name == exact => 0,
                _ if name == loose => 1,
                _ if name.starts_with(&loose) => 2,
                _ if name.contains(&loose) => 3,
                _ => return,
            };
            // Un texto suelto cuenta menos que un control, salvo que coincida mejor.
            let rank = how * 2 + u8::from(!item.usable());
            let dialog = path.iter().any(|p| matches!(p.role.as_str(), "dialog" | "alertdialog"));
            // El texto de un control ya está representado por el propio control.
            if path.iter().any(|p| p.usable() && fold(&p.name).contains(&loose)) && !item.usable() {
                return;
            }
            all.push(Hit { item, rank, dialog });
        });
    }
    all
}

/// Lo que mejor coincide.
pub fn best<'a>(all: &[Hit<'a>]) -> Vec<Hit<'a>> {
    let top = all.iter().map(|h| h.rank).min();
    all.iter().filter(|h| Some(h.rank) == top).copied().collect()
}

/// Lo que puede delimitar una búsqueda: un grupo por su papel («dialog») o cualquier cosa por su nombre.
pub fn scopes(branches: &[Branch], wanted: &str) -> Vec<u64> {
    let loose = fold(wanted);
    let mut all: Vec<(u8, u64)> = vec![];
    for b in branches {
        b.each(&mut vec![], &mut |item, _| {
            let name = fold(&item.name);
            let how = match () {
                _ if item.role == loose || loose == "dialog" && item.role == "alertdialog" => 0,
                _ if name.is_empty() => return,
                _ if name == loose => 1,
                _ if name.starts_with(&loose) => 2,
                _ if name.contains(&loose) => 3,
                _ => return,
            };
            all.push((how, item.id));
        });
    }
    let top = all.iter().map(|a| a.0).min();
    all.into_iter().filter(|a| Some(a.0) == top).map(|a| a.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn node(id: u64, role: &str, name: &str, children: &[u64]) -> Value {
        json!({"nodeId": id.to_string(), "ignored": role.is_empty(), "role": {"value": role}, "name": {"value": name},
               "childIds": children.iter().map(u64::to_string).collect::<Vec<_>>(), "backendDOMNodeId": id})
    }

    fn page() -> Vec<Value> {
        let mut check = node(9, "checkbox", "Recordarme", &[]);
        check["properties"] = json!([{"name": "checked", "value": {"value": "false"}}, {"name": "focusable", "value": {"value": true}}]);
        let mut mail = node(8, "textbox", "Correo", &[]);
        mail["value"] = json!({"value": "ana@x.cl"});
        let mut title = node(3, "heading", "Entrar", &[4]);
        title["properties"] = json!([{"name": "level", "value": {"value": 1}}]);
        vec![
            node(1, "RootWebArea", "Cuenta", &[2]),
            node(2, "", "", &[3, 5, 8, 9, 10, 12]),
            title,
            node(4, "StaticText", "Entrar", &[]),
            node(5, "paragraph", "", &[6, 7]),
            node(6, "StaticText", "Hola ", &[]),
            node(7, "StaticText", "Ana", &[]),
            mail,
            check,
            node(10, "button", "Entrar", &[11]),
            node(11, "StaticText", "Entrar", &[]),
            node(12, "", "", &[13]),
            node(13, "StaticText", "Ver términos", &[]),
        ]
    }

    fn read(nodes: &[Value]) -> Vec<Branch> {
        let line = |x, y| Place { x, y, w: 40.0, h: 16.0, pointer: false };
        let places = HashMap::from([(6, line(0.0, 50.0)), (7, line(40.0, 50.0)), (10, line(0.0, 900.0)), (12, Place { pointer: true, ..line(0.0, 90.0) })]);
        Tree::new(nodes, &HashMap::new(), &places, (400.0, 700.0)).branches()
    }

    #[test]
    fn la_pagina_en_texto() {
        assert_eq!(
            lines(&read(&page())),
            [
                "- heading \"Entrar\" level 1",
                "- text: Hola Ana",
                "- textbox \"Correo\" [e8] = \"ana@x.cl\"",
                "- checkbox \"Recordarme\" [e9] unchecked",
                "- button \"Entrar\" [e10] ↓",
                "- clickable \"Ver términos\" [e12]",
            ]
        );
    }

    #[test]
    fn busca_como_una_persona() {
        let page = read(&page());
        let ids = |t: &str| best(&matching(&page, t)).iter().map(|h| h.item.id).collect::<Vec<_>>();
        assert_eq!(ids("Entrar"), [10], "el botón, no el título");
        assert_eq!(ids("correo"), [8], "sin distinguir mayúsculas");
        assert_eq!(ids("ver terminos"), [12], "ni tildes");
        assert_eq!(ids("record"), [9], "basta el principio");
        assert_eq!(ids("Hola Ana"), [6]);
        assert!(ids("Salir").is_empty());
        assert_eq!(scopes(&page, "Entrar"), [3, 10], "el título también delimita");
        assert_eq!(scopes(&page, "heading"), [3]);
    }
}
