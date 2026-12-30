//! Cada teléfono abierto: su ventana, el sitio que muestra y el estado que no se guarda.
//!
//! Los webviews se llaman `phone-<id>`, `site-<id>` e `inspector-<id>`. Un comando sabe a qué
//! teléfono pertenece por el webview que lo llama, nunca por un argumento.
use crate::{
    agent, cdp, dialogs, glass,
    inspector::{Change, Inspector},
    keys,
    perf::Perf,
    permissions,
    place::Place,
    group,
    session::{self, Session},
    shape,
    store::{self, Record, Store, MAIN},
    vault, watcher, Result,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    io::ErrorKind,
    ops::Deref,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        mpsc, Arc, Mutex,
    },
    time::Duration,
};
use tauri::{
    ipc::{CommandArg, CommandItem, InvokeError},
    webview::{NewWindowResponse, WebviewBuilder},
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Url, Webview, WebviewUrl,
    WebviewWindowBuilder, Window, WindowEvent, Wry,
};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings5;
use windows::{
    core::Interface,
    Win32::{Foundation::HWND, UI::WindowsAndMessaging::SetForegroundWindow},
};

const EVENTS: &[&str] = &[
    "Network.requestWillBeSent",
    "Network.requestWillBeSentExtraInfo",
    "Network.responseReceived",
    "Network.responseReceivedExtraInfo",
    "Network.requestServedFromCache",
    "Network.loadingFinished",
    "Network.loadingFailed",
    "Runtime.consoleAPICalled",
    "Runtime.exceptionThrown",
    "Runtime.bindingCalled",
    "Log.entryAdded",
    "Page.frameNavigated",
    "Page.navigatedWithinDocument",
    "Page.frameStartedLoading",
    "Page.frameStoppedLoading",
    "Page.loadEventFired",
    "Page.javascriptDialogClosed",
    "Page.fileChooserOpened",
    "Page.screencastFrame",
    "Fetch.requestPaused",
];

pub struct App {
    pub store: Mutex<Store>,
    phones: Mutex<HashMap<String, Arc<Phone>>>,
    pub control: agent::Control,
    pub hidden: Mutex<group::Hidden>,
    /// Los teléfonos comparten toques y texto. No se recuerda: escribir en varias cuentas por olvido sale caro.
    pub shared: AtomicBool,
    /// Carpeta de datos.
    pub home: PathBuf,
    /// Mientras se escriben los cambios en disco.
    writing: Mutex<()>,
    /// Carpeta de datos alternativa, para probar sin tocar la del usuario.
    folder: Option<PathBuf>,
}

pub struct Phone {
    pub id: String,
    pub app: AppHandle,
    pub place: Arc<Place>,
    pub inspector: Mutex<Inspector>,
    pub perf: Mutex<Perf>,
    /// Último user agent simulado, para reponerlo cuando las DevTools lo pisan.
    pub user_agent: Mutex<Value>,
    pub watching: Mutex<Option<(PathBuf, notify::RecommendedWatcher)>>,
    pub agent: agent::Side,
    pub echo: agent::mirror::Echo,
    /// Sesión por copiar antes de mostrar nada.
    import: Mutex<Option<Session>>,
    /// Últimas cookies sin caducidad guardadas; `None` hasta que se repongan al abrir.
    kept: Mutex<Option<Vec<Value>>>,
    main_frame: Mutex<String>,
    /// Por qué falló la última página.
    failure: Mutex<String>,
    /// Aún no ha cargado ninguna página de verdad.
    fresh: AtomicBool,
    closing: AtomicBool,
}

/// Teléfono al que pertenece el webview que llama a un comando.
pub struct Me(Arc<Phone>);

impl Deref for Me {
    type Target = Arc<Phone>;
    fn deref(&self) -> &Arc<Phone> {
        &self.0
    }
}

impl<'de> CommandArg<'de, Wry> for Me {
    fn from_command(command: CommandItem<'de, Wry>) -> std::result::Result<Self, InvokeError> {
        let webview = command.message.webview_ref();
        owner(webview.label())
            .and_then(|id| webview.state::<App>().phone(id))
            .map(Me)
            .ok_or_else(|| InvokeError::from("Este teléfono ya se cerró"))
    }
}

