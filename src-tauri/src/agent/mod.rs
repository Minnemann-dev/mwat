//! La app en manos de una IA. Cada llamada llega por el canal (`pipe`), la atiende una de las
//! herramientas de `tools.json` y vuelve como texto e imágenes. Los textos van en inglés porque los
//! lee la IA; lo que ve el usuario, en español.
pub mod film;
mod info;
pub mod mirror;
mod outline;
mod page;
mod phones;

use crate::{
    cdp,
    inspector::Change,
    instance::{self, App, Phone},
    pipe,
    store::MAIN,
    wsl, Result,
};
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::windows::named_pipe::NamedPipeServer,
    sync::{mpsc, watch},
    time::{sleep, timeout},
};

/// El mando de la IA sobre toda la app.
#[derive(Default)]
pub struct Control {
    /// El usuario pulsó Detener: no se atiende nada más hasta que pulse Reanudar.
    stopped: watch::Sender<bool>,
    /// Cómo se llama el programa que la usa ahora.
    client: Mutex<String>,
    film: Mutex<Option<Arc<film::Film>>>,
}

const STOPPED: &str = "The user pressed Stop in MWAT. Don't try to keep controlling the phone: tell the user you stopped and ask how to go on. Tools work again once they press Resume in the app.";

impl Control {
    pub fn stop(&self, on: bool) {
        self.stopped.send_replace(on);
    }

    pub fn is_stopped(&self) -> bool {
        *self.stopped.borrow()
    }
}

/// Una petición de red ocurrida durante una acción.
#[derive(Clone)]
struct Traffic {
    method: String,
    url: String,
    kind: String,
    status: Option<u64>,
    error: Option<String>,
    duration: Option<f64>,
    since: Instant,
}

/// Lo ocurrido en la página desde que empezó la última acción.
#[derive(Default)]
struct Seen {
    traffic: BTreeMap<u64, Traffic>,
    errors: Vec<String>,
    changed: Option<Instant>,
    /// Páginas que se abrieron, y cambios de dirección, también sin cambiar de página.
    pages: u32,
    moves: u32,
    /// Dirección que no se pudo abrir, y por qué.
    failed: Option<(String, String)>,
    /// La página pidió elegir archivos: campo que los recibe y si admite varios.
    chooser: Option<(u64, bool)>,
}

/// Lo que hace falta saber de un teléfono para manejarlo.
pub struct Side {
    /// Las acciones sobre una página van de una en una.
    turn: tokio::sync::Mutex<()>,
    /// Lo que pregunta la página, o `null`.
    question: watch::Sender<Value>,
    loading: watch::Sender<bool>,
    seen: Mutex<Seen>,
    /// Escala a la que se muestra el sitio: los toques se dan en píxeles de la ventana.
    zoom: Mutex<f64>,
    /// Ampliación con dos dedos.
    pinched: Mutex<f64>,
    /// Pantalla de carga que no se fue cuando se la esperó: no se la vuelve a esperar.
    veil: Mutex<Option<String>>,
    /// Medidas que se le hacen creer al sitio.
    metrics: Mutex<Value>,
    /// Veces que la IA hizo algo. Sirve para saber si dejó de trabajar.
    works: AtomicU32,
    /// Está trabajando, o lo estuvo hace un momento.
    awake: AtomicBool,
    pub reel: film::Reel,
}

impl Default for Side {
    fn default() -> Self {
        Self { turn: Default::default(), question: Default::default(), loading: Default::default(), seen: Default::default(), zoom: Mutex::new(1.0), pinched: Mutex::new(1.0), veil: Default::default(), metrics: Default::default(), works: Default::default(), awake: Default::default(), reel: Default::default() }
    }
}

impl Side {
    pub fn asks(&self, question: &Value) {
        self.question.send_replace(question.clone());
    }

    pub fn loading(&self, on: bool) {
        self.loading.send_replace(on);
        self.seen.lock().unwrap().changed = Some(Instant::now());
    }

    /// `real`: es otra página, y no otra parte de la misma.
    pub fn arrived(&self, real: bool, failed: Option<(String, String)>) {
        let mut seen = self.seen.lock().unwrap();
        seen.pages += u32::from(real);
        seen.moves += 1;
        seen.failed = failed;
        seen.changed = Some(Instant::now());
    }

