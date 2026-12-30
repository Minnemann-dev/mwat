//! Compartir toques y texto: lo que se hace en un teléfono se repite en los demás, sobre el mismo elemento
//! aunque sean de otro tamaño. `mirror.js` cuenta lo que hizo el usuario y busca dónde repetirlo.
//!
//! Lo escrito, contraseñas incluidas, solo pasa por la memoria: no se guarda ni se registra.
use super::page::{ms, Lift};
use crate::{
    cdp, commands, dialogs,
    instance::{App, Phone},
    Result,
};
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    sync::{atomic::Ordering::SeqCst, Arc, Mutex},
    time::Instant,
};
use tauri::{AppHandle, Emitter, Manager};
use tokio::time::{sleep, timeout};

const SCRIPT: &str = include_str!("mirror.js");
/// Mundo aparte donde escucha el guion, y la función con la que avisa. La página no ve ninguno de los dos.
const WORLD: &str = "mwat-share";
const BINDING: &str = "mwatShare";
/// Lo que se espera a que aparezca el elemento, y a que termine de cargar la página que lo tendrá.
const PATIENCE: u64 = 2_500;
const LOADING: u64 = 10_000;
/// Después de repetir algo, lo que cuente ese teléfono aún puede ser su eco.
const ECHO: u64 = 350;

/// Lo que un teléfono tiene por repetir.
#[derive(Default)]
pub struct Echo {
    line: Mutex<Line>,
    /// Identificador del guion instalado.
    script: Mutex<Option<String>>,
    /// Se instala y se retira de uno en uno.
    turn: tokio::sync::Mutex<()>,
}

#[derive(Default)]
struct Line {
    waiting: VecDeque<Value>,
    /// Hay quien la atiende. Mientras tanto, lo que cuente este teléfono es eco.
    busy: bool,
}

impl Line {
    fn push(&mut self, message: Value) {
        // De un desplazamiento solo importa dónde está ahora.
        if let Some(last) = self.waiting.back_mut() {
            if message["do"] == "scroll" && last["do"] == "scroll" && last["on"] == message["on"] {
                *last = message;
                return;
            }
        }
        self.waiting.push_back(message);
    }
}

/// Activa o desactiva el reparto en todos los teléfonos.
pub fn share(app: &AppHandle, on: bool) {
    let state = app.state::<App>();
    if state.shared.swap(on, SeqCst) == on {
        return;
    }
    for phone in state.open_phones() {
        if !on {
            phone.echo.line.lock().unwrap().waiting.clear();
        }
        tauri::async_runtime::spawn(async move { phone.mirror().await });
    }
    let _ = app.emit("share", on);
}

impl Phone {
    /// Deja el sitio como corresponde: escuchando si se comparte, o sin rastro si no.
    pub async fn mirror(self: &Arc<Self>) {
        let _turn = self.echo.turn.lock().await;
        let on = self.state().shared.load(SeqCst);
        if on == self.echo.script.lock().unwrap().is_some() {
            return;
        }
        let Ok(site) = self.site() else { return };
        if on {
            // Sin el foco, el navegador dejaría de dibujarlo y de aceptar teclas.
            self.watched(true).await;
            let _ = cdp::call(&site, "Runtime.addBinding", json!({"name": BINDING, "executionContextName": WORLD})).await;
            let script = json!({"source": format!("({SCRIPT}).listen()"), "worldName": WORLD, "runImmediately": true});
            match cdp::call(&site, "Page.addScriptToEvaluateOnNewDocument", script).await {
                Ok(added) => *self.echo.script.lock().unwrap() = added["identifier"].as_str().map(Into::into),
                Err(e) => eprintln!("compartir: {e}"),
            }
            return;
        }
        let script = self.echo.script.lock().unwrap().take();
        let _ = cdp::call(&site, "Page.removeScriptToEvaluateOnNewDocument", json!({"identifier": script})).await;
        let _ = cdp::call(&site, "Runtime.removeBinding", json!({"name": BINDING})).await;
        // Un aviso abierto detiene la página, y no contestaría.
        let _ = timeout(ms(2_000), self.hush()).await;
        if !self.working() {
            self.watched(false).await;
        }
    }

    /// Deja de escuchar en la página que ya está abierta, también dentro de sus marcos.
    async fn hush(&self) -> Result<()> {
        let site = self.site()?;
        let tree = cdp::call(&site, "Page.getFrameTree", json!({})).await?;
        let mut frames = vec![tree["frameTree"].clone()];
        while let Some(frame) = frames.pop() {
            frames.extend(frame["childFrames"].as_array().cloned().unwrap_or_default());
            // Con el mismo nombre devuelve el mundo que ya existe.
            let world = cdp::call(&site, "Page.createIsolatedWorld", json!({"frameId": frame["frame"]["id"], "worldName": WORLD})).await;
            if let Ok(world) = world {
                let _ = cdp::call(&site, "Runtime.evaluate", json!({"contextId": world["executionContextId"], "expression": "globalThis.mwatStop?.()"})).await;
            }
        }
        Ok(())
    }

