//! Lo que la IA ve y hace en la página: leerla, tocarla, escribir en ella y comprobar qué pasó.
use super::{
    outline::{self, Branch, Item, Tree},
    thrown, wording, Call, Reply, Traffic,
};
use crate::{cdp, commands, dialogs, instance::Phone, Result};
use base64::Engine;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    future::Future,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::time::{sleep, timeout};

const SCRIPT: &str = include_str!("page.js");

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// Lo que se señala en la página.
enum Spot {
    /// Punto de la pantalla del teléfono, en píxeles CSS: los mismos de una captura.
    Point(f64, f64),
    /// Referencia del navegador al elemento, y cómo se le llama en la lectura de la página.
    Element(String, String),
}

/// Direcciones cortas: sin el servidor cuando es el de la propia página.
pub fn brief(url: &str, home: &str) -> String {
    let short = match (tauri::Url::parse(url), tauri::Url::parse(home)) {
        (Ok(a), Ok(b)) if a.origin() == b.origin() => url[a.origin().ascii_serialization().len()..].to_string(),
        _ => url.to_string(),
    };
    outline::shorten(&short, 160)
}

impl Traffic {
    /// Lo que vale la pena contar: llamadas a APIs y fallos. Al cambiar de página se cancela lo que
    /// quedaba, y eso no es un fallo.
    fn matters(&self) -> bool {
        let canceled = self.error.as_deref() == Some("Cancelada");
        !canceled && !self.url.ends_with("/favicon.ico") && (matches!(self.kind.as_str(), "Fetch" | "XHR") || self.error.is_some() || self.status.is_some_and(|s| s >= 400))
    }

    fn line(&self, home: &str) -> String {
        let result = match (&self.error, self.status) {
            (Some(e), _) => format!("failed: {}", super::info::failure(e)),
            (_, Some(s)) => s.to_string(),
            _ => "pending".into(),
        };
        let time = self.duration.map(|d| format!(" ({d:.0} ms)")).unwrap_or_default();
        format!("{} {} → {result}{time}", self.method, brief(&self.url, home))
    }
}

impl Phone {
    /// Llama a una función de `page.js`.
    pub(super) async fn js(&self, call: &str) -> Result<Value> {
        let params = json!({"expression": format!("({SCRIPT}).{call}"), "awaitPromise": true, "returnByValue": true, "userGesture": true});
        let out = self.page("Runtime.evaluate", params).await?;
        out.get("exceptionDetails").map_or_else(|| Ok(out["result"]["value"].clone()), |d| Err(thrown(d)))
    }

    /// La misma, con un elemento en `this`. `by_value` pide el resultado y no una referencia.
    async fn js_on(&self, object: &str, name: &str, args: &[Value], by_value: bool) -> Result<Value> {
        let args: Vec<_> = args.iter().map(|v| json!({"value": v})).collect();
        let code = format!("function (...args) {{ return ({SCRIPT}).{name}.apply(this, args); }}");
        let params = json!({"objectId": object, "functionDeclaration": code, "arguments": args, "awaitPromise": true,
                            "returnByValue": by_value, "userGesture": true});
        let out = self.page("Runtime.callFunctionOn", params).await?;
        if let Some(d) = out.get("exceptionDetails") {
            return Err(thrown(d));
        }
        Ok(if by_value { out["result"]["value"].clone() } else { out["result"]["objectId"].clone() })
    }

    /// Un elemento que elige `page.js`.
    async fn js_ref(&self, call: &str) -> Result<String> {
        let out = self.page("Runtime.evaluate", json!({"expression": format!("({SCRIPT}).{call}")})).await?;
        out["result"]["objectId"].as_str().map(Into::into).ok_or_else(|| out.get("exceptionDetails").map_or("Nothing there".into(), thrown))
    }

    /// Falla si aún no hay ninguna página, o si una pregunta suya la tiene detenida.
    pub(super) async fn open_page(&self) -> Result<()> {
        if let Some(q) = self.agent.blocked() {
            return Err(wording(&q));
        }
        // Una hoja de la interfaz taparía el sitio.
        if self.ui("mwat.ready()").await? == true { Ok(()) } else { Err("No page is open in this phone. Open one with navigate.".into()) }
    }

    async fn outline(&self) -> Result<Vec<Branch>> {
        let screen = self.js("screen()").await?;
        let snapshot = self.page("DOMSnapshot.captureSnapshot", json!({"computedStyles": ["cursor"]})).await?;
        let places = outline::places(&snapshot);
        let size = (screen["w"].as_f64().unwrap_or(0.0), screen["h"].as_f64().unwrap_or(0.0));
        let tree = self.page("Page.getFrameTree", json!({})).await?;
        let mut waiting: Vec<Value> = tree["frameTree"]["childFrames"].as_array().cloned().unwrap_or_default();
        let mut inside = vec![];
        while let Some(frame) = waiting.pop() {
            waiting.extend(frame["childFrames"].as_array().cloned().unwrap_or_default());
            inside.push(frame["frame"]["id"].clone());
        }
        let mut frames: HashMap<u64, Vec<Branch>> = HashMap::new();
        // De dentro hacia fuera: cada marco puede contener otros.
        for id in inside.iter().rev() {
            let owner = self.page("DOM.getFrameOwner", json!({"frameId": id})).await;
            let nodes = self.page("Accessibility.getFullAXTree", json!({"frameId": id})).await;
            if let (Ok(owner), Ok(nodes)) = (owner, nodes) {
                let nodes = nodes["nodes"].as_array().cloned().unwrap_or_default();
                let branches = Tree::new(&nodes, &frames, &HashMap::new(), size).branches();
                frames.insert(owner["backendNodeId"].as_u64().unwrap_or(0), branches);
            }
        }
        let nodes = self.page("Accessibility.getFullAXTree", json!({})).await?;
        let nodes = nodes["nodes"].as_array().cloned().unwrap_or_default();
        Ok(Tree::new(&nodes, &frames, &places, size).branches())
    }

    async fn element(&self, id: u64) -> Result<String> {
        let gone = |_| format!("e{id} is no longer in the page. Read the page again.");
        let node = self.page("DOM.resolveNode", json!({"backendNodeId": id})).await.map_err(gone)?;
        node["object"]["objectId"].as_str().map(Into::into).ok_or_else(|| gone(String::new()))
    }

    async fn select(&self, css: &str) -> Result<Option<String>> {
        let out = self.page("Runtime.evaluate", json!({"expression": format!("document.querySelector({})", json!(css))})).await?;
        match out.get("exceptionDetails") {
            Some(d) => Err(thrown(d)),
            None => Ok(out["result"]["objectId"].as_str().map(Into::into)),
        }
    }

    /// Encuentra lo que se nombró: una referencia, un texto a la vista, un selector o un punto.
    async fn locate(&self, target: &str) -> Result<Spot> {
        let target = target.trim();
        if let Some((x, y)) = target.split_once(',').and_then(|(x, y)| Some((x.trim().parse().ok()?, y.trim().parse().ok()?))) {
            let screen = self.js("screen()").await?;
            let (w, h) = (screen["w"].as_f64().unwrap_or(0.0), screen["h"].as_f64().unwrap_or(0.0));
            let inside = (0.0..=w).contains(&x) && (0.0..=h).contains(&y);
            return if inside { Ok(Spot::Point(x, y)) } else { Err(format!("{x},{y} is outside the page area, which is {w}×{h}")) };
        }
        if let Some(css) = target.strip_prefix("css=") {
            let found = self.select(css).await?.ok_or_else(|| format!("Nothing matches the selector {css}"))?;
            return Ok(Spot::Element(found, css.into()));
        }
        if let Some(id) = target.strip_prefix('e').and_then(|n| n.parse().ok()) {
            return Ok(Spot::Element(self.element(id).await?, target.into()));
        }
        let wanted = target.strip_prefix("text=").unwrap_or(target);
        if wanted.is_empty() {
            return Err("The target is empty".into());
        }
        let page = self.outline().await?;
        let found = outline::matching(&page, wanted);
        let shown: Vec<&&Item> = found.iter().filter(|i| i.away.is_none()).collect();
        let one = match (&found[..], &shown[..]) {
            ([], _) => {
                // Quien escribe «#entrar» quiere un selector.
                let css = if wanted.contains(['#', '.', '[', '>']) { self.select(wanted).await.ok().flatten() } else { None };
                return css.map(|c| Spot::Element(c, wanted.into())).ok_or_else(|| {
                    format!("Nothing in the page is called \"{wanted}\". Use read to see what there is, or take a screenshot and give x,y.")
                });
            }
            ([only], _) => only,
            (_, [only]) => **only,
            _ => {
                let list: Vec<_> = found.iter().take(12).map(|i| format!("- {}{}", i.line(), if i.usable() { String::new() } else { format!(" [e{}]", i.id) })).collect();
                return Err(format!("{} elements match \"{wanted}\". Say which one by its ref:\n{}", found.len(), list.join("\n")));
            }
        };
        Ok(Spot::Element(self.element(one.id).await?, one.title()))
    }