    pub fn chooser(&self, p: &Value) {
        let field = p["backendNodeId"].as_u64().map(|id| (id, p["mode"] == "selectMultiple"));
        self.seen.lock().unwrap().chooser = field;
    }

    pub fn measured(&self, zoom: f64, metrics: &Value) {
        *self.zoom.lock().unwrap() = zoom;
        *self.metrics.lock().unwrap() = metrics.clone();
    }

    pub fn note(&self, changes: &[Change]) {
        let mut seen = self.seen.lock().unwrap();
        for change in changes {
            match change {
                Change::Entry(e) => {
                    seen.changed = Some(Instant::now());
                    if seen.traffic.len() >= 300 && !seen.traffic.contains_key(&e.key) {
                        seen.traffic.pop_first();
                    }
                    let since = seen.traffic.get(&e.key).map_or_else(Instant::now, |t| t.since);
                    let (method, url, kind) = (e.method.clone(), e.url.clone(), e.kind.clone());
                    seen.traffic.insert(e.key, Traffic { method, url, kind, status: e.status, error: e.error.clone(), duration: e.duration, since });
                }
                Change::Console(item) if matches!(item["level"].as_str(), Some("error" | "assert")) => {
                    let text = info::message(item);
                    // Una petición fallida ya se cuenta con las peticiones.
                    if !text.starts_with("Failed to load resource") && seen.errors.len() < 20 && !seen.errors.contains(&text) {
                        seen.errors.push(text);
                    }
                }
                _ => {}
            }
        }
    }

    /// Aviso que tiene detenida a la página. Un permiso pendiente no la detiene.
    fn blocked(&self) -> Option<Value> {
        Some(self.question.borrow().clone()).filter(blocks)
    }

    /// Espera a que un aviso detenga la página.
    async fn blocking(&self) -> Value {
        let mut question = self.question.subscribe();
        let found = question.wait_for(blocks).await.map(|q| q.clone());
        match found {
            Ok(q) => q,
            Err(_) => std::future::pending().await,
        }
    }

    /// Si no queda nada de lo que empezó la acción por terminar.
    fn quiet(&self) -> bool {
        let seen = self.seen.lock().unwrap();
        let waiting = |t: &Traffic| {
            let counts = matches!(t.kind.as_str(), "Document" | "Stylesheet" | "Script" | "Fetch" | "XHR" | "Image" | "Font");
            // Lo que tarda tanto suele ser una espera larga a propósito.
            counts && t.duration.is_none() && t.error.is_none() && t.since.elapsed() < Duration::from_secs(4)
        };
        !*self.loading.borrow() && !seen.traffic.values().any(waiting) && seen.changed.is_none_or(|c| c.elapsed() > Duration::from_millis(180))
    }
}

fn blocks(question: &Value) -> bool {
    !question.is_null() && question["kind"] != "permission"
}

/// Lo que pregunta la página, en palabras.
fn wording(q: &Value) -> String {
    let message = q["message"].as_str().unwrap_or_default();
    match q["kind"].as_str().unwrap_or_default() {
        "permission" => format!("The page is asking for permission: {}. Answer it with the dialog tool.", q["permission"].as_str().unwrap_or_default()),
        "leave" => "The page asks to confirm leaving it (unsaved changes). Answer it with the dialog tool.".into(),
        kind => format!("The page opened {} {kind}(): \"{message}\". It is frozen until you answer with the dialog tool.", if kind == "alert" { "an" } else { "a" }),
    }
}

/// Mensaje de un error de JavaScript.
fn thrown(details: &Value) -> String {
    let e = &details["exception"];
    e["description"].as_str().or(e["value"].as_str()).or(details["text"].as_str()).unwrap_or("Error").into()
}

/// Lo que se cuenta en la cápsula del teléfono mientras la IA trabaja.
struct Busy(Arc<Phone>);

impl Drop for Busy {
    fn drop(&mut self) {
        self.0.emit("agent", json!({"doing": null}));
    }
}