    /// El guion contó algo que hizo el usuario en este teléfono, o la IA.
    pub fn heard(self: &Arc<Self>, event: &Value) {
        if event["name"] != BINDING || self.echo.line.lock().unwrap().busy {
            return;
        }
        if let Ok(message) = serde_json::from_str(event["payload"].as_str().unwrap_or_default()) {
            self.spread(message);
        }
    }

    /// Lo reparte entre los demás teléfonos que están a la vista.
    pub fn spread(self: &Arc<Self>, message: Value) {
        let state = self.state();
        if !state.shared.load(SeqCst) {
            return;
        }
        for phone in state.open_phones() {
            let hidden = phone.window().is_ok_and(|w| w.is_minimized().unwrap_or(false));
            if phone.id == self.id || hidden || phone.site().is_err() {
                continue;
            }
            let idle = {
                let mut line = phone.echo.line.lock().unwrap();
                line.push(message.clone());
                !std::mem::replace(&mut line.busy, true)
            };
            if idle {
                tauri::async_runtime::spawn(async move { phone.follow().await });
            }
        }
    }

    /// Reparte el valor que se eligió en un campo sin tocarlo.
    pub(super) async fn spread_choice(self: &Arc<Self>, object: &str) {
        if !self.state().shared.load(SeqCst) {
            return;
        }
        let code = format!("function () {{ return {{ ...({SCRIPT}).chosen(this.closest('label')?.control ?? this), at: top.location.pathname, from: location.origin }}; }}");
        let params = json!({"objectId": object, "functionDeclaration": code, "returnByValue": true});
        if let Ok(out) = self.page("Runtime.callFunctionOn", params).await {
            self.spread(out["result"]["value"].clone());
        }
    }

    /// Repite lo que haya en la fila hasta que se quede vacía un momento.
    async fn follow(self: Arc<Self>) {
        // Un campo de archivos abriría un diálogo de Windows por cada teléfono.
        let _ = self.page("Page.setInterceptFileChooserDialog", json!({"enabled": true})).await;
        let mut trail = Trail::default();
        let mut quiet = Instant::now();
        loop {
            let next = {
                let mut line = self.echo.line.lock().unwrap();
                let next = line.waiting.pop_front();
                if next.is_none() && quiet.elapsed() >= ms(ECHO) {
                    line.busy = false;
                    break;
                }
                next
            };
            match next {
                Some(message) => {
                    self.imitate(&message, &mut trail).await;
                    quiet = Instant::now();
                }
                None => sleep(ms(8)).await,
            }
        }
        if !self.working() {
            let _ = self.page("Page.setInterceptFileChooserDialog", json!({"enabled": false})).await;
        }
    }

    async fn imitate(self: &Arc<Self>, m: &Value, trail: &mut Trail) {
        let result = match m["do"].as_str().unwrap_or_default() {
            "go" => self.ui(&format!("mwat.go({})", m["url"])).await.map(drop),
            "step" => commands::step(self, m["delta"].as_i64().unwrap_or(0)).await.map(drop),
            "reload" => commands::refresh(self, m["hard"] == true).await,
            "reply" => self.agree(m).await,
            "file" => {
                self.emit("notice", "Los archivos se eligen en cada teléfono");
                Ok(())
            }
            _ => self.imitate_gesture(m, trail).await,
        };
        if let Err(e) = result {
            // Sin decir qué era: podría llevar lo escrito.
            eprintln!("compartir {}: {}", m["do"], e.split(':').next().unwrap_or_default());
        }
    }

