#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod address;
mod cdp;
mod devices;
mod inspector;
mod watcher;

use base64::Engine;
use devices::{Device, Os, DEVICES};
use inspector::{Change, Entry, Inspector};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Mutex;
use tauri::{
    webview::{NewWindowResponse, WebviewBuilder},
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, PhysicalPosition, PhysicalSize,
    Rect, State, Url, Webview, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_dialog::DialogExt;
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, RGN_AND, RGN_DIFF,
};

type Result<T> = std::result::Result<T, String>;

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
    "Log.entryAdded",
    "Page.frameNavigated",
    "Page.navigatedWithinDocument",
    "Page.frameStartedLoading",
    "Page.frameStoppedLoading",
];

#[derive(Default)]
struct App {
    inspector: Mutex<Inspector>,
    watcher: Mutex<Option<notify::RecommendedWatcher>>,
    main_frame: Mutex<String>,
    /// Último user agent simulado, para reponerlo cuando las DevTools lo pisan.
    user_agent: Mutex<Value>,
}

fn site(app: &AppHandle) -> Result<Webview> {
    app.get_webview("site").ok_or("El visor no está listo".into())
}

fn publish(app: &AppHandle, changes: Vec<Change>) {
    for change in changes {
        let _ = match change {
            Change::Cleared => app.emit_to("inspector", "cleared", ()),
            Change::Entry(e) => app.emit_to("inspector", "net", e),
            Change::Console(c) => app.emit_to("inspector", "console", c),
        };
    }
}

fn on_cdp_event(app: &AppHandle, event: &str, p: Value) {
    let state = app.state::<App>();
    let is_main = |id: &Value| *id == *state.main_frame.lock().unwrap();
    match event {
        "Page.frameNavigated" => {
            let frame = &p["frame"];
            if frame["parentId"].is_null() {
                let id = frame["id"].as_str().unwrap_or_default();
                *state.main_frame.lock().unwrap() = id.to_string();
                state.inspector.lock().unwrap().set_main_frame(id);
                let _ = app.emit_to("main", "url", &frame["url"]);
            }
        }
        "Page.navigatedWithinDocument" if is_main(&p["frameId"]) => {
            let _ = app.emit_to("main", "url", &p["url"]);
        }
        "Page.frameStartedLoading" if is_main(&p["frameId"]) => {
            let _ = app.emit_to("main", "loading", true);
        }
        "Page.frameStoppedLoading" if is_main(&p["frameId"]) => {
            let _ = app.emit_to("main", "loading", false);
            tauri::async_runtime::spawn(restore_user_agent(app.clone()));
        }
        _ => {
            let changes = state.inspector.lock().unwrap().handle(event, &p);
            publish(app, changes);
        }
    }
}

/// Al abrirse, las DevTools (también con F12) borran `navigator.platform`.
async fn restore_user_agent(app: AppHandle) {
    let ua = app.state::<App>().user_agent.lock().unwrap().clone();
    if let (true, Ok(site)) = (ua.is_object(), site(&app)) {
        let _ = cdp::call(&site, "Emulation.setUserAgentOverride", ua).await;
    }
}

#[tauri::command]
fn devices() -> &'static [Device] {
    DEVICES
}

/// Rectángulo en píxeles físicos, con radio de esquina.
#[derive(Deserialize, Clone, Copy)]
struct Area {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    r: i32,
}