/// Cuánto se mantiene despierta la página después de la última acción de la IA.
const AWAKE: Duration = Duration::from_secs(90);

impl Phone {
    fn busy(self: &Arc<Self>, doing: &str) -> Busy {
        self.emit("agent", json!({"doing": doing, "who": *self.state().control.client.lock().unwrap()}));
        Busy(self.clone())
    }

    /// Mientras la IA trabaja, el sitio y la interfaz se creen a la vista y con el teclado, aunque
    /// los tape otra ventana: si no, el navegador dejaría de dibujarlos.
    pub async fn wake(self: &Arc<Self>) {
        let turn = self.agent.works.fetch_add(1, SeqCst) + 1;
        self.agent.awake.store(true, SeqCst);
        self.watched(true).await;
        let phone = self.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                sleep(AWAKE).await;
                if phone.agent.works.load(SeqCst) != turn {
                    return;
                }
                match phone.agent.reel.film() {
                    // Nadie va a detenerla: se guarda lo que haya.
                    Some((film, _)) if film.expired() => drop(film::cut(&phone.app, film::Cut::Keep).await),
                    Some(_) => {}
                    None => break,
                }
            }
            phone.agent.awake.store(false, SeqCst);
            // Los que comparten toques siguen necesitando estar despiertos.
            if !phone.state().shared.load(SeqCst) {
                phone.watched(false).await;
            }
        });
    }

    fn working(&self) -> bool {
        self.agent.awake.load(SeqCst)
    }

    /// Un teléfono recién abierto vuelve a su última página. Hay que dejarlo: si no, llegaría después de la
    /// que se pida ahora y la taparía.
    async fn first_page(&self) {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(10) && self.waiting_first() {
            sleep(Duration::from_millis(30)).await;
        }
        while start.elapsed() < Duration::from_secs(10) && *self.agent.loading.borrow() && self.agent.works.load(SeqCst) == 1 {
            sleep(Duration::from_millis(30)).await;
        }
    }

    async fn watched(&self, on: bool) {
        for kind in ["site", "phone"] {
            if let Some(view) = self.app.get_webview(&format!("{kind}-{}", self.id)) {
                let _ = timeout(Duration::from_secs(2), cdp::call(&view, "Emulation.setFocusEmulationEnabled", json!({"enabled": on}))).await;
            }
        }
    }

    /// Pide algo a la interfaz, dueña del dispositivo, del tamaño y de lo que tapa el sitio.
    pub async fn ui(&self, code: &str) -> Result<Value> {
        self.ui_for(30, code).await
    }

    async fn ui_for(&self, seconds: u64, code: &str) -> Result<Value> {
        let view = self.app.get_webview(&format!("phone-{}", self.id)).ok_or("The phone was closed")?;
        let params = json!({"expression": code, "awaitPromise": true, "returnByValue": true});
        let out = timeout(Duration::from_secs(seconds), cdp::call(&view, "Runtime.evaluate", params)).await.map_err(|_| "MWAT's window did not respond")??;
        match out.get("exceptionDetails") {
            Some(details) => Err(thrown(details)),
            None => Ok(out["result"]["value"].clone()),
        }
    }

    /// Llama al navegador que muestra el sitio, salvo que un aviso tenga detenida a la página.
    async fn page(&self, method: &str, params: Value) -> Result<Value> {
        self.page_for(30, method, params).await
    }

    async fn page_for(&self, seconds: u64, method: &str, params: Value) -> Result<Value> {
        let site = self.site()?;
        tokio::select! {
            biased;
            result = cdp::call(&site, method, params) => result.map_err(|e| {
                // El navegador responde con un JSON; interesa solo su mensaje.
                let detail = e.split_once(": ").and_then(|(_, json)| serde_json::from_str::<Value>(json).ok());
                let message = |d: Value| d["error"]["message"].as_str().or(d["message"].as_str()).map(|m| format!("{method}: {m}"));
                detail.and_then(message).unwrap_or(e)
            }),
            question = self.agent.blocking() => Err(wording(&question)),
            _ = sleep(Duration::from_secs(seconds)) => Err(format!("The page did not answer in {seconds} s ({method}). It may be stuck: reload it with navigate.")),
        }
    }
}