fn owner(label: &str) -> Option<&str> {
    let (kind, id) = label.split_once('-')?;
    matches!(kind, "phone" | "inspector").then_some(id)
}

/// El sitio puede ir a cualquier parte salvo a la interfaz de la propia app.
pub fn allowed(url: &Url) -> bool {
    match url.scheme() {
        "http" | "https" => !matches!(url.host_str(), Some("tauri.localhost" | "ipc.localhost" | "asset.localhost")),
        "about" | "blob" | "data" => true,
        _ => false,
    }
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub async fn pause(ms: u64) {
    let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(Duration::from_millis(ms))).await;
}

/// Error que impide seguir: se muestra aunque no haya ninguna ventana.
pub async fn complain(message: String) {
    let dialog = rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("MWAT").set_description(message);
    let _ = tauri::async_runtime::spawn_blocking(move || dialog.show()).await;
}

/// Recorta el sitio; sin `show` queda invisible, pero la página no se entera.
pub fn clip_site(site: &Webview, show: Vec<shape::Area>, cut: Vec<shape::Area>) -> Result<()> {
    site.with_webview(move |wv| unsafe {
        let mut hwnd = HWND::default();
        if wv.controller().ParentWindow(&mut hwnd).is_ok() {
            shape::clip(hwnd, &show, &cut);
        }
    })
    .map_err(text)
}

/// Avisa a un webview de que su ventana se movió: los menús desplegables se abren donde el
/// navegador cree que está.
pub fn moved(app: &AppHandle, label: &str) {
    if let Some(webview) = app.get_webview(label) {
        let _ = webview.with_webview(|wv| {
            let _ = unsafe { wv.controller().NotifyParentWindowPositionChanged() };
        });
    }
}

impl App {
    pub fn new(app: &AppHandle) -> Self {
        let folder = std::env::var_os("MWAT_HOME").map(PathBuf::from);
        let home = folder.clone().or_else(|| app.path().app_local_data_dir().ok()).unwrap_or_default();
        Self { store: Mutex::new(Store::load(home.join("phones.json"))), phones: Default::default(), control: Default::default(), hidden: Default::default(), shared: Default::default(), writing: Default::default(), home, folder }
    }

    /// Dónde se guardan los videos si no se dice otra cosa.
    pub fn media(&self, kind: &str) -> PathBuf {
        let own = self.folder.is_none().then(|| {
            let phones = self.phones.lock().unwrap();
            let paths = phones.values().next()?.app.path();
            match kind {
                "mp4" | "gif" => paths.video_dir().map(|v| v.join("MWAT")),
                "mcpb" => paths.download_dir(),
                _ => paths.picture_dir().map(|v| v.join("MWAT")),
            }.ok()
        });
        own.flatten().unwrap_or_else(|| self.home.join("files"))
    }

    /// Dónde se guardan las cookies sin caducidad de un teléfono.
    fn cookies(&self, id: &str) -> PathBuf {
        self.home.join("cookies").join(id).with_extension("bin")
    }

    /// Centros de los teléfonos abiertos.
    pub fn homes(&self) -> Vec<(i32, i32)> {
        self.phones.lock().unwrap().values().filter_map(|p| p.place.home()).collect()
    }

    pub fn open_phones(&self) -> Vec<Arc<Phone>> {
        self.phones.lock().unwrap().values().cloned().collect()
    }

    /// El usuario quiere que los teléfonos se muevan juntos.
    pub fn grouped(&self) -> bool {
        self.store.lock().unwrap().data.prefs["group"] == true
    }

    pub fn phone(&self, id: &str) -> Option<Arc<Phone>> {
        self.phones.lock().unwrap().get(id).cloned()
    }