    /// Lo que ocupa en la pantalla lo que se nombró, tras traerlo a la vista, y qué es.
    pub(super) async fn zone(&self, target: &str) -> Result<([f64; 4], String)> {
        match self.locate(target).await? {
            Spot::Point(x, y) => Ok(([x - 80.0, y - 80.0, 160.0, 160.0], at(x, y))),
            Spot::Element(object, name) => {
                let z = self.js_on(&object, "frame", &[self.filmed().into()], true).await?;
                match z["problem"].as_str() {
                    Some(problem) => Err(format!("{name} {problem}.")),
                    None => Ok((["x", "y", "w", "h"].map(|k| num(&z[k])), z["what"].as_str().unwrap_or_default().into())),
                }
            }
        }
    }

    /// Punto donde tocar, tras traerlo a la vista, y qué hay ahí.
    async fn point(&self, target: &str) -> Result<(f64, f64, String)> {
        match self.locate(target).await? {
            Spot::Point(x, y) => Ok((x, y, String::new())),
            Spot::Element(object, name) => {
                let at = self.js_on(&object, "aim", &[self.filmed().into()], true).await?;
                if let Some(problem) = at["problem"].as_str() {
                    return Err(format!("{name} {problem}."));
                }
                let what = if name.starts_with('e') || name.starts_with(['#', '.', '[']) { format!("{name} {}", at["what"].as_str().unwrap_or_default()) } else { name };
                Ok((at["x"].as_f64().unwrap_or(0.0), at["y"].as_f64().unwrap_or(0.0), what))
            }
        }
    }

    /// Dedos sobre la pantalla del teléfono. El navegador los quiere en píxeles de la ventana y, si la
    /// página está ampliada, de la página.
    pub async fn touch(&self, kind: &str, points: &[(f64, f64)]) -> Result<()> {
        self.film("touch", json!({"points": points}));
        let k = *self.agent.zoom.lock().unwrap() / *self.agent.pinched.lock().unwrap();
        let points: Vec<_> = points.iter().enumerate().map(|(id, (x, y))| json!({"x": x * k, "y": y * k, "id": id, "radiusX": 9, "radiusY": 9, "force": 1})).collect();
        self.unless_asked(self.page("Input.dispatchTouchEvent", json!({"type": kind, "touchPoints": points})).await)
    }

    /// Un gesto que abre un aviso de la página no llega a terminar, pero no ha fallado.
    fn unless_asked(&self, result: Result<Value>) -> Result<()> {
        match result {
            Err(e) if self.agent.blocked().is_none() => Err(e),
            _ => Ok(()),
        }
    }

    /// Mueve los dedos por un camino, a unos 60 pasos por segundo.
    async fn glide(&self, path: impl Fn(f64) -> Vec<(f64, f64)>, duration: u64) -> Result<()> {
        let lift = Lift(Some(self));
        self.touch("touchStart", &path(0.0)).await?;
        let start = Instant::now();
        loop {
            let t = (start.elapsed().as_secs_f64() * 1000.0 / duration as f64).min(1.0);
            // Arranca y frena suave, como una mano.
            let eased = t * t * (3.0 - 2.0 * t);
            self.touch("touchMove", &path(eased)).await?;
            if t >= 1.0 {
                break;
            }
            sleep(ms(12)).await;
        }
        // Si se soltara en movimiento, la página seguiría sola por inercia. No basta con esperar: el
        // navegador mide la velocidad entre movimientos, así que hacen falta dos casi quietos.
        for t in [0.999, 1.0] {
            sleep(ms(50)).await;
            self.touch("touchMove", &path(t)).await?;
        }
        lift.done().await
    }

    async fn key(&self, name: &str) -> Result<()> {
        let key = Key::parse(name)?;
        self.film("key", json!({}));
        self.unless_asked(self.page("Input.dispatchKeyEvent", key.event(true)).await)?;
        self.unless_asked(self.page("Input.dispatchKeyEvent", key.event(false)).await)
    }

    async fn letters(&self, text: &str) -> Result<()> {
        let count = text.chars().count();
        // Un texto largo se pega de una vez; al grabar se escribe, pero sin eternizarse.
        if count > 400 {
            return self.unless_asked(self.page("Input.insertText", json!({"text": text})).await);
        }
        let pace = if self.filmed() { (2600 / count.max(1) as u64).clamp(18, 65) } else { 0 };
        for c in text.chars() {
            if self.agent.blocked().is_some() {
                break;
            }
            match c {
                '\n' => self.key("Enter").await?,
                '\t' => self.key("Tab").await?,
                c => {
                    let key = c.to_string();
                    self.film("key", json!({}));
                    self.unless_asked(self.page("Input.dispatchKeyEvent", json!({"type": "keyDown", "text": key, "unmodifiedText": key, "key": key})).await)?;
                    self.unless_asked(self.page("Input.dispatchKeyEvent", json!({"type": "keyUp", "key": key})).await)?;
                }
            }
            if pace > 0 {
                sleep(ms(pace)).await;
            }
        }
        Ok(())
    }

    /// Espera a que termine lo que empezó la última acción: cargas, llamadas y animaciones.
    pub(super) async fn settle(&self) {
        let start = Instant::now();
        sleep(ms(70)).await;
        loop {
            let limit = if *self.agent.loading.borrow() { 12_000 } else { 2_600 };
            if self.agent.blocked().is_some() || start.elapsed() > ms(limit) {
                return;
            }
            if self.agent.quiet() && !matches!(timeout(ms(400), self.js("moving()")).await, Ok(Ok(Value::Bool(true)))) {
                return;
            }
            sleep(ms(45)).await;
        }
    }

    /// Espera a que se abra la página pedida, o a que quede claro que no lo hará.
    pub(super) async fn arrive(&self) {
        let start = Instant::now();
        let mut moved: Option<Instant> = None;
        loop {
            sleep(ms(40)).await;
            if moved.is_none() && self.agent.seen.lock().unwrap().moves > 0 {
                moved = Some(Instant::now());
            }
            let loading = *self.agent.loading.borrow();
            let done = match moved {
                Some(at) => !loading || at.elapsed() > ms(10_000),
                // Una descarga o una respuesta vacía no cambian de página.
                None => !loading && start.elapsed() > ms(3_000) && self.agent.quiet(),
            };
            if done || self.agent.blocked().is_some() || start.elapsed() > ms(30_000) {
                return;
            }
        }
    }

    /// Hace algo en la página, espera a que se calme y cuenta qué cambió.
    async fn act<F>(self: &Arc<Self>, tool: &str, doing: &str, picture: bool, work: F) -> Result<Reply>
    where
        F: Future<Output = Result<String>>,
    {
        let _turn = self.agent.turn.lock().await;
        let _busy = self.busy(doing);
        self.open_page().await?;
        let before = self.record().address;
        *self.agent.seen.lock().unwrap() = Default::default();
        // Sin esto, un campo de archivos abriría un diálogo de Windows en la cara del usuario.
        self.page("Page.setInterceptFileChooserDialog", json!({"enabled": true})).await?;
        let _native = NativeChooser(self.clone());
        *self.agent.pinched.lock().unwrap() = num(&self.js("screen()").await?["scale"]).max(0.1);
        let scene = self.scene(tool);
        let said = work.await?;
        self.settle().await;
        drop(scene);
        self.tell(said, &before, picture).await
    }