/// Respuesta de una herramienta.
#[derive(Default)]
pub struct Reply {
    text: String,
    /// Tipo y contenido en base64.
    images: Vec<(&'static str, String)>,
}

impl From<String> for Reply {
    fn from(text: String) -> Self {
        Self { text, images: vec![] }
    }
}

impl Reply {
    fn content(self) -> Vec<Value> {
        let text = Some(self.text).filter(|t| !t.is_empty()).map(|t| json!({"type": "text", "text": t}));
        let images = self.images.into_iter().map(|(mime, data)| json!({"type": "image", "mimeType": mime, "data": data}));
        text.into_iter().chain(images).collect()
    }
}

/// Una llamada en curso.
pub struct Call {
    app: AppHandle,
    /// Carpeta desde la que se entienden las rutas relativas. Vacía si quien llama no trabaja en ninguna.
    folder: PathBuf,
    /// El Linux de este equipo desde el que se llama: nombra los archivos a su manera.
    distro: Option<String>,
    news: mpsc::UnboundedSender<Value>,
}

impl Call {
    /// Cuenta cómo va algo largo.
    fn progress(&self, done: f64, total: f64, message: &str) {
        let _ = self.news.send(json!({"progress": done, "total": total, "message": message}));
    }

    fn path(&self, path: &str) -> PathBuf {
        let home = || self.app.path().home_dir().unwrap_or_default();
        self.path_in(path, if self.folder.as_os_str().is_empty() { home() } else { self.folder.clone() })
    }

    fn path_in(&self, path: &str, folder: PathBuf) -> PathBuf {
        if let Some(file) = self.distro.as_ref().and_then(|d| wsl::to_windows(path, d)) {
            return file;
        }
        let path = path.replace('/', "\\");
        if Path::new(&path).is_absolute() { path.into() } else { folder.join(path) }
    }

    /// Una ruta, como la entiende quien llama.
    fn say(&self, file: &Path) -> String {
        if self.distro.is_some() { wsl::to_linux(file) } else { file.display().to_string() }
    }

    /// Archivo donde guardar algo. `name` se usa si solo se dio una carpeta. No pisa lo que exista.
    fn output(&self, path: &str, name: &str, overwrite: bool) -> Result<PathBuf> {
        let kind = name.rsplit('.').next().unwrap_or_default();
        let folder = if self.folder.as_os_str().is_empty() { self.app.state::<App>().media(kind) } else { self.folder.clone() };
        let mut file = self.path_in(path, folder);
        if path.is_empty() || path.ends_with(['/', '\\']) || file.is_dir() {
            file.push(name);
        }
        match file.extension().map(|e| e.to_string_lossy().to_lowercase()) {
            None => drop(file.set_extension(kind)),
            Some(e) if e == kind => {}
            Some(e) => return Err(format!("The file must end in .{kind}, not .{e}")),
        }
        if file.exists() && !overwrite {
            return Err(format!("{} already exists. Choose another name or set overwrite.", self.say(&file)));
        }
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder).map_err(|e| format!("The folder {} can't be created: {e}", self.say(folder)))?;
        }
        Ok(file)
    }

    /// Identificador del teléfono que se nombró; sin nombre, el principal.
    fn find(&self, who: &Option<String>) -> Result<String> {
        let Some(who) = who.as_deref().map(str::trim).filter(|w| !w.is_empty()) else { return Ok(MAIN.into()) };
        let state = self.app.state::<App>();
        let store = state.store.lock().unwrap();
        let phones = &store.data.phones;
        let found = phones.iter().find(|p| p.id == who).or_else(|| phones.iter().find(|p| outline::fold(&p.name) == outline::fold(who)));
        found.map(|p| p.id.clone()).ok_or_else(|| {
            let names: Vec<_> = phones.iter().map(|p| format!("\"{}\"", p.name)).collect();
            format!("There is no phone called \"{who}\". Phones: {}. Create one with clone_phone.", names.join(", "))
        })
    }

    /// El teléfono que se nombró, abierto y listo para usarse.
    async fn phone(&self, who: &Option<String>) -> Result<Arc<Phone>> {
        let id = self.find(who)?;
        instance::open(&self.app, &id, None, true).await?;
        let phone = self.app.state::<App>().phone(&id).ok_or("The phone was closed")?;
        for _ in 0..400 {
            // Mientras se crea la ventana no hay a quién preguntar.
            if phone.ui("!!globalThis.mwat").await.is_ok_and(|v| v == true) {
                phone.wake().await;
                phone.first_page().await;
                return Ok(phone);
            }
            if self.app.state::<App>().phone(&id).is_none() {
                return Err("The phone was closed".into());
            }
            sleep(Duration::from_millis(50)).await;
        }
        Err("The phone did not finish opening. Try again.".into())
    }
}