    /// Si ese teléfono, o todos los abiertos, se están cerrando.
    fn leaving(&self, id: &str) -> bool {
        let phones = self.phones.lock().unwrap();
        let closing = |p: &Arc<Phone>| p.closing.load(SeqCst);
        phones.get(id).is_some_and(closing) || (!phones.is_empty() && phones.values().all(closing))
    }

    /// Escribe los cambios pendientes en disco.
    pub fn flush(&self) -> Result<()> {
        // De a uno: con dos a la vez, el más viejo podría ser el que quede.
        let _turn = self.writing.lock().unwrap();
        let pending = self.store.lock().unwrap().pending();
        let Some((path, bytes)) = pending else { return Ok(()) };
        store::write(path, &bytes).map_err(|e| {
            // Siguen pendientes: se reintenta en la próxima vuelta.
            self.store.lock().unwrap().edit(|_| ());
            format!("No se pudieron guardar los cambios: {e}")
        })
    }

    /// Lista que ven todos los teléfonos en su tarjeta de clones.
    pub fn list(&self) -> Value {
        let open = self.phones.lock().unwrap();
        let store = self.store.lock().unwrap();
        let item = |p: &Record| {
            json!({"id": p.id, "name": p.name, "tone": p.tone, "address": p.address, "open": open.contains_key(&p.id)})
        };
        store.data.phones.iter().map(item).collect()
    }
}

pub fn broadcast(app: &AppHandle) {
    let _ = app.emit("phones", app.state::<App>().list());
}

impl Phone {
    pub fn site(&self) -> Result<Webview> {
        self.app.get_webview(&format!("site-{}", self.id)).ok_or("El visor no está listo".into())
    }

    pub fn window(&self) -> Result<Window> {
        self.app.get_window(&format!("phone-{}", self.id)).ok_or("La ventana ya se cerró".into())
    }