    /// Lo que pasó desde que empezó la acción.
    pub(super) async fn tell(self: &Arc<Self>, said: String, before: &str, picture: bool) -> Result<Reply> {
        let question = self.agent.question.borrow().clone();
        let mut out = vec![said];
        let now = self.record().address;
        let screen = if super::blocks(&question) { json!({}) } else { self.js("screen()").await.unwrap_or_default() };
        let (pages, failed, chooser, calls, errors) = {
            let seen = self.agent.seen.lock().unwrap();
            let calls: Vec<Traffic> = seen.traffic.values().filter(|t| t.matters()).cloned().collect();
            (seen.pages, seen.failed.clone(), seen.chooser, calls, seen.errors.clone())
        };
        if let Some((url, why)) = failed {
            out.push(format!("The page {url} could not be opened: {why}"));
        } else if now != before || pages > 0 {
            let title = screen["title"].as_str().filter(|t| !t.is_empty()).map(|t| format!(" \"{t}\"")).unwrap_or_default();
            out.push(format!("Now at {now}{title}{}", if now == before { " (loaded again)" } else { "" }));
        }
        if *self.agent.loading.borrow() {
            out.push("The page is still loading.".into());
        }
        if !calls.is_empty() {
            let more = calls.len().saturating_sub(10);
            let list: Vec<_> = calls.iter().take(10).map(|c| format!("  {}", c.line(&now))).collect();
            out.push(format!("Requests:\n{}{}", list.join("\n"), if more > 0 { format!("\n  … and {more} more (see network)") } else { String::new() }));
        }
        if !errors.is_empty() {
            let list: Vec<_> = errors.iter().take(5).map(|e| format!("  {}", outline::shorten(e, 300))).collect();
            out.push(format!("Console errors:\n{}", list.join("\n")));
        }
        if chooser.is_some() {
            out.push("The page asked to choose files. Call upload with this same target and the file paths.".into());
        }
        if !question.is_null() {
            out.push(wording(&question));
        }
        let mut reply = Reply::from(out.join("\n"));
        if picture {
            match self.picture().await {
                Ok(image) => reply.images.push(image),
                Err(e) => reply.text += &format!("\n(No screenshot: {e})"),
            }
        }
        Ok(reply)
    }

    /// La página tal como se ve, a un píxel por píxel CSS: sus coordenadas sirven para tocar.
    async fn picture(&self) -> Result<(&'static str, String)> {
        let s = self.js("screen()").await?;
        Ok(("image/png", self.shoot(&s, Area::visible(&s), 1.0, false).await?))
    }

    /// Fotografía una zona del documento con `k` píxeles por cada píxel CSS de la pantalla. `beyond`
    /// alcanza lo que no está a la vista, pero la página nota que cambia de tamaño por un momento.
    async fn shoot(&self, screen: &Value, a: Area, k: f64, beyond: bool) -> Result<String> {
        let scale = k * num(&screen["scale"]) / num(&screen["ratio"]).max(0.1);
        let clip = json!({"x": a.x, "y": a.y, "width": a.w, "height": a.h, "scale": scale});
        let _blind = self.blind();
        let shot = self.page_for(20, "Page.captureScreenshot", json!({"format": "png", "clip": clip, "captureBeyondViewport": beyond})).await?;
        Ok(shot["data"].as_str().unwrap_or_default().into())
    }
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

/// Zona del documento, en píxeles CSS.
#[derive(Clone, Copy, Debug)]
struct Area {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl Area {
    fn visible(s: &Value) -> Self {
        let scale = num(&s["scale"]).max(0.01);
        Self { x: num(&s["x"]), y: num(&s["y"]), w: num(&s["w"]) / scale, h: num(&s["h"]) / scale }
    }

    /// Un poco más de aire alrededor, sin salirse de `limit`.
    fn within(self, margin: f64, limit: Area) -> Self {
        let (x, y) = ((self.x - margin).max(limit.x), (self.y - margin).max(limit.y));
        let (right, bottom) = ((self.x + self.w + margin).min(limit.x + limit.w), (self.y + self.h + margin).min(limit.y + limit.h));
        Self { x, y, w: (right - x).max(1.0), h: (bottom - y).max(1.0) }
    }
}

/// Levanta los dedos aunque el gesto se abandone a medias.
struct Lift<'a>(Option<&'a Phone>);

impl Lift<'_> {
    async fn done(self) -> Result<()> {
        self.end("touchEnd").await
    }

    async fn cancel(self) -> Result<()> {
        self.end("touchCancel").await
    }

    async fn end(mut self, kind: &str) -> Result<()> {
        match self.0.take() {
            Some(phone) => phone.touch(kind, &[]).await,
            None => Ok(()),
        }
    }
}

impl Drop for Lift<'_> {
    fn drop(&mut self) {
        if let Some(site) = self.0.and_then(|p| p.site().ok()) {
            tauri::async_runtime::spawn(async move { cdp::call(&site, "Input.dispatchTouchEvent", json!({"type": "touchCancel", "touchPoints": []})).await });
        }
    }
}

/// Devuelve al usuario el diálogo de archivos de Windows.
struct NativeChooser(Arc<Phone>);

impl Drop for NativeChooser {
    fn drop(&mut self) {
        if let Ok(site) = self.0.site() {
            tauri::async_runtime::spawn(async move { cdp::call(&site, "Page.setInterceptFileChooserDialog", json!({"enabled": false})).await });
        }
    }
}

/// Una tecla, con sus modificadores.
struct Key {
    key: String,
    code: String,
    number: u32,
    text: Option<&'static str>,
    modifiers: u8,
}

impl Key {
    fn parse(name: &str) -> Result<Self> {
        let mut modifiers = 0;
        let mut parts: Vec<&str> = name.split('+').map(str::trim).collect();
        // «Control++» y «+» se refieren a la tecla +.
        if name.ends_with('+') {
            parts = name[..name.len() - 1].trim_end_matches('+').split('+').filter(|p| !p.is_empty()).chain(["+"]).collect();
        }
        let last = parts.pop().unwrap_or_default();
        for m in parts {
            modifiers |= match m.to_lowercase().as_str() {
                "alt" => 1,
                "control" | "ctrl" => 2,
                "meta" | "cmd" => 4,
                "shift" => 8,
                _ => return Err(format!("Unknown modifier: {m}. Use Control, Shift, Alt or Meta.")),
            };
        }
        let named: &[(&str, u32, Option<&str>)] = &[
            ("Enter", 13, Some("\r")), ("Tab", 9, None), ("Escape", 27, None), ("Backspace", 8, None), ("Delete", 46, None),
            ("ArrowLeft", 37, None), ("ArrowUp", 38, None), ("ArrowRight", 39, None), ("ArrowDown", 40, None),
            ("Home", 36, None), ("End", 35, None), ("PageUp", 33, None), ("PageDown", 34, None), ("Space", 32, Some(" ")),
        ];
        let alias = match last.to_lowercase().as_str() {
            "esc" => "Escape", "return" => "Enter", "del" => "Delete", "up" => "ArrowUp", "down" => "ArrowDown", "left" => "ArrowLeft", "right" => "ArrowRight",
            _ => last,
        };
        if let Some((key, number, text)) = named.iter().find(|n| n.0.eq_ignore_ascii_case(alias)) {
            let shown = if *key == "Space" { " " } else { key };
            return Ok(Self { key: shown.into(), code: key.to_string(), number: *number, text: text.filter(|_| modifiers & !8 == 0), modifiers });
        }
        if let Some(n) = alias.strip_prefix(['F', 'f']).and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=12).contains(n)) {
            return Ok(Self { key: format!("F{n}"), code: format!("F{n}"), number: 111 + n, text: None, modifiers });
        }
        let mut one = alias.chars();
        let (Some(c), None) = (one.next(), one.next()) else {
            return Err(format!("Unknown key: {last}. Use names like Enter, Escape, Backspace, ArrowDown, Control+A."));
        };
        let up = c.to_ascii_uppercase();
        let code = if up.is_ascii_alphabetic() { format!("Key{up}") } else if c.is_ascii_digit() { format!("Digit{c}") } else { String::new() };
        Ok(Self { key: c.to_string(), code, number: if up.is_ascii_alphanumeric() { up as u32 } else { 0 }, text: None, modifiers })
    }

    fn event(&self, down: bool) -> Value {
        let letter = self.key.chars().count() == 1 && self.modifiers & !8 == 0;
        let text = self.text.map(str::to_string).or_else(|| letter.then(|| self.key.clone())).filter(|_| down);
        let mut e = json!({"type": if !down { "keyUp" } else if text.is_some() { "keyDown" } else { "rawKeyDown" },
                           "key": self.key, "code": self.code, "windowsVirtualKeyCode": self.number, "modifiers": self.modifiers});
        if let Some(text) = text {
            e["unmodifiedText"] = text.clone().into();
            e["text"] = text.into();
        }
        // Los atajos de edición los resuelve el sistema, no la página: hay que pedirlos aparte.
        let command = match (self.modifiers, self.number) {
            (2, 65) => "selectAll",
            (2, 67) => "copy",
            (2, 86) => "paste",
            (2, 88) => "cut",
            (2, 90) => "undo",
            (2, 89) => "redo",
            _ => return e,
        };
        if down {
            e["commands"] = json!([command]);
        }
        e
    }
}