    async fn imitate_gesture(self: &Arc<Self>, m: &Value, trail: &mut Trail) -> Result<()> {
        let kind = m["do"].as_str().unwrap_or_default();
        // El clic, y lo que provoca, llega un poco después de levantar el dedo.
        if matches!(kind, "check" | "value" | "set") {
            sleep(ms(150).saturating_sub(trail.touched.map_or(ms(150), |t| t.elapsed()))).await;
        }
        let start = Instant::now();
        let place = m["on"]["path"].clone();
        let found = loop {
            if !self.state().shared.load(SeqCst) {
                return Ok(());
            }
            let waited = start.elapsed();
            let late = waited > ms(PATIENCE);
            // La misma página puede tener otra dirección en otra cuenta. Aceptada una vez, no se vuelve a esperar.
            let force = late || trail.apart.as_ref() == Some(&m["at"]);
            let answer = if self.agent.blocked().is_some() { json!({"miss": "asking"}) } else {
                let call = format!("({SCRIPT}).repeat({m}, {force})");
                let params = json!({"expression": call, "awaitPromise": true, "returnByValue": true, "userGesture": true});
                // Mientras cambia de página no contesta.
                self.page("Runtime.evaluate", params).await.map(|out| out["result"]["value"].clone()).unwrap_or_default()
            };
            if answer["skip"] == true {
                return Ok(());
            }
            if answer.is_object() && answer["miss"].is_null() {
                if late && force {
                    trail.apart = Some(m["at"].clone());
                }
                break answer;
            }
            let loading = *self.agent.loading.borrow();
            // Si acaba de no aparecer, no hay que esperarlo otra vez por cada letra.
            let known = trail.lost.as_ref() == Some(&place) && !loading;
            if known || kind == "scroll" || (late && !loading) || waited > ms(LOADING) {
                if !known && matches!(kind, "tap" | "drag" | "text" | "set") {
                    let name = m["on"]["title"].as_str().filter(|t| !t.is_empty());
                    self.emit("notice", name.map_or("Aquí no está lo que se tocó".into(), |t| format!("Aquí no está «{t}»")));
                }
                if kind != "scroll" {
                    trail.lost = Some(place);
                }
                return Ok(());
            }
            sleep(ms(60)).await;
        };
        trail.lost = None;
        match kind {
            "tap" | "drag" => {
                let points: Vec<(f64, f64, u64)> = serde_json::from_value(found["points"].clone()).map_err(|e| e.to_string())?;
                self.finger(&points, m["hold"].as_u64().unwrap_or(0)).await?;
                trail.touched = Some(Instant::now());
                Ok(())
            }
            "key" => self.key(m["key"].as_str().unwrap_or_default()).await,
            "text" => self.write(m["text"].as_str().unwrap_or_default(), m["whole"] == true).await,
            _ => Ok(()),
        }
    }

    /// Pone el dedo en el primer punto, sigue el camino con su ritmo y lo levanta.
    async fn finger(&self, points: &[(f64, f64, u64)], hold: u64) -> Result<()> {
        let Some(&(x, y, _)) = points.first() else { return Ok(()) };
        let lift = Lift(Some(self));
        self.touch("touchStart", &[(x, y)]).await?;
        let start = Instant::now();
        if hold > 0 {
            self.long_press(x, y, hold).await;
        } else if points.len() == 1 {
            sleep(ms(30)).await;
        }
        for &(x, y, at) in &points[1..] {
            sleep(ms(at.min(3_000)).saturating_sub(start.elapsed())).await;
            self.touch("touchMove", &[(x, y)]).await?;
        }
        lift.done().await
    }

    /// Reparte la respuesta a un aviso de la página. Los permisos se deciden en cada teléfono.
    pub fn share_reply(self: &Arc<Self>, asked: &Value, reply: &dialogs::Reply) {
        if super::blocks(asked) {
            self.spread(json!({"do": "reply", "kind": asked["kind"], "message": asked["message"], "accept": reply.accept, "text": reply.text}));
        }
    }

    /// Responde lo mismo, si aquí también se pregunta.
    async fn agree(self: &Arc<Self>, m: &Value) -> Result<()> {
        let start = Instant::now();
        while start.elapsed() < ms(PATIENCE) {
            let here = self.agent.question.borrow().clone();
            if here["kind"] == m["kind"] && here["message"] == m["message"] {
                let reply = dialogs::Reply { accept: m["accept"] == true, text: m["text"].as_str().unwrap_or_default().into(), remember: false };
                return self.reply(reply).await;
            }
            sleep(ms(40)).await;
        }
        Ok(())
    }
}

/// Lo que conviene recordar de un gesto al siguiente.
#[derive(Default)]
struct Trail {
    /// Elemento que no apareció.
    lost: Option<Value>,
    /// Dirección del otro teléfono que, aunque distinta, se dio por equivalente.
    apart: Option<Value>,
    /// Último toque.
    touched: Option<Instant>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn del_desplazamiento_queda_lo_ultimo() {
        let mut line = Line::default();
        for y in [0.1, 0.2, 0.3] {
            line.push(json!({"do": "scroll", "on": {"path": "a"}, "y": y}));
        }
        line.push(json!({"do": "scroll", "on": {"path": "b"}, "y": 0.5}));
        line.push(json!({"do": "text", "text": "a"}));
        line.push(json!({"do": "text", "text": "a"}));
        let all: Vec<_> = line.waiting.iter().map(|m| m["y"].as_f64()).collect();
        assert_eq!(all, [Some(0.3), Some(0.5), None, None]);
    }
}