    /// Usa la carpeta de datos alternativa, si la hay. En ese caso, de prueba, la ventana no
    /// quita el foco a lo que se esté haciendo.
    pub fn with_folder<'a>(&self, window: WebviewWindowBuilder<'a, Wry, AppHandle>) -> WebviewWindowBuilder<'a, Wry, AppHandle> {
        match &self.state().folder {
            Some(folder) => window.data_directory(folder.clone()).focused(std::env::var_os("MWAT_FOCUS").is_some()),
            None => window,
        }
    }

    /// Si aún no aparece la página con la que se abrió. Tampoco cuenta si no se pudo abrir.
    pub fn waiting_first(&self) -> bool {
        self.fresh.load(SeqCst) && !self.record().address.is_empty() && self.failure.lock().unwrap().is_empty()
    }

    pub fn state(&self) -> tauri::State<'_, App> {
        self.app.state()
    }

    pub fn record(&self) -> Record {
        self.state().store.lock().unwrap().find(&self.id).cloned().unwrap_or_default()
    }

    pub fn edit(&self, change: impl FnOnce(&mut Record)) {
        self.state().store.lock().unwrap().edit_phone(&self.id, change);
    }

    pub fn emit(&self, event: &str, payload: impl Serialize + Clone) {
        let _ = self.app.emit_to(format!("phone-{}", self.id), event, payload);
    }

    pub fn publish(&self, changes: Vec<Change>) {
        let to = format!("inspector-{}", self.id);
        for change in changes {
            let _ = match change {
                Change::Cleared => self.app.emit_to(to.as_str(), "cleared", ()),
                Change::Entry(e) => self.app.emit_to(to.as_str(), "net", e),
                Change::Console(c) => self.app.emit_to(to.as_str(), "console", c),
            };
        }
    }

    /// La página pregunta algo, o `null` si ya no.
    pub fn asks(&self, question: Value) {
        self.agent.asks(&question);
        self.film("dialog", json!({"question": question}));
        self.emit("dialog", question);
    }

    /// Responde a la pregunta que está a la vista.
    pub async fn reply(self: &Arc<Self>, reply: dialogs::Reply) -> Result<()> {
        let (tx, mut rx) = tauri::async_runtime::channel(1);
        let phone = self.clone();
        self.app
            .run_on_main_thread(move || {
                let result = dialogs::answer(&phone.id, &reply).map_err(text);
                phone.asks(dialogs::current(&phone.id));
                let _ = tx.try_send(result);
            })
            .map_err(text)?;
        rx.recv().await.unwrap_or_else(|| Err("El visor se cerró".into()))
    }

    /// Descarta el aviso que tenga abierto la página: mientras espera, no puede recargarse ni
    /// cambiar de dirección.
    pub fn dismiss_dialog(&self) {
        let id = self.id.clone();
        let _ = self.app.run_on_main_thread(move || drop(dialogs::dismiss(&id)));
    }

    /// Al abrirse, las DevTools borran `navigator.platform`.
    pub async fn restore_user_agent(&self) {
        let ua = self.user_agent.lock().unwrap().clone();
        if let (true, Ok(site)) = (ua.is_object(), self.site()) {
            let _ = cdp::call(&site, "Emulation.setUserAgentOverride", ua).await;
        }
    }

    pub fn watch(self: &Arc<Self>, path: PathBuf) -> Result<()> {
        let phone = Arc::downgrade(self);
        let watcher = watcher::watch(path.clone(), move || {
            if let Some((phone, site)) = phone.upgrade().and_then(|p| p.site().ok().map(|s| (p, s))) {
                phone.dismiss_dialog();
                tauri::async_runtime::block_on(async {
                    let _ = cdp::call(&site, "Page.reload", json!({"ignoreCache": true})).await;
                });
                phone.emit("auto-reloaded", ());
            }
        })
        .map_err(|e| format!("No se pudo vigilar la carpeta: {e}"))?;
        *self.watching.lock().unwrap() = Some((path, watcher));
        Ok(())
    }

    fn moved_to(&self, url: &Value) {
        let Some(url) = url.as_str().filter(|u| u.starts_with("http") && !session::is_blank(u)) else { return };
        self.edit(|r| r.address = url.into());
        self.emit("url", url);
        broadcast(&self.app);
    }

    fn on_cdp(self: &Arc<Self>, event: &str, p: Value) {
        let main_frame = self.main_frame.lock().unwrap().clone();
        let is_main = p["frameId"] == main_frame;
        match event {
            "Page.frameNavigated" => {
                let frame = &p["frame"];
                if frame["parentId"].is_null() {
                    let id = frame["id"].as_str().unwrap_or_default();
                    *self.main_frame.lock().unwrap() = id.into();
                    self.inspector.lock().unwrap().set_main_frame(id);
                    let failed = frame["unreachableUrl"].as_str().map(|url| (url.to_string(), self.failure.lock().unwrap().clone()));
                    if let Some((url, reason)) = &failed {
                        self.emit("unreachable", json!({"url": url, "reason": reason}));
                    }
                    self.moved_to(&frame["url"]);
                    self.agent.arrived(true, failed);
                    self.film("page", json!({}));
                    let real = frame["url"].as_str().is_some_and(|u| u.starts_with("http") && !session::is_blank(u));
                    if real && self.fresh.swap(false, SeqCst) {
                        // «Atrás» no debe volver a las páginas vacías del arranque.
                        self.later(|p| async move {
                            let _ = cdp::call(&p.site()?, "Page.resetNavigationHistory", json!({})).await;
                            Ok(())
                        });
                    }
                }
            }
            "Page.navigatedWithinDocument" if is_main => {
                self.moved_to(&p["url"]);
                self.agent.arrived(false, None);
            }
            "Page.frameStartedLoading" if is_main => {
                self.agent.loading(true);
                self.emit("loading", true);
            }
            "Page.frameStoppedLoading" if is_main => {
                self.agent.loading(false);
                self.emit("loading", false);
                self.later(|p| async move {
                    p.restore_user_agent().await;
                    Ok(())
                });
            }
            // También se cierra solo, por ejemplo al recargar.
            "Page.javascriptDialogClosed" => {
                dialogs::script_closed(&self.id);
                self.asks(dialogs::current(&self.id));
            }
            "Runtime.bindingCalled" => self.heard(&p),
            "Page.fileChooserOpened" => self.agent.chooser(&p),
            "Page.screencastFrame" => self.frame(&p),
            "Fetch.requestPaused" => self.later(|phone| async move {
                session::fulfill(&phone.site()?, &p).await;
                Ok(())
            }),
            _ => {
                if event == "Network.loadingFailed" && p["type"] == "Document" {
                    *self.failure.lock().unwrap() = p["errorText"].as_str().unwrap_or_default().into();
                }
                self.perf.lock().unwrap().handle(event, &p, &main_frame);
                let changes = self.inspector.lock().unwrap().handle(event, &p);
                self.agent.note(&changes);
                self.publish(changes);
            }
        }
    }

    fn later<F: std::future::Future<Output = Result<()>> + Send + 'static>(self: &Arc<Self>, work: impl FnOnce(Arc<Self>) -> F) {
        tauri::async_runtime::spawn(work(self.clone()));
    }

    /// Crea el sitio dentro de la ventana y devuelve lo que no se pudo copiar de la sesión.
    /// Termina cuando ya se escuchan los eventos: así no se pierde ninguno de la primera carga.
    pub async fn boot(self: &Arc<Self>) -> Result<Vec<String>> {
        if self.site().is_ok() {
            return Ok(vec![]);
        }
        let popup = Arc::downgrade(self);
        let label = format!("site-{}", self.id);
        let mut builder = WebviewBuilder::new(label, WebviewUrl::External("about:blank".parse().map_err(text)?))
            .devtools(true)
            .on_navigation(allowed)
            // Una pantalla de teléfono no tiene ventanas: los enlaces nuevos se abren aquí mismo.
            .on_new_window(move |url, _| {
                if let Some(site) = popup.upgrade().filter(|_| allowed(&url)).and_then(|p| p.site().ok()) {
                    let _ = site.navigate(url);
                }
                NewWindowResponse::Deny
            });
        if let Some(profile) = store::profile(&self.id)? {
            builder = builder.profile_identifier(profile);
        }
        if let Some(folder) = &self.state().folder {
            builder = builder.data_directory(folder.clone());
        }
        let site = self
            .window()?
            .add_child(builder, LogicalPosition::new(0, 0), LogicalSize::new(1, 1))
            .map_err(text)?;
        clip_site(&site, vec![], vec![])?;
        let phone = self.clone();
        cdp::subscribe(&site, EVENTS, move |event, p| phone.on_cdp(event, p)).map_err(text)?;
        cdp::trust_local(&site).map_err(text)?;
        site.with_webview(|wv| {
            // Tauri desactiva la ampliación con dos dedos, que un teléfono sí tiene.
            let settings = unsafe { wv.controller().CoreWebView2().and_then(|c| c.Settings()) };
            let _ = settings.and_then(|s| s.cast::<ICoreWebView2Settings5>()).and_then(|s| unsafe { s.SetIsPinchZoomEnabled(true) });
        })
        .map_err(text)?;
        let phone = self.clone();
        dialogs::listen(&site, self.id.clone(), move |question| phone.asks(question)).map_err(text)?;
        let phone = self.clone();
        keys::listen(&site, move |name| phone.emit("action", name)).map_err(text)?;
        for domain in ["Page", "Network", "Runtime", "Log"] {
            cdp::call(&site, &format!("{domain}.enable"), json!({})).await?;
        }
        self.mirror().await;
        // La primera petición llega antes que `Page.frameNavigated`: hay que conocer ya el marco.
        let tree = cdp::call(&site, "Page.getFrameTree", json!({})).await?;
        let frame = tree["frameTree"]["frame"]["id"].as_str().unwrap_or_default();
        *self.main_frame.lock().unwrap() = frame.into();
        self.inspector.lock().unwrap().set_main_frame(frame);
        let import = self.import.lock().unwrap().take();
        let lost = match import {
            Some(session) => session::import(&site, &self.id, session).await,
            None => {
                let saved = fs::read(self.state().cookies(&self.id)).ok().and_then(|b| vault::open(&b).ok());
                if let Some(cookies) = saved.and_then(|b| serde_json::from_slice(&b).ok()) {
                    session::write_cookies(&site, cookies).await;
                }
                vec![]
            }
        };
        *self.kept.lock().unwrap() = Some(vec![]);
        let phone = Arc::downgrade(self);
        tauri::async_runtime::spawn(async move {
            // El navegador no avisa cuando cambian. Guardarlas solo al cerrar las perdería si
            // se apaga el equipo con la app abierta.
            while let Some(phone) = phone.upgrade().filter(|p| p.site().is_ok()) {
                let _ = phone.keep_cookies().await;
                drop(phone);
                pause(4000).await;
            }
        });
        Ok(lost)
    }

    /// Guarda cifradas las cookies que el navegador olvida al cerrarse.
    async fn keep_cookies(&self) -> Result<()> {
        let cookies = session::temporary(&self.site()?).await?;
        let state = self.state();
        let mut kept = self.kept.lock().unwrap();
        // Un teléfono borrado no debe dejar nada en el disco.
        if kept.as_ref().is_none_or(|k| *k == cookies) || state.store.lock().unwrap().find(&self.id).is_none() {
            return Ok(());
        }
        let sealed = vault::seal(&serde_json::to_vec(&cookies).map_err(text)?).map_err(text)?;
        store::write(state.cookies(&self.id), &sealed).map_err(text)?;
        *kept = Some(cookies);
        Ok(())
    }

    /// Guarda la sesión y cierra la ventana, aunque el navegador no responda.
    fn close(self: &Arc<Self>) {
        if self.closing.swap(true, SeqCst) {
            return;
        }
        let (done, wait) = mpsc::channel();
        self.later(|phone| async move {
            // Un permiso dado «solo esta vez» no debe seguir ahí al volver a abrir.
            if let Ok(site) = phone.site() {
                permissions::end(&site, &phone.id);
            }
            let result = phone.keep_cookies().await;
            let _ = done.send(());
            result
        });
        let phone = self.clone();
        std::thread::spawn(move || {
            let _ = wait.recv_timeout(Duration::from_millis(800));
            if let Ok(window) = phone.window() {
                let _ = window.destroy();
            }
        });
    }
}