// --- Navegar -----------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Navigate {
    phone: Option<String>,
    url: Option<String>,
    action: Option<String>,
    #[serde(default)]
    screenshot: bool,
}

pub async fn navigate(call: &Call, a: Navigate) -> Result<Reply> {
    let way = match (a.url, a.action.as_deref()) {
        (Some(url), None) => Way::To(url),
        (None, Some("back")) => Way::Step(-1),
        (None, Some("forward")) => Way::Step(1),
        (None, Some("reload")) => Way::Again(false),
        (None, Some("hard_reload")) => Way::Again(true),
        (None, Some(other)) => return Err(format!("Unknown action: {other}. Use back, forward, reload or hard_reload.")),
        _ => return Err("Give either url or action.".into()),
    };
    travel(&call.phone(&a.phone).await?, way, a.screenshot).await
}

enum Way {
    To(String),
    Step(i64),
    /// Recarga; con `true`, sin usar la caché.
    Again(bool),
}

/// Vuelve a cargar la página sin caché y cuenta cómo quedó.
pub async fn again(phone: &Arc<Phone>) -> Result<Reply> {
    travel(phone, Way::Again(true), false).await
}

/// Abre una dirección. Sin ella, espera a la que el teléfono ya esté abriendo.
pub async fn load(phone: &Arc<Phone>, url: Option<String>, screenshot: bool) -> Result<Reply> {
    if let Some(url) = url {
        return travel(phone, Way::To(url), screenshot).await;
    }
    let _turn = phone.agent.turn.lock().await;
    let start = Instant::now();
    // Un teléfono recién abierto tarda un poco en pedir su última página.
    while phone.agent.seen.lock().unwrap().pages == 0 && start.elapsed() < ms(4_000) && phone.ui("mwat.state().loaded").await? != true {
        sleep(ms(60)).await;
    }
    phone.settle().await;
    let failed = phone.agent.seen.lock().unwrap().failed.clone();
    if let Some((url, why)) = failed {
        return Err(format!("{url} could not be opened: {why}"));
    }
    let title = phone.js("screen()").await.unwrap_or_default()["title"].as_str().unwrap_or_default().to_string();
    let address = phone.record().address;
    phone.tell(format!("At {address} \"{title}\"."), &address, screenshot).await
}

async fn travel(phone: &Arc<Phone>, way: Way, screenshot: bool) -> Result<Reply> {
    let _turn = phone.agent.turn.lock().await;
    let _busy = phone.busy(match way {
        Way::To(_) => "Abre una dirección",
        Way::Step(n) if n < 0 => "Vuelve atrás",
        Way::Step(_) => "Va adelante",
        Way::Again(_) => "Recarga la página",
    });
    let scene = phone.scene("navigate");
    phone.dismiss_dialog();
    let before = phone.record().address;
    *phone.agent.seen.lock().unwrap() = Default::default();
    let said = match way {
        Way::To(url) => {
            phone.ui(&format!("mwat.go({})", json!(url))).await?;
            "Opened the address."
        }
        Way::Step(delta) => {
            let (done, name) = if delta < 0 { ("Went back.", "back") } else { ("Went forward.", "forward") };
            if !commands::step(phone, delta).await? {
                return Err(format!("There is no page to go {name} to."));
            }
            done
        }
        Way::Again(hard) => {
            if before.is_empty() {
                return Err("No page is open in this phone. Give a url.".into());
            }
            commands::refresh(phone, hard).await?;
            "Reloaded."
        }
    };
    phone.arrive().await;
    let failed = phone.agent.seen.lock().unwrap().failed.clone();
    if let Some((url, why)) = failed {
        return Err(format!("{url} could not be opened: {why}"));
    }
    phone.settle().await;
    drop(scene);
    phone.tell(said.into(), &before, screenshot).await
}

// --- Mirar -------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Read {
    phone: Option<String>,
    find: Option<String>,
    limit: Option<usize>,
}