/// Dónde va el sitio en la ventana y qué parte se ve. Todo menos `area` es relativo a `area`.
#[derive(Deserialize)]
struct Placement {
    area: Area,
    /// Pantalla del teléfono, con sus esquinas redondeadas.
    clip: Area,
    /// Parte visible de la zona de trabajo cuando el teléfono no cabe entero.
    visible: Area,
    /// Zonas transparentes: isla dinámica o cámara.
    holes: Vec<Area>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct View {
    width: u32,
    height: u32,
    screen_width: u32,
    screen_height: u32,
    dpr: f64,
    zoom: f64,
    landscape: bool,
    os: String,
    model: String,
    /// Márgenes seguros: arriba, derecha, abajo, izquierda.
    insets: [u32; 4],
}

fn place(site: &Webview, p: Placement) -> tauri::Result<()> {
    site.set_bounds(Rect {
        position: PhysicalPosition::new(p.area.x, p.area.y).into(),
        size: PhysicalSize::new(p.area.w.max(1) as u32, p.area.h.max(1) as u32).into(),
    })?;
    site.with_webview(move |wv| unsafe {
        let mut hwnd = Default::default();
        if wv.controller().ParentWindow(&mut hwnd).is_err() {
            return;
        }
        // Las regiones excluyen el borde inferior derecho, de ahí el +1.
        let shape = |a: Area| {
            CreateRoundRectRgn(a.x, a.y, a.x + a.w + 1, a.y + a.h + 1, a.r * 2, a.r * 2)
        };
        let region = shape(p.clip);
        let cuts = p.holes.into_iter().map(|h| (h, RGN_DIFF));
        for (area, mode) in cuts.chain([(p.visible, RGN_AND)]) {
            let other = shape(area);
            CombineRgn(Some(region), Some(region), Some(other), mode);
            let _ = DeleteObject(other.into());
        }
        // Windows pasa a ser dueño de la región: no se libera aquí.
        SetWindowRgn(hwnd, Some(region), true);
    })
}

#[tauri::command]
async fn place_site(app: AppHandle, placement: Placement) -> Result<()> {
    place(&site(&app)?, placement).map_err(|e| e.to_string())
}

#[tauri::command]
async fn apply_view(app: AppHandle, view: View) -> Result<()> {
    let site = site(&app)?;
    let (kind, angle) = if view.landscape {
        ("landscapePrimary", 90)
    } else {
        ("portraitPrimary", 0)
    };
    cdp::call(
        &site,
        "Emulation.setDeviceMetricsOverride",
        json!({
            "width": view.width, "height": view.height, "deviceScaleFactor": view.dpr,
            "mobile": true, "scale": view.zoom,
            "screenWidth": view.screen_width, "screenHeight": view.screen_height,
            "screenOrientation": {"type": kind, "angle": angle},
        }),
    )
    .await?;
    let [top, right, bottom, left] = view.insets;
    // Método experimental: si falta, solo se pierden los env(safe-area-inset-*).
    let _ = cdp::call(
        &site,
        "Emulation.setSafeAreaInsetsOverride",
        json!({"insets": {"top": top, "right": right, "bottom": bottom, "left": left}}),
    )
    .await;
    cdp::call(&site, "Emulation.setTouchEmulationEnabled", json!({"enabled": true, "maxTouchPoints": 5})).await?;
    cdp::call(&site, "Emulation.setEmitTouchEventsForMouse", json!({"enabled": true, "configuration": "mobile"})).await?;

    let os = match view.os.as_str() {
        "ios" => Os::Ios,
        "ipados" => Os::Ipados,
        _ => Os::Android,
    };
    let version = tauri::webview_version().unwrap_or_default();
    let major = version.split('.').next().unwrap_or("0").to_string();
    let mut ua = json!({"userAgent": devices::user_agent(os, &major)});
    match os {
        Os::Ios => ua["platform"] = "iPhone".into(),
        Os::Ipados => ua["platform"] = "MacIntel".into(),
        Os::Android => {
            ua["platform"] = "Linux armv81".into();
            ua["userAgentMetadata"] = json!({
                "platform": "Android", "platformVersion": "15.0.0", "architecture": "",
                "model": view.model, "mobile": true,
                "brands": [
                    {"brand": "Chromium", "version": major},
                    {"brand": "Google Chrome", "version": major},
                    {"brand": "Not_A Brand", "version": "24"},
                ],
            });
        }
    }
    *app.state::<App>().user_agent.lock().unwrap() = ua;
    restore_user_agent(app).await;
    Ok(())
}

#[tauri::command]
async fn navigate(app: AppHandle, address: String) -> Result<String> {
    let url = address::normalize(&address)?;
    site(&app)?.navigate(url.clone()).map_err(|e| e.to_string())?;
    Ok(url.into())
}

#[tauri::command]
async fn history_go(app: AppHandle, delta: i64) -> Result<()> {
    let site = site(&app)?;
    let history = cdp::call(&site, "Page.getNavigationHistory", json!({})).await?;
    let index = history["currentIndex"].as_i64().unwrap_or(0) + delta;
    let Some(entry) = usize::try_from(index).ok().and_then(|i| history["entries"].get(i)) else {
        return Ok(());
    };
    // La primera entrada es la página vacía con la que arranca el visor.
    if entry["url"] == "about:blank" {
        return Ok(());
    }
    cdp::call(&site, "Page.navigateToHistoryEntry", json!({"entryId": entry["id"]})).await?;
    Ok(())
}

#[tauri::command]
async fn reload(app: AppHandle, hard: bool) -> Result<()> {
    cdp::call(&site(&app)?, "Page.reload", json!({"ignoreCache": hard})).await?;
    Ok(())
}

#[tauri::command]
async fn show_site(app: AppHandle, visible: bool) -> Result<()> {
    let site = site(&app)?;
    if visible { site.show() } else { site.hide() }.map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_network(app: AppHandle, profile: String) -> Result<()> {
    // Latencia en ms y velocidades en kbit/s, según los perfiles de Chrome DevTools.
    let (offline, latency, down, up) = match profile.as_str() {
        "offline" => (true, 0, 0.0, 0.0),
        "slow3g" => (false, 2000, 400.0, 400.0),
        "4g" => (false, 165, 8100.0, 1350.0),
        _ => (false, 0, -1.0, -1.0),
    };
    let bytes = |kbit: f64| if kbit < 0.0 { -1.0 } else { kbit * 1000.0 / 8.0 };
    cdp::call(
        &site(&app)?,
        "Network.emulateNetworkConditions",
        json!({"offline": offline, "latency": latency,
               "downloadThroughput": bytes(down), "uploadThroughput": bytes(up)}),
    )
    .await?;
    Ok(())
}

#[tauri::command]
async fn capture(app: AppHandle) -> Result<Value> {
    let shot = cdp::call(&site(&app)?, "Page.captureScreenshot", json!({"format": "png"})).await?;
    Ok(shot["data"].clone())
}

#[tauri::command]
async fn save_png(app: AppHandle, data: String, name: String) -> Result<Option<String>> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|e| e.to_string())?;
    let mut dialog = app.dialog().file().add_filter("PNG", &["png"]).set_file_name(name);
    if let Some(window) = app.get_window("main") {
        dialog = dialog.set_parent(&window);
    }
    let Some(file) = dialog.blocking_save_file() else {
        return Ok(None);
    };
    let path = file.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, bytes).map_err(|e| format!("No se pudo guardar: {e}"))?;
    Ok(Some(path.display().to_string()))
}