/// Pasa al frente con cualquier teléfono abierto. El permiso que cede otra copia del programa dura
/// menos de lo que tarda en crearse la ventana que lo necesita.
pub fn come_forward(app: &AppHandle) {
    let windows = app.windows();
    let main = windows.get(&format!("phone-{MAIN}"));
    let phone = main.or_else(|| windows.values().find(|w| w.label().starts_with("phone-")));
    if let Some(Ok(hwnd)) = phone.map(|w| w.hwnd()) {
        let _ = unsafe { SetForegroundWindow(hwnd) };
    }
}

/// Abre un teléfono o, si ya está abierto, lo trae al frente. Si se está cerrando, espera a que
/// termine; cuando con él termina también el programa, no vuelve. `quiet` no quita el foco a lo que
/// el usuario esté haciendo.
pub async fn open(app: &AppHandle, id: &str, import: Option<Session>, quiet: bool) -> Result<()> {
    let state = app.state::<App>();
    while state.leaving(id) {
        pause(20).await;
    }
    let record = state.store.lock().unwrap().find(id).cloned().ok_or("Ese teléfono ya no existe")?;
    let label = format!("phone-{id}");
    let phone = {
        let mut phones = state.phones.lock().unwrap();
        if phones.contains_key(id) {
            if let (Some(window), false) = (app.get_window(&label), quiet) {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
            return Ok(());
        }
        let phone = Arc::new(Phone {
            id: id.into(),
            app: app.clone(),
            place: Place::new(record.center),
            inspector: Default::default(),
            perf: Default::default(),
            user_agent: Default::default(),
            watching: Default::default(),
            agent: Default::default(),
            echo: Default::default(),
            import: Mutex::new(import),
            kept: Default::default(),
            main_frame: Default::default(),
            failure: Default::default(),
            fresh: AtomicBool::new(true),
            closing: Default::default(),
        });
        phones.insert(id.into(), phone.clone());
        phone
    };
    let mut tries = 0;
    let window = loop {
        let builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("phone.html".into()))
            .title(title(&record))
            .transparent(true)
            .decorations(false)
            .shadow(false)
            .resizable(false)
            .maximizable(false)
            .always_on_top(record.on_top)
            .focused(!quiet)
            .inner_size(400.0, 400.0)
            // Sin esto Windows no deja que la ventana, casi toda invisible, supere la pantalla.
            .max_inner_size(16000.0, 16000.0);
        match phone.with_folder(builder).build() {
            Ok(window) => break window,
            // Al reabrir la app enseguida, el navegador anterior aún retiene la carpeta de datos.
            Err(_) if tries < 20 => {
                tries += 1;
                pause(250).await;
            }
            Err(e) => {
                state.phones.lock().unwrap().remove(id);
                return Err(format!("No se pudo abrir la ventana: {e}"));
            }
        }
    };
    let hwnd = window.hwnd().map_err(text)?;
    shape::clip(hwnd, &[], &[]);
    let on_key = phone.clone();
    keys::listen(window.as_ref(), move |name| on_key.emit("action", name)).map_err(text)?;
    let (handle, hwnd) = (app.clone(), hwnd.0 as isize);
    window.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            phone.close();
        }
        WindowEvent::Moved(_) => {
            moved(&handle, &label);
            moved(&handle, &format!("site-{}", phone.id));
        }
        WindowEvent::Resized(_) => group::noticed(&phone),
        WindowEvent::Destroyed => {
            glass::forget(HWND(hwnd as _));
            dialogs::forget(&phone.id);
            closed(&handle, &phone.id);
        }
        _ => {}
    });
    broadcast(app);
    Ok(())
}