#[derive(Deserialize)]
struct Request {
    tool: String,
    #[serde(default)]
    args: Value,
    #[serde(default)]
    folder: PathBuf,
    distro: Option<String>,
    #[serde(default)]
    client: String,
}

/// Cómo llamar a quien usa la app: por su nombre, salvo que sea alguno de los de Claude.
fn friendly(client: &str) -> String {
    match client {
        "" => "Una IA".into(),
        c if c.to_lowercase().contains("claude") => "Claude".into(),
        c => c.chars().take(24).collect(),
    }
}

/// Empieza a atender a los programas de IA.
pub fn serve(app: AppHandle, home: PathBuf) {
    tauri::async_runtime::spawn(async move {
        let result = pipe::serve(&home, move |channel| attend(app.clone(), channel)).await;
        if let Err(e) = result {
            eprintln!("control por IA: {e}");
        }
    });
}

async fn attend(app: AppHandle, channel: NamedPipeServer) {
    let (input, mut output) = tokio::io::split(channel);
    let mut input = BufReader::new(input);
    let mut line = String::new();
    if !input.read_line(&mut line).await.is_ok_and(|n| n > 0) {
        return;
    }
    let (news, mut progress) = mpsc::unbounded_channel();
    let work = run(app, line, news);
    tokio::pin!(work);
    let mut rest = String::new();
    let result = loop {
        tokio::select! {
            result = &mut work => break result,
            Some(p) = progress.recv() => {
                if output.write_all(format!("{p}\n").as_bytes()).await.is_err() {
                    return;
                }
            }
            // El cliente canceló o se fue: se abandona lo que se estaba haciendo.
            _ = input.read_line(&mut rest) => return,
        }
    };
    if output.write_all(format!("{result}\n").as_bytes()).await.is_ok() && output.flush().await.is_ok() {
        // Cerrar antes de que termine de leer le cortaría la respuesta.
        let _ = timeout(Duration::from_secs(20), input.read_line(&mut rest)).await;
    }
}

async fn run(app: AppHandle, line: String, news: mpsc::UnboundedSender<Value>) -> Value {
    let control = &app.state::<App>().control;
    let mut stopped = control.stopped.subscribe();
    let work = async {
        let request: Request = serde_json::from_str(&line).map_err(|e| e.to_string())?;
        *control.client.lock().unwrap() = friendly(&request.client);
        let call = Call { app: app.clone(), folder: request.folder, distro: request.distro, news };
        dispatch(&call, &request.tool, request.args).await
    };
    let result = tokio::select! {
        biased;
        _ = stopped.wait_for(|s| *s) => Err(STOPPED.into()),
        result = work => result,
    };
    match result {
        Ok(reply) => json!({"content": reply.content(), "isError": false}),
        Err(e) => json!({"content": [{"type": "text", "text": e}], "isError": true}),
    }
}

fn parse<T: DeserializeOwned>(args: Value) -> Result<T> {
    serde_json::from_value(args).map_err(|e| format!("Wrong arguments: {e}"))
}

macro_rules! tools {
    ($($name:literal => $module:ident::$run:ident($args:ident),)*) => {
        async fn dispatch(call: &Call, tool: &str, args: Value) -> Result<Reply> {
            match tool {
                $($name => $module::$run(call, parse::<$module::$args>(args)?).await,)*
                "batch" => Box::pin(batch(call, parse(args)?)).await,
                _ => Err(format!("This version of MWAT has no tool called {tool}. Restart the MCP server so its tools match the app.")),
            }
        }

        /// Error que da cada herramienta ante un argumento que no existe: nombra los que sí.
        #[cfg(test)]
        fn accepts(tool: &str) -> Option<String> {
            let odd = json!({"?": 0});
            match tool {
                $($name => parse::<$module::$args>(odd).err(),)*
                "batch" => parse::<Batch>(odd).err(),
                _ => None,
            }
        }
    };
}