pub async fn read(call: &Call, a: Read) -> Result<Reply> {
    let phone = call.phone(&a.phone).await?;
    let _busy = phone.busy("Lee la página");
    phone.open_page().await?;
    let page = phone.outline().await?;
    let (screen, scroll) = (phone.js("screen()").await?, phone.js("position()").await?);
    let mut lines = match a.find.as_deref().map(outline::fold).filter(|f| !f.is_empty()) {
        None => outline::lines(&page),
        Some(wanted) => {
            let mut found = vec![];
            for b in &page {
                b.each(&mut vec![], &mut |item, path| {
                    if outline::fold(&item.line()).contains(&wanted) {
                        let around: Vec<_> = path.iter().filter(|p| !p.name.is_empty()).map(|p| format!("{} \"{}\"", p.role, outline::shorten(&p.name, 40))).collect();
                        found.push(format!("- {}{}", item.line(), if around.is_empty() { String::new() } else { format!("  (in {})", around.join(" > ")) }));
                    }
                });
            }
            if found.is_empty() {
                return Ok(format!("Nothing in the page contains \"{}\".", a.find.unwrap_or_default()).into());
            }
            found
        }
    };
    let limit = a.limit.unwrap_or(16_000);
    let mut size = 0;
    let fits = lines.iter().take_while(|l| { size += l.len() + 1; size <= limit }).count();
    let left = lines.len() - fits;
    lines.truncate(fits);
    if left > 0 {
        lines.push(format!("… {left} more lines. Use find to look for something, or raise limit."));
    }
    let n = |v: &Value| v.as_f64().unwrap_or(0.0);
    let place = if n(&scroll["max"]) > 0.0 { format!(", scrolled {} of {} px", scroll["at"], scroll["max"]) } else { String::new() };
    let zoomed = if n(&screen["scale"]) > 1.01 { format!(", pinch-zoomed ×{:.1}", n(&screen["scale"])) } else { String::new() };
    let asking = phone.agent.question.borrow().clone();
    let asking = if asking.is_null() { String::new() } else { format!("\n{}", wording(&asking)) };
    Ok(format!(
        "\"{}\" {}\nVisible area {}×{} px{place}{zoomed}. Arrows mark what is out of view.{asking}\n\n{}",
        screen["title"].as_str().unwrap_or_default(), screen["url"].as_str().unwrap_or_default(), screen["w"], screen["h"], lines.join("\n")
    ).into())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Screenshot {
    phone: Option<String>,
    target: Option<String>,
    area: Option<String>,
    #[serde(default)]
    full_page: bool,
    #[serde(default)]
    frame: bool,
    save: Option<String>,
    #[serde(default)]
    overwrite: bool,
}

/// Alto de cada trozo de una página larga, y cuántos se entregan: una sola imagen se vería diminuta.
const SLICE: f64 = 1400.0;
const SLICES: usize = 8;

pub async fn screenshot(call: &Call, a: Screenshot) -> Result<Reply> {
    if [a.target.is_some(), a.area.is_some(), a.full_page, a.frame].iter().filter(|o| **o).count() > 1 {
        return Err("Use only one of target, area, full_page and frame.".into());
    }
    let phone = call.phone(&a.phone).await?;
    let name = format!("{}-{}.png", phone.ui("mwat.state().device.id").await?.as_str().unwrap_or("phone"), phone.ui("mwat.stamp()").await?.as_str().unwrap_or_default());
    let file = a.save.as_ref().map(|path| call.output(path, &name, a.overwrite)).transpose()?;
    let _busy = phone.busy("Captura la pantalla");
    phone.open_page().await?;
    let mut reply = Reply::default();
    let mut push = |data: String| reply.images.push(("image/png", data));
    let mut said = vec![];
    // Lo que se guarda va a resolución completa; lo que ve la IA, al tamaño que le sirve.
    let best: String;
    if a.frame {
        let both = phone.ui("mwat.portrait()").await?;
        push(both["small"].as_str().unwrap_or_default().into());
        best = both["full"].as_str().unwrap_or_default().into();
    } else if a.full_page {
        phone.js("eager()").await?;
        let s = phone.js("screen()").await?;
        let page = Area { x: 0.0, y: 0.0, w: num(&s["w"]) / num(&s["scale"]).max(0.01), h: num(&s["tall"]) };
        let count = ((page.h / SLICE).ceil() as usize).clamp(1, SLICES);
        let seen = Area { h: page.h.min(SLICE * count as f64), ..page };
        let whole = phone.shoot(&s, seen, 1.0 / num(&s["scale"]).max(0.01), true).await?;
        slices(&whole, SLICE as usize)?.into_iter().for_each(&mut push);
        said.push(format!("The whole page: {}×{} px{}.", page.w, page.h, if count > 1 { format!(", from top to bottom in {count} images") } else { String::new() }));
        if seen.h < page.h {
            said.push(format!("Only the first {} px are shown: scroll down for the rest.", seen.h));
        }
        // El navegador no fotografía más de 16.384 píxeles de alto.
        let k = num(&s["ratio"]).min(16_000.0 / page.h);
        best = if file.is_some() { phone.shoot(&s, page, k / num(&s["scale"]).max(0.01), true).await? } else { String::new() };
    } else {
        let mut zone = None;
        if let Some(target) = &a.target {
            zone = match phone.locate(target).await? {
                Spot::Point(x, y) => {
                    let s = phone.js("screen()").await?;
                    let (v, scale) = (Area::visible(&s), num(&s["scale"]).max(0.01));
                    let size = 160.0 / scale;
                    Some((Area { x: v.x + x / scale - size / 2.0, y: v.y + y / scale - size / 2.0, w: size, h: size }, at(x, y)))
                }
                Spot::Element(object, name) => {
                    let z = phone.js_on(&object, "zone", &[], true).await?;
                    if let Some(problem) = z["problem"].as_str() {
                        return Err(format!("{name} {problem}."));
                    }
                    Some((Area { x: num(&z["x"]), y: num(&z["y"]), w: num(&z["w"]), h: num(&z["h"]) }.within(10.0, Area { x: 0.0, y: 0.0, w: 1e6, h: 1e6 }), z["what"].as_str().unwrap_or_default().into()))
                }
            };
        }
        let s = phone.js("screen()").await?;
        let view = Area::visible(&s);
        if let Some(area) = &a.area {
            let n: Vec<f64> = area.split(',').filter_map(|n| n.trim().parse().ok()).collect();
            let [x, y, w, h] = n[..] else { return Err("area must be x,y,width,height in screenshot pixels, such as 0,300,402,120.".into()) };
            let scale = num(&s["scale"]).max(0.01);
            if w < 1.0 || h < 1.0 || x >= num(&s["w"]) || y >= num(&s["h"]) || x + w <= 0.0 || y + h <= 0.0 {
                return Err(format!("That area is outside the screen, which is {}×{}.", s["w"], s["h"]));
            }
            zone = Some((Area { x: view.x + x / scale, y: view.y + y / scale, w: w / scale, h: h / scale }.within(0.0, view), "the area".into()));
        }
        match zone {
            None => {
                push(phone.shoot(&s, view, 1.0, false).await?);
                best = if file.is_some() { phone.shoot(&s, view, num(&s["ratio"]), false).await? } else { String::new() };
            }
            Some((z, what)) => {
                // Lo que cabe en la pantalla se fotografía sin que la página lo note.
                let beyond = z.h > view.h + 1.0 || z.w > view.w + 1.0;
                let z = z.within(0.0, if beyond { Area { x: 0.0, y: 0.0, w: num(&s["wide"]), h: num(&s["tall"]) } } else { view });
                let scale = num(&s["scale"]).max(0.01);
                let k = (1100.0 / (z.w * scale)).min(1100.0 / (z.h * scale)).clamp(0.2, 4.0);
                push(phone.shoot(&s, z, k, beyond).await?);
                best = if file.is_some() { phone.shoot(&s, z, k.max(num(&s["ratio"])), beyond).await? } else { String::new() };
                said.push(format!("{what}, enlarged ×{k:.1}. Positions in this image are not valid for x,y targets."));
            }
        }
    }
    if let Some(file) = file {
        let bytes = base64::engine::general_purpose::STANDARD.decode(best).map_err(|e| e.to_string())?;
        std::fs::write(&file, bytes).map_err(|e| format!("The image can't be saved in {}: {e}", file.display()))?;
        said.push(format!("Saved to {}", file.display()));
    }
    reply.text = said.join("\n");
    Ok(reply)
}

/// Parte una imagen alta en trozos.
fn slices(data: &str, tall: usize) -> Result<Vec<String>> {
    let engine = base64::engine::general_purpose::STANDARD;
    let bytes = engine.decode(data).map_err(|e| e.to_string())?;
    let mut reader = png::Decoder::new(std::io::Cursor::new(&bytes)).read_info().map_err(|e| e.to_string())?;
    if reader.info().height as usize <= tall {
        return Ok(vec![data.into()]);
    }
    let mut pixels = vec![0; reader.output_buffer_size().ok_or("The image is too large")?];
    let info = reader.next_frame(&mut pixels).map_err(|e| e.to_string())?;
    let cut = |rows: &[u8]| -> std::result::Result<String, png::EncodingError> {
        let mut out = vec![];
        let mut encoder = png::Encoder::new(&mut out, info.width, (rows.len() / info.line_size) as u32);
        encoder.set_color(info.color_type);
        encoder.set_depth(info.bit_depth);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(rows)?;
        writer.finish()?;
        Ok(engine.encode(out))
    };
    pixels[..info.buffer_size()].chunks(info.line_size * tall).map(|rows| cut(rows).map_err(|e| e.to_string())).collect()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wait {
    phone: Option<String>,
    text: Option<String>,
    gone: Option<String>,
    url: Option<String>,
    seconds: Option<f64>,
    timeout: Option<f64>,
}

pub async fn wait(call: &Call, a: Wait) -> Result<Reply> {
    let phone = call.phone(&a.phone).await?;
    let _busy = phone.busy("Espera");
    let still = a.text.is_none() && a.gone.is_none() && a.url.is_none();
    let _scene = phone.scene(if still { "hold" } else { "wait" });
    let start = Instant::now();
    if let Some(s) = a.seconds {
        sleep(Duration::from_secs_f64(s.clamp(0.0, 120.0))).await;
    }
    let most = Duration::from_secs_f64(a.timeout.unwrap_or(10.0).clamp(0.1, 120.0));
    let (text, gone) = (a.text.as_deref().map(outline::fold), a.gone.as_deref().map(outline::fold));
    let since = Instant::now();
    loop {
        if let Some(q) = phone.agent.blocked() {
            return Ok(wording(&q).into());
        }
        let mut missing = vec![];
        if text.is_some() || gone.is_some() {
            // Mientras cambia de página no hay nada que leer.
            let page: Vec<String> = phone.outline().await.map(|p| outline::lines(&p)).unwrap_or_default().iter().map(|l| outline::fold(l)).collect();
            let has = |t: &String| page.iter().any(|l| l.contains(t));
            if text.as_ref().is_some_and(|t| !has(t)) {
                missing.push(format!("\"{}\" has not appeared", a.text.as_deref().unwrap_or_default()));
            }
            if gone.as_ref().is_some_and(|t| has(t) || page.is_empty()) {
                missing.push(format!("\"{}\" is still there", a.gone.as_deref().unwrap_or_default()));
            }
        }
        let address = phone.record().address;
        if a.url.as_ref().is_some_and(|u| !address.contains(u.as_str())) {
            missing.push(format!("the address is still {address}"));
        }
        if missing.is_empty() {
            return Ok(format!("Ready after {:.1} s.", start.elapsed().as_secs_f64()).into());
        }
        if since.elapsed() > most {
            return Err(format!("After {:.0} s, {}.", most.as_secs_f64(), missing.join(" and ")));
        }
        sleep(ms(150)).await;
    }
}

// --- Tocar -------------------------------------------------------------------

fn named(target: &str) -> String {
    // Una referencia no le dice nada al usuario.
    let plain = target.trim_start_matches("text=");
    let code = plain.starts_with("css=") || plain.starts_with('e') && plain[1..].parse::<u64>().is_ok() || plain.contains(',') && plain.chars().all(|c| c.is_ascii_digit() || " ,.".contains(c));
    if code { String::new() } else { format!(" «{}»", outline::shorten(plain, 32)) }
}

fn at(x: f64, y: f64) -> String {
    format!("{x:.0},{y:.0}")
}

/// Cuándo un toque pasa a ser una pulsación larga, en milisegundos.
const LONG: u64 = 500;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tap {
    phone: Option<String>,
    target: String,
    #[serde(default)]
    double: bool,
    hold_ms: Option<u64>,
    #[serde(default)]
    screenshot: bool,
}

pub async fn tap(call: &Call, a: Tap) -> Result<Reply> {
    let phone = call.phone(&a.phone).await?;
    let doing = format!("Toca{}", named(&a.target));
    let work = async {
        let (x, y, what) = phone.point(&a.target).await?;
        for i in 0..if a.double { 2 } else { 1 } {
            if i > 0 {
                sleep(ms(80)).await;
            }
            let lift = Lift(Some(&phone));
            phone.touch("touchStart", &[(x, y)]).await?;
            let hold = a.hold_ms.unwrap_or(if phone.filmed() { 90 } else { 20 }).min(10_000);
            sleep(ms(hold.min(LONG))).await;
            if hold >= LONG {
                let android = phone.user_agent.lock().unwrap()["userAgentMetadata"].is_object();
                // Un aviso abierto por la propia pulsación deja la página detenida, y no es un fallo.
                let _ = phone.js(&format!("hold({x}, {y}, {android})")).await;
                sleep(ms(hold - LONG)).await;
            }
            lift.done().await?;
        }
        let how = if a.double { "Double-tapped" } else if a.hold_ms.is_some() { "Long-pressed" } else { "Tapped" };
        Ok(format!("{how} {what}{}{}.", if what.is_empty() { "" } else { " at " }, at(x, y)))
    };
    phone.act("tap", &doing, a.screenshot, work).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Write {
    phone: Option<String>,
    text: String,
    into: Option<String>,
    #[serde(default)]
    append: bool,
    #[serde(default)]
    submit: bool,
    #[serde(default)]
    screenshot: bool,
}

pub async fn write(call: &Call, a: Write) -> Result<Reply> {
    let phone = call.phone(&a.phone).await?;
    let doing = format!("Escribe{}", a.into.as_deref().map(|t| named(t).replacen(' ', " en ", 1)).unwrap_or_default());
    let work = async {
        let mut said = format!("Typed {} characters", a.text.chars().count());
        if let Some(into) = &a.into {
            let object = match phone.locate(into).await? {
                Spot::Element(object, _) => object,
                Spot::Point(x, y) => {
                    phone.touch("touchStart", &[(x, y)]).await?;
                    phone.touch("touchEnd", &[]).await?;
                    phone.settle().await;
                    let active = phone.page("Runtime.evaluate", json!({"expression": "(function find(r) { const a = r.activeElement; return a?.shadowRoot ? find(a.shadowRoot) : a; })(document)"})).await?;
                    active["result"]["objectId"].as_str().ok_or("There is no text field there")?.into()
                }
            };
            let aimed = phone.js_on(&object, "aim", &[phone.filmed().into()], true).await?;
            let state = phone.js_on(&object, "fill", &[a.text.clone().into(), a.append.into()], true).await?;
            if let Some(problem) = state["problem"].as_str() {
                return Err(format!("Nothing was typed: {problem}."));
            }
            if let Some(done) = state["done"].as_str() {
                return Ok(format!("{done}."));
            }
            // Tocarlo, y no solo enfocarlo, deja que la página reaccione como en un teléfono.
            if let (Some(x), Some(y)) = (aimed["x"].as_f64(), aimed["y"].as_f64()) {
                phone.touch("touchStart", &[(x, y)]).await?;
                sleep(ms(if phone.filmed() { 80 } else { 10 })).await;
                phone.touch("touchEnd", &[]).await?;
                sleep(ms(if phone.filmed() { 250 } else { 60 })).await;
                let ready = phone.js_on(&object, "fill", &[a.text.clone().into(), a.append.into()], true).await?;
                if ready["full"] == true && a.text.is_empty() {
                    phone.key("Backspace").await?;
                }
            }
            said += &format!(" in {}", state["what"].as_str().unwrap_or_default());
        }
        phone.letters(&a.text).await?;
        if a.submit {
            sleep(ms(if phone.filmed() { 250 } else { 0 })).await;
            phone.key("Enter").await?;
            said += " and pressed Enter";
        }
        Ok(format!("{said}."))
    };
    phone.act("type", &doing, a.screenshot, work).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Press {
    phone: Option<String>,
    key: String,
    times: Option<u32>,
    #[serde(default)]
    screenshot: bool,
}

pub async fn press(call: &Call, a: Press) -> Result<Reply> {
    let phone = call.phone(&a.phone).await?;
    let times = a.times.unwrap_or(1).clamp(1, 100);
    let work = async {
        for _ in 0..times {
            phone.key(&a.key).await?;
        }
        Ok(format!("Pressed {}{}.", a.key, if times > 1 { format!(" {times} times") } else { String::new() }))
    };
    phone.act("press", &format!("Pulsa {}", a.key), a.screenshot, work).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scroll {
    phone: Option<String>,
    to: Option<String>,
    direction: Option<String>,
    amount: Option<f64>,
    inside: Option<String>,
    #[serde(default)]
    screenshot: bool,
}

pub async fn scroll(call: &Call, a: Scroll) -> Result<Reply> {
    let phone = call.phone(&a.phone).await?;
    let work = async {
        let smooth = phone.filmed();
        let shown = |p: &Value| format!("Now at {} of {} px.", p["at"], p["max"]);
        if let Some(to) = a.to.as_deref() {
            if let "top" | "bottom" = to {
                let p = phone.js(&format!("reveal({}, {smooth})", json!(to))).await?;
                return Ok(format!("Scrolled to the {to}. {}", shown(&p)));
            }
            let Spot::Element(object, name) = phone.locate(to).await? else { return Err("Give an element, top or bottom; to move by pixels use direction and amount.".into()) };
            let p = phone.js_on(&object, "reveal", &[Value::Null, smooth.into()], true).await?;
            return Ok(format!("Scrolled to {name}. {}", shown(&p)));
        }
        let screen = phone.js("screen()").await?;
        let (w, h) = (screen["w"].as_f64().unwrap_or(1.0), screen["h"].as_f64().unwrap_or(1.0));
        let (dx, dy) = match a.direction.as_deref().unwrap_or("down") {
            "down" => (0.0, -1.0),
            "up" => (0.0, 1.0),
            "right" => (-1.0, 0.0),
            "left" => (1.0, 0.0),
            other => return Err(format!("Unknown direction: {other}. Use down, up, left or right.")),
        };
        let span = if dx == 0.0 { h } else { w };
        let mut left = a.amount.unwrap_or(span * 0.75).abs().min(60_000.0);
        // Zona interna que se pidió desplazar, o la página.
        let inside = match &a.inside {
            None => None,
            Some(t) => Some(match phone.locate(t).await? {
                Spot::Element(object, _) => {
                    phone.js_on(&object, "aim", &[smooth.into()], true).await?;
                    object
                }
                Spot::Point(x, y) => phone.js_ref(&format!("mover({x}, {y})")).await?,
            }),
        };
        let grip = async || match &inside {
            Some(object) => phone.js_on(object, "grip", &[dx.into(), dy.into()], true).await,
            None => phone.js(&format!("grip({dx}, {dy})")).await,
        };
        let first = grip().await?;
        if first.is_null() {
            return Err("That area is not visible, so it can't be swiped.".into());
        }
        let mover = phone.js_ref(&format!("mover({}, {})", first["x"], first["y"])).await?;
        let before = phone.js_on(&mover, "rest", &[], true).await?;
        while left > 1.0 {
            let from = grip().await?;
            let (x, y) = (num(&from["x"]), num(&from["y"]));
            // El dedo se mueve unos píxeles antes de que la página lo tome por un arrastre.
            let step = left.min(span * 0.62).min(num(&from["room"]) - 15.0).max(20.0);
            let reach = step + 15.0;
            let pace = if smooth { 1.5 } else { 0.35 };
            phone.glide(|t| vec![(x + dx * reach * t, y + dy * reach * t)], (reach * pace) as u64 + 60).await?;
            left -= step;
            if phone.agent.blocked().is_some() {
                return Ok("Scrolled.".into());
            }
        }
        let after = phone.js_on(&mover, "rest", &[], true).await?;
        let key = if dx == 0.0 { "at" } else { "x" };
        let moved = after[key].as_f64().unwrap_or(0.0) - before[key].as_f64().unwrap_or(0.0);
        if moved == 0.0 {
            return Ok(format!("Swiped, but nothing scrolled: it may already be at the end, or the page may have used the gesture for something else. {}", shown(&after)));
        }
        Ok(format!("Scrolled {:.0} px. {}", moved.abs(), if dx == 0.0 { shown(&after) } else { format!("Now at {} of {} px sideways.", after["x"], after["maxX"]) }))
    };
    phone.act("scroll", "Se desplaza", a.screenshot, work).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drag {
    phone: Option<String>,
    from: String,
    to: String,
    hold_ms: Option<u64>,
    duration_ms: Option<u64>,
    #[serde(default)]
    screenshot: bool,
}

pub async fn drag(call: &Call, a: Drag) -> Result<Reply> {
    let phone = call.phone(&a.phone).await?;
    let work = async {
        let (x, y, what) = phone.point(&a.from).await?;
        // El destino no se trae a la vista: movería el origen.
        let (tx, ty) = match phone.locate(&a.to).await? {
            Spot::Point(x, y) => (x, y),
            Spot::Element(object, name) => {
                let at = phone.js_on(&object, "aim", &[], true).await?;
                match (at["x"].as_f64(), at["y"].as_f64()) {
                    (Some(x), Some(y)) => (x, y),
                    _ => return Err(format!("{name} {}.", at["problem"].as_str().unwrap_or("can't be reached"))),
                }
            }
        };
        if let Some(hold) = a.hold_ms {
            phone.touch("touchStart", &[(x, y)]).await?;
            sleep(ms(hold.min(5_000))).await;
        }
        let far = (tx - x).hypot(ty - y);
        let duration = a.duration_ms.unwrap_or((far * if phone.filmed() { 2.4 } else { 1.0 }) as u64 + 150).clamp(30, 10_000);
        phone.glide(|t| vec![(x + (tx - x) * t, y + (ty - y) * t)], duration).await?;
        Ok(format!("Dragged {what}{}from {} to {}.", if what.is_empty() { "" } else { " " }, at(x, y), at(tx, ty)))
    };
    phone.act("drag", &format!("Arrastra{}", named(&a.from)), a.screenshot, work).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pinch {
    phone: Option<String>,
    scale: f64,
    at: Option<String>,
    #[serde(default)]
    screenshot: bool,
}

pub async fn pinch(call: &Call, a: Pinch) -> Result<Reply> {
    let phone = call.phone(&a.phone).await?;
    if !(0.1..=10.0).contains(&a.scale) {
        return Err("scale must be between 0.1 and 10: 2 zooms in to double, 0.5 zooms out to half.".into());
    }
    let work = async {
        let screen = phone.js("screen()").await?;
        let (w, h) = (num(&screen["w"]).max(1.0), num(&screen["h"]).max(1.0));
        let (x, y) = match &a.at {
            Some(t) => phone.point(t).await.map(|(x, y, _)| (x, y))?,
            None => (w / 2.0, h / 2.0),
        };
        // Separación de los dedos al más abierto: la que cabe alrededor del punto.
        let wide = (x.min(w - x).max(60.0) - 8.0).min(150.0) * 2.0;
        let (from, to) = if a.scale > 1.0 { (wide / a.scale.min(6.0), wide) } else { (wide, wide * a.scale.max(1.0 / 6.0)) };
        let (cx, cy) = (x.max(wide / 2.0 + 4.0).min(w - wide / 2.0 - 4.0), y.clamp(10.0, h - 10.0));
        let fingers = |d: f64| vec![(cx - d / 2.0, cy), (cx + d / 2.0, cy)];
        let way = (to - from).signum();
        // Un primer movimiento, corto para que el navegador aún no haga nada, dice quién se ocupa.
        let place = format!("twoFingers({cx}, {cy})");
        let probe = async {
            sleep(ms(20)).await;
            let lift = Lift(Some(&phone));
            phone.touch("touchStart", &fingers(from)).await?;
            for i in 1..=4 {
                phone.touch("touchMove", &fingers(from + way * f64::from(i) * 3.0)).await?;
                sleep(ms(12)).await;
            }
            Ok::<_, String>(lift)
        };
        let (own, lift) = tokio::join!(phone.js(&place), probe);
        let (own, lift) = (own? == true, lift?);
        if own {
            let near = from + way * 12.0;
            let start = Instant::now();
            let duration = if phone.filmed() { 700.0 } else { 240.0 };
            loop {
                let t = (start.elapsed().as_secs_f64() * 1000.0 / duration).min(1.0);
                phone.touch("touchMove", &fingers(near + (to - near) * t * t * (3.0 - 2.0 * t))).await?;
                if t >= 1.0 {
                    break;
                }
                sleep(ms(12)).await;
            }
            sleep(ms(70)).await;
            lift.done().await?;
            return Ok(format!("Pinched ×{} at {}. The page handles the gesture itself.", a.scale, at(cx, cy)));
        }
        // Como en un teléfono: el navegador se queda con el gesto y la página recibe la cancelación.
        lift.cancel().await?;
        let speed = if phone.filmed() { 350 } else { 1200 };
        let was = num(&screen["scale"]).max(0.1);
        phone.film("pinch", json!({"x": x, "y": y, "scale": a.scale}));
        let gesture = phone.page("Input.synthesizePinchGesture", json!({"x": x / was, "y": y / was, "scaleFactor": a.scale, "relativeSpeed": speed})).await;
        phone.film("pinch", Value::Null);
        gesture?;
        let now = num(&phone.js("screen()").await?["scale"]);
        let note = if (now - was).abs() < 0.01 { " The page did not zoom: it may forbid it, or be at its limit." } else { "" };
        Ok(format!("Pinched ×{} at {}. The page is now at ×{now:.2} zoom.{note}", a.scale, at(x, y)))
    };
    phone.act("pinch", "Amplía con dos dedos", a.screenshot, work).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dialog {
    phone: Option<String>,
    accept: bool,
    text: Option<String>,
    #[serde(default)]
    remember: bool,
    #[serde(default)]
    screenshot: bool,
}

pub async fn dialog(call: &Call, a: Dialog) -> Result<Reply> {
    let phone = call.phone(&a.phone).await?;
    let question = phone.agent.question.borrow().clone();
    if question.is_null() {
        return Err("The page is not asking anything right now.".into());
    }
    let _turn = phone.agent.turn.lock().await;
    let _busy = phone.busy("Responde a la página");
    let before = phone.record().address;
    *phone.agent.seen.lock().unwrap() = Default::default();
    let text = a.text.unwrap_or_else(|| question["value"].as_str().unwrap_or_default().into());
    let reply = dialogs::Reply { accept: a.accept, text, remember: a.remember };
    let scene = phone.scene("dialog");
    if phone.filmed() {
        // Tiempo para leer el aviso y ver qué botón se toca.
        sleep(ms(700)).await;
        phone.film("answer", json!({"accept": reply.accept, "text": reply.text}));
        sleep(ms(450)).await;
    }
    phone.reply(reply).await?;
    phone.settle().await;
    drop(scene);
    let said = if question["kind"] == "permission" { if a.accept { "Allowed." } else { "Refused." } } else if a.accept { "Accepted." } else { "Dismissed." };
    phone.tell(said.into(), &before, a.screenshot).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Upload {
    phone: Option<String>,
    target: String,
    files: Vec<String>,
    #[serde(default)]
    screenshot: bool,
}

pub async fn upload(call: &Call, a: Upload) -> Result<Reply> {
    let phone = call.phone(&a.phone).await?;
    let files: Vec<_> = a.files.iter().map(|f| call.path(f)).collect();
    if let Some(missing) = files.iter().find(|f| !f.is_file()) {
        return Err(format!("There is no file {}", missing.display()));
    }
    let work = async {
        let field = match phone.locate(&a.target).await? {
            Spot::Element(object, _) => phone.js_on(&object, "files", &[], false).await?.as_str().map(|id| json!({"objectId": id})),
            Spot::Point(..) => None,
        };
        let mut set = match field {
            Some(field) => field,
            None => {
                // Un botón que abre el selector de archivos: se toca y se espera su petición.
                let (x, y, _) = phone.point(&a.target).await?;
                phone.touch("touchStart", &[(x, y)]).await?;
                phone.touch("touchEnd", &[]).await?;
                let mut asked = None;
                for _ in 0..40 {
                    asked = phone.agent.seen.lock().unwrap().chooser.take();
                    if asked.is_some() {
                        break;
                    }
                    sleep(ms(50)).await;
                }
                let (id, many) = asked.ok_or_else(|| format!("{} did not ask for files", a.target))?;
                if files.len() > 1 && !many {
                    return Err("This field takes a single file.".into());
                }
                json!({"backendNodeId": id})
            }
        };
        set["files"] = files.iter().map(|f| f.display().to_string()).collect();
        phone.page("DOM.setFileInputFiles", set).await?;
        Ok(format!("Chose {} file(s).", files.len()))
    };
    phone.act("upload", "Elige archivos", a.screenshot, work).await
}

// --- Control total -----------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evaluate {
    phone: Option<String>,
    code: String,
}

pub async fn evaluate(call: &Call, a: Evaluate) -> Result<Reply> {
    let phone = call.phone(&a.phone).await?;
    let _busy = phone.busy("Consulta la página");
    phone.open_page().await?;
    let run = |code: String| {
        let params = json!({"expression": code, "replMode": true, "awaitPromise": true, "userGesture": true});
        phone.page("Runtime.evaluate", params)
    };
    let mut out = run(a.code.clone()).await?;
    // Muchos escriben `return` como si estuvieran dentro de una función.
    if out["exceptionDetails"]["exception"]["description"].as_str().is_some_and(|d| d.contains("Illegal return")) {
        out = run(format!("(async () => {{ {}\n}})()", a.code)).await?;
    }
    // Una promesa se espera, aunque no se haya escrito `await`.
    if out["result"]["subtype"] == "promise" {
        out = phone.page("Runtime.awaitPromise", json!({"promiseObjectId": out["result"]["objectId"]})).await?;
    }
    if let Some(d) = out.get("exceptionDetails") {
        return Err(thrown(d));
    }
    let result = &out["result"];
    let text = match result["objectId"].as_str() {
        Some(object) => phone.js_on(object, "show", &[40_000.into()], true).await?.as_str().unwrap_or_default().into(),
        None => match &result["value"] {
            Value::String(s) => s.clone(),
            Value::Null => result["unserializableValue"].as_str().or(result["type"].as_str().filter(|t| *t == "undefined")).unwrap_or("null").into(),
            other => other.to_string(),
        },
    };
    Ok(text.into())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Raw {
    phone: Option<String>,
    method: String,
    #[serde(default)]
    params: Value,
}

pub async fn raw(call: &Call, a: Raw) -> Result<Reply> {
    // Cerrarían o dejarían sin control el navegador de toda la app.
    if a.method.starts_with("Target.") || matches!(a.method.as_str(), "Browser.close" | "Browser.crash" | "Browser.crashGpuProcess" | "Page.close" | "Page.crash") {
        return Err(format!("{} is not allowed: it would break MWAT. Use close_phone to close a phone.", a.method));
    }
    let phone = call.phone(&a.phone).await?;
    let _busy = phone.busy("Usa el navegador");
    let params = if a.params.is_null() { json!({}) } else { a.params };
    let mut out = phone.page(&a.method, params).await?;
    let mut reply = Reply::default();
    if let (true, Some(data)) = (a.method == "Page.captureScreenshot", out["data"].as_str()) {
        let mime = if data.starts_with("/9j/") { "image/jpeg" } else if data.starts_with("UklGR") { "image/webp" } else { "image/png" };
        reply.images.push((mime, data.into()));
        out["data"] = "(attached)".into();
    }
    reply.text = outline::shorten(&serde_json::to_string_pretty(&out).unwrap_or_default(), 60_000);
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teclas() {
        let key = |name: &str| Key::parse(name).unwrap().event(true);
        assert_eq!(key("Enter")["text"], "\r");
        assert_eq!((key("esc")["key"].as_str(), key("esc")["type"].as_str()), (Some("Escape"), Some("rawKeyDown")));
        let all = key("Control+a");
        assert_eq!((all["modifiers"].as_u64(), all["commands"][0].as_str(), all["text"].is_null()), (Some(2), Some("selectAll"), true));
        assert_eq!(key("x")["text"], "x");
        assert_eq!((key("+")["key"].as_str(), key("Control++")["modifiers"].as_u64()), (Some("+"), Some(2)));
        assert_eq!(key("F5")["windowsVirtualKeyCode"], 116);
        assert!(Key::parse("Intro").is_err() && Key::parse("Hyper+a").is_err());
    }

    #[test]
    fn direcciones_cortas() {
        assert_eq!(brief("http://localhost:3000/api/yo?x=1", "http://localhost:3000/cuenta"), "/api/yo?x=1");
        assert_eq!(brief("https://cdn.com/a.js", "http://localhost:3000/"), "https://cdn.com/a.js");
    }

    #[test]
    fn lo_que_ve_el_usuario() {
        assert_eq!(named("Entrar"), " «Entrar»");
        assert_eq!(named("e45"), "");
        assert_eq!(named("120, 300"), "");
        assert_eq!(named("css=#x"), "");
        assert_eq!(named("eco"), " «eco»");
    }
}