fn start_watching(app: &AppHandle, path: std::path::PathBuf) -> Result<()> {
    let handle = app.clone();
    let watcher = watcher::watch(path, move || {
        if let Ok(site) = site(&handle) {
            tauri::async_runtime::block_on(async {
                let _ = cdp::call(&site, "Page.reload", json!({"ignoreCache": true})).await;
            });
            let _ = handle.emit_to("main", "auto-reloaded", ());
        }
    })
    .map_err(|e| format!("No se pudo vigilar la carpeta: {e}"))?;
    *app.state::<App>().watcher.lock().unwrap() = Some(watcher);
    Ok(())
}

#[tauri::command]
async fn watch_pick(app: AppHandle) -> Result<Option<String>> {
    let mut dialog = app.dialog().file();
    if let Some(window) = app.get_window("main") {
        dialog = dialog.set_parent(&window);
    }
    let Some(folder) = dialog.blocking_pick_folder() else {
        return Ok(None);
    };
    let path = folder.into_path().map_err(|e| e.to_string())?;
    start_watching(&app, path.clone())?;
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
fn watch_stop(state: State<App>) {
    *state.watcher.lock().unwrap() = None;
}

#[tauri::command]
async fn open_inspector(app: AppHandle) -> Result<()> {
    if let Some(window) = app.get_webview_window("inspector") {
        let _ = window.unminimize();
        return window.set_focus().map_err(|e| e.to_string());
    }
    WebviewWindowBuilder::new(&app, "inspector", WebviewUrl::App("inspector.html".into()))
        .title("Inspector · MovilView")
        .inner_size(920.0, 620.0)
        .min_inner_size(560.0, 360.0)
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
async fn open_devtools(app: AppHandle) -> Result<()> {
    site(&app)?.open_devtools();
    // No hay aviso de cuándo terminan de cargar, así que se insiste unos segundos.
    std::thread::spawn(move || {
        for _ in 0..5 {
            std::thread::sleep(std::time::Duration::from_secs(1));
            tauri::async_runtime::block_on(restore_user_agent(app.clone()));
        }
    });
    Ok(())
}

#[tauri::command]
fn inspector_snapshot(state: State<App>) -> Value {
    let i = state.inspector.lock().unwrap();
    json!({"entries": i.entries, "console": i.console, "preserve": i.preserve})
}

#[tauri::command]
fn inspector_clear(app: AppHandle, state: State<App>) {
    state.inspector.lock().unwrap().clear();
    publish(&app, vec![Change::Cleared]);
}

#[tauri::command]
async fn inspector_options(app: AppHandle, preserve: Option<bool>, on_top: Option<bool>) -> Result<()> {
    if let Some(preserve) = preserve {
        app.state::<App>().inspector.lock().unwrap().preserve = preserve;
    }
    if let (Some(on_top), Some(window)) = (on_top, app.get_webview_window("inspector")) {
        window.set_always_on_top(on_top).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn entry(app: &AppHandle, key: u64) -> Result<Entry> {
    let state = app.state::<App>();
    let inspector = state.inspector.lock().unwrap();
    inspector.find(key).cloned().ok_or("La petición ya no está en la lista".into())
}

#[tauri::command]
async fn response_body(app: AppHandle, key: u64) -> Result<Value> {
    let id = entry(&app, key)?.request_id;
    cdp::call(&site(&app)?, "Network.getResponseBody", json!({"requestId": id})).await
}

async fn with_body(app: &AppHandle, key: u64) -> Result<Entry> {
    let mut e = entry(app, key)?;
    if e.has_body && e.post_data.is_none() {
        let params = json!({"requestId": e.request_id});
        let body = cdp::call(&site(app)?, "Network.getRequestPostData", params).await?;
        e.post_data = body["postData"].as_str().map(Into::into);
    }
    Ok(e)
}

#[tauri::command]
async fn request_body(app: AppHandle, key: u64) -> Result<Option<String>> {
    Ok(with_body(&app, key).await?.post_data)
}

#[tauri::command]
async fn as_curl(app: AppHandle, key: u64) -> Result<String> {
    Ok(inspector::curl(&with_body(&app, key).await?))
}

async fn run_js(app: &AppHandle, code: &str, by_value: bool) -> Result<Value> {
    cdp::call(
        &site(app)?,
        "Runtime.evaluate",
        json!({"expression": code, "replMode": !by_value, "awaitPromise": true, "userGesture": true,
               "generatePreview": !by_value, "returnByValue": by_value}),
    )
    .await
}

#[tauri::command]
async fn evaluate(app: AppHandle, code: String) -> Result<()> {
    let log = |level: &str, item: Value| {
        let change = app.state::<App>().inspector.lock().unwrap().log(level, item);
        publish(&app, vec![change]);
    };
    log("input", json!({"text": code}));
    let result = run_js(&app, &code, false).await?;
    match result.get("exceptionDetails") {
        Some(d) => {
            let message = d["exception"]["description"].as_str().or(d["text"].as_str());
            log("error", json!({"text": message.unwrap_or("Error")}));
        }
        None => log("result", json!({"args": [result["result"]]})),
    }
    Ok(())
}

#[tauri::command]
async fn storage(app: AppHandle) -> Result<Value> {
    let cookies = cdp::call(&site(&app)?, "Network.getCookies", json!({})).await?;
    let read = |name: &str| {
        format!("(() => {{ try {{ return Object.entries({name}) }} catch {{ return [] }} }})()")
    };
    let local = run_js(&app, &read("localStorage"), true).await?;
    let session = run_js(&app, &read("sessionStorage"), true).await?;
    Ok(json!({
        "cookies": cookies["cookies"],
        "local": local["result"]["value"],
        "session": session["result"]["value"],
    }))
}

/// El sitio puede ir a cualquier parte salvo a la interfaz de la propia app.
fn allowed(url: &Url) -> bool {
    match url.scheme() {
        "http" | "https" => !matches!(
            url.host_str(),
            Some("tauri.localhost" | "ipc.localhost" | "asset.localhost")
        ),
        "about" | "blob" | "data" => true,
        _ => false,
    }
}

fn setup(app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle().clone();
    let mut size = LogicalSize::<f64>::new(860.0, 940.0);
    if let Ok(Some(monitor)) = app.primary_monitor() {
        let screen = monitor.size().to_logical::<f64>(monitor.scale_factor());
        size.height = size.height.min(screen.height - 90.0);
    }
    let main = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("MovilView")
        .inner_size(size.width, size.height)
        .min_inner_size(640.0, 520.0)
        .center()
        .build()?;
    let exit = handle.clone();
    main.on_window_event(move |event| {
        if let WindowEvent::Destroyed = event {
            exit.exit(0);
        }
    });

    let popup = handle.clone();
    let builder = WebviewBuilder::new("site", WebviewUrl::External("about:blank".parse()?))
        .devtools(true)
        .on_navigation(allowed)
        // Una pantalla de teléfono no tiene ventanas: los enlaces nuevos se abren aquí mismo.
        .on_new_window(move |url, _| {
            if allowed(&url) {
                if let Ok(site) = site(&popup) {
                    let _ = site.navigate(url);
                }
            }
            NewWindowResponse::Deny
        });
    let window = app.get_window("main").ok_or("sin ventana principal")?;
    let site = window.add_child(builder, LogicalPosition::new(0, 0), LogicalSize::new(1, 1))?;
    site.hide()?;

    let events = handle.clone();
    cdp::subscribe(&site, EVENTS, move |event, p| on_cdp_event(&events, event, p))?;
    tauri::async_runtime::spawn(async move {
        for domain in ["Page", "Network", "Runtime", "Log"] {
            if let Err(e) = cdp::call(&site, &format!("{domain}.enable"), json!({})).await {
                eprintln!("{e}");
            }
        }
    });
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(App::default())
        .invoke_handler(tauri::generate_handler![
            devices, place_site, apply_view, navigate, history_go, reload, show_site, set_network, capture,
            save_png, watch_pick, watch_stop, open_inspector, open_devtools, inspector_snapshot,
            inspector_clear, inspector_options, response_body, request_body, as_curl, evaluate,
            storage
        ])
        .setup(setup)
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar MovilView");
}

#[cfg(test)]
mod tests {
    use super::allowed;

    #[test]
    fn el_sitio_no_entra_en_la_interfaz() {
        assert!(allowed(&"https://ejemplo.com".parse().unwrap()));
        assert!(!allowed(&"http://tauri.localhost/index.html".parse().unwrap()));
        assert!(!allowed(&"file:///C:/x".parse().unwrap()));
    }
}