tools! {
    "phones" => phones::list(Nothing),
    "open_phone" => phones::open(Open),
    "clone_phone" => phones::duplicate(Duplicate),
    "arrange_phones" => phones::arrange(Arrange),
    "close_phone" => phones::close(Close),
    "delete_phone" => phones::delete(Delete),
    "configure" => phones::configure(Configure),
    "permissions" => phones::permissions(Permissions),
    "navigate" => page::navigate(Navigate),
    "read" => page::read(Read),
    "screenshot" => page::screenshot(Screenshot),
    "tap" => page::tap(Tap),
    "type" => page::write(Write),
    "press" => page::press(Press),
    "scroll" => page::scroll(Scroll),
    "drag" => page::drag(Drag),
    "pinch" => page::pinch(Pinch),
    "wait" => page::wait(Wait),
    "dialog" => page::dialog(Dialog),
    "upload" => page::upload(Upload),
    "evaluate" => page::evaluate(Evaluate),
    "cdp" => page::raw(Raw),
    "console" => info::console(Console),
    "network" => info::network(Network),
    "storage" => info::storage(Storage),
    "clear_site_data" => info::clear(Clear),
    "performance" => info::performance(Performance),
    "check" => info::check(Check),
    "record_start" => film::start(Start),
    "chapter" => film::chapter(Part),
    "caption" => film::caption(Caption),
    "camera" => film::camera(Camera),
    "record_stop" => film::stop(Stop),
    "video_frame" => film::frame(Frame),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    steps: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    tool: String,
    #[serde(default)]
    args: Value,
}

/// Varios pasos seguidos; se detiene en el primero que falle.
async fn batch(call: &Call, batch: Batch) -> Result<Reply> {
    let total = batch.steps.len();
    let mut all = Reply::default();
    for (i, step) in batch.steps.into_iter().enumerate() {
        call.progress(i as f64, total as f64, &step.tool);
        let args = if step.args.is_null() { json!({}) } else { step.args };
        let result = if step.tool == "batch" { Err("A batch can't contain another batch".into()) } else { Box::pin(dispatch(call, &step.tool, args)).await };
        let head = format!("{}. {}: ", i + 1, step.tool);
        match result {
            Ok(reply) => {
                all.text += &format!("{head}{}\n", reply.text);
                all.images.extend(reply.images);
            }
            Err(e) => {
                let left = total - i - 1;
                let rest = if left > 0 { format!("\nThe remaining {left} steps were not run.") } else { String::new() };
                return Err(format!("{}{head}FAILED: {e}{rest}", all.text));
            }
        }
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lo que se le promete a la IA en `tools.json` es exactamente lo que la app entiende.
    #[test]
    fn las_herramientas_coinciden_con_su_descripcion() {
        let tools: Vec<Value> = serde_json::from_str(crate::mcp::TOOLS).unwrap();
        for tool in &tools {
            let name = tool["name"].as_str().unwrap();
            let schema = &tool["inputSchema"];
            assert_eq!(schema["type"], "object", "{name}");
            assert_eq!(schema["additionalProperties"], false, "{name}");
            let error = accepts(name).unwrap_or_else(|| panic!("{name} no se atiende"));
            let mut understood: Vec<&str> = error.split('`').skip(3).step_by(2).collect();
            let mut described: Vec<&str> = schema["properties"].as_object().unwrap().keys().map(String::as_str).collect();
            understood.sort();
            described.sort();
            assert_eq!(understood, described, "{name}: {error}");
            for required in schema["required"].as_array().into_iter().flatten() {
                assert!(described.contains(&required.as_str().unwrap()), "{name}");
            }
            assert!(tool["description"].as_str().unwrap().len() < 2000, "{name}");
        }
    }
}