fn closed(app: &AppHandle, id: &str) {
    let state = app.state::<App>();
    let last = {
        let mut phones = state.phones.lock().unwrap();
        // El último sigue anotado, para que `open` no abra otro mientras el programa termina.
        let last = phones.len() == 1;
        if !last {
            phones.remove(id);
        }
        last
    };
    if last {
        return app.exit(0);
    }
    if let Some(window) = app.get_webview_window(&format!("inspector-{id}")) {
        let _ = window.close();
    }
    broadcast(app);
}

pub fn title(record: &Record) -> String {
    if record.id == MAIN && record.name == "Principal" { "MWAT".into() } else { format!("{} · MWAT", record.name) }
}

/// Borra los perfiles anotados. Lo que el navegador aún retenga queda para la próxima vez.
pub async fn empty_trash(app: &AppHandle) {
    let state = app.state::<App>();
    for _ in 0..12 {
        let trash = state.store.lock().unwrap().data.trash.clone();
        for id in &trash {
            let Ok(Some(profile)) = store::profile(id) else { continue };
            let clean = fs::remove_file(state.cookies(id)).map_or_else(|e| e.kind() == ErrorKind::NotFound, |()| true);
            if app.remove_profile(profile).await.is_ok() && clean {
                state.store.lock().unwrap().edit(|d| d.trash.retain(|t| t != id));
            }
        }
        if state.store.lock().unwrap().data.trash.is_empty() {
            break;
        }
        pause(500).await;
    }
    if let Err(e) = state.flush() {
        eprintln!("{e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_sitio_no_entra_en_la_interfaz() {
        assert!(allowed(&"https://ejemplo.com".parse().unwrap()));
        assert!(!allowed(&"http://tauri.localhost/phone.html".parse().unwrap()));
        assert!(!allowed(&"file:///C:/x".parse().unwrap()));
    }

    #[test]
    fn cada_comando_sabe_su_telefono() {
        assert_eq!(owner("phone-main"), Some("main"));
        assert_eq!(owner("inspector-0f8f"), Some("0f8f"));
        assert_eq!(owner("site-main"), None, "el sitio no puede llamar comandos");
        assert_eq!(owner("main"), None);
    }
}
