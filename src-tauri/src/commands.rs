//! Lo que la interfaz puede pedir. Cada comando debe declararse también en `build.rs` y en
//! `capabilities/`.
use crate::{
    address,
    agent::film::{self, Cut, Film},
    cdp, connect,
    devices::{self, Os, DEVICES},
    dialogs::{self, Reply},
    glass, group,
    inspector::{self, Change, Entry},
    instance::{broadcast, clip_site, complain, empty_trash, moved, open, title, App, Me, Phone},
    keys, permissions,
    place::{work_area, Point},
    session,
    shape::{self, Area},
    store::{self, Record, MAIN},
    wsl, Result,
};
use base64::Engine;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{atomic::Ordering::SeqCst, Arc},
    time::Duration,
};
use tauri::{
    ipc::{InvokeBody, Request, Response},
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Rect, WebviewUrl,
    WebviewWindowBuilder, WindowEvent,
};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller3;
use windows::{core::Interface, Win32::Foundation::HWND};

/// Separación entre un teléfono y el clon que se abre al lado.
const GAP: i32 = 44;

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

// --- Arranque y ventana ------------------------------------------------------

#[tauri::command]
pub async fn boot(me: Me) -> Result<Value> {
    let lost = match me.boot().await {
        Ok(lost) => lost,
        Err(e) => {
            // Sin sitio no hay nada que mostrar, y la ventana aún es invisible.
            complain(e.clone()).await;
            me.window()?.close().map_err(text)?;
            return Err(e);
        }
    };
    let state = me.state();
    let prefs = state.store.lock().unwrap().data.prefs.clone();
    let watching = me.watching.lock().unwrap().as_ref().map(|(path, _)| path.display().to_string());
    Ok(json!({
        "id": me.id, "record": me.record(), "phones": state.list(), "prefs": prefs,
        "devices": DEVICES, "glass": glass::enabled(), "lost": lost, "watching": watching, "stopped": state.control.is_stopped(),
        "shared": state.shared.load(SeqCst), "version": me.app.package_info().version.to_string(),
    }))
}

/// Área útil de la pantalla donde está el teléfono, en píxeles físicos.
#[tauri::command]
pub fn screen(me: Me) -> Area {
    work_area(me.place.home().unwrap_or_default())
}

/// Todo en píxeles físicos y relativo a la ventana, salvo los recortes del sitio.
#[derive(Deserialize)]
pub struct Layout {
    size: Point,
    /// Centro del teléfono.
    center: Point,
    /// Zona que debe caber en la pantalla.
    bounds: Area,
    show: Vec<Area>,
    panes: Vec<glass::Zone>,
    dark: bool,
    /// Duración del fundido del cristal nuevo.
    ms: u32,
    slide: bool,
    site: Area,
    /// Parte visible del sitio, relativa a `site`. Sin ella no se ve.
    clip: Option<Area>,
    /// Isla dinámica o cámara.
    holes: Vec<Area>,
}

// Los comandos que no son `async` corren en el hilo principal, que es donde vive el cristal.
#[tauri::command]
pub fn arrange(me: Me, layout: Layout) -> Result<()> {
    let hwnd = me.window()?.hwnd().map_err(text)?;
    me.place.arrange(hwnd, layout.size, layout.center, layout.bounds, layout.slide);
    shape::clip(hwnd, &layout.show, &[]);
    if glass::set(hwnd, &layout.panes, layout.dark, layout.ms) {
        let _ = me.app.emit("glass", false);
    }
    let (site, a) = (me.site()?, layout.site);
    site.set_bounds(Rect {
        position: PhysicalPosition::new(a.x, a.y).into(),
        size: PhysicalSize::new(a.w.max(1) as u32, a.h.max(1) as u32).into(),
    })
    .map_err(text)?;
    clip_site(&site, layout.clip.into_iter().collect(), layout.holes)
}

/// Desvanece el cristal que no esté en `keep`, a la vez que la interfaz.
#[tauri::command]
pub fn dissolve(me: Me, keep: Vec<String>, ms: u32) -> Result<()> {
    glass::leave(me.window()?.hwnd().map_err(text)?, &keep, ms);
    Ok(())
}

#[tauri::command]
pub fn drag(me: Me) -> Result<()> {
    let hwnd = me.window()?.hwnd().map_err(text)?;
    let state = me.state();
    let others: Vec<_> = if state.grouped() { state.open_phones().into_iter().filter(|p| p.id != me.id).collect() } else { vec![] };
    let (others, windows): (Vec<_>, Vec<_>) = others.into_iter().filter_map(|p| {
        let window = p.window().ok().filter(|w| !w.is_minimized().unwrap_or(false))?;
        let at = (window.hwnd().ok()?, p.place.clone());
        Some((p, at))
    }).unzip();
    let phones: Vec<_> = std::iter::once(me.clone()).chain(others).collect();
    me.place.drag(hwnd, windows, move |homes| {
        for (phone, home) in phones.iter().zip(homes) {
            phone.edit(|r| r.center = Some(home));
            phone.emit("moved", false);
        }
    });
    Ok(())
}

/// Pone en fila los teléfonos abiertos. Con `fit`, tan grandes como quepan.
#[tauri::command]
pub async fn group_align(me: Me, fit: bool) -> Result<()> {
    group::align(&me, fit).await.map(drop)
}

/// Agranda o achica a la vez todos los teléfonos, en pasos de 10 %.
#[tauri::command]
pub async fn group_zoom(me: Me, step: f64) -> Result<()> {
    group::zoom(&me.app, &me.id, |z| ((z + step * 0.1) * 10.0).round() / 10.0).await
}

/// Hace que los teléfonos compartan toques y texto, o que dejen de hacerlo.
#[tauri::command]
pub async fn share(app: AppHandle, on: bool) {
    crate::agent::mirror::share(&app, on);
}

#[tauri::command]
pub async fn group_minimize(app: AppHandle) {
    group::minimize(&app);
}

/// Da el teclado al sitio o a la interfaz.
#[tauri::command]
pub fn focus(me: Me, site: bool) -> Result<()> {
    let label = format!("{}-{}", if site { "site" } else { "phone" }, me.id);
    me.app.get_webview(&label).ok_or("sin visor")?.set_focus().map_err(text)
}

/// Respuesta a lo que pregunta la página.
#[tauri::command]
pub fn answer_dialog(me: Me, reply: Reply) -> Result<()> {
    let asked = dialogs::current(&me.id);
    dialogs::answer(&me.id, &reply).map_err(text)?;
    me.share_reply(&asked, &reply);
    me.asks(dialogs::current(&me.id));
    Ok(())
}

// --- Permisos ----------------------------------------------------------------

/// Lo decidido para el sitio abierto. Lo que no aparece, se pregunta.
#[tauri::command]
pub async fn permissions(me: Me) -> Result<Value> {
    let origin = permissions::origin(&me.record().address);
    let mut list = permissions::list(&me.site()?, &me.id).await?;
    list.retain(|d| Some(&d.origin) == origin.as_ref());
    Ok(json!({"origin": origin, "decisions": list}))
}

/// `state` es `ask`, `allow` o `block`.
#[tauri::command]
pub async fn set_permission(me: Me, kind: String, state: String) -> Result<()> {
    let origin = permissions::origin(&me.record().address).ok_or("Abre primero una página")?;
    permissions::set(&me.site()?, &me.id, &kind, &origin, &state).await
}

/// De dónde sale la ubicación que recibe la página.
#[derive(Deserialize)]
#[serde(tag = "mode", rename_all = "lowercase")]
pub enum Gps {
    /// La de este equipo.
    Real,
    Fixed { latitude: f64, longitude: f64 },
    /// Con permiso, pero sin señal.
    Off,
}

#[tauri::command]
pub async fn set_location(me: Me, gps: Gps) -> Result<()> {
    let (method, params) = match gps {
        Gps::Real => ("Emulation.clearGeolocationOverride", json!({})),
        Gps::Fixed { latitude, longitude } => ("Emulation.setGeolocationOverride", json!({"latitude": latitude, "longitude": longitude, "accuracy": 10})),
        Gps::Off => ("Emulation.setGeolocationOverride", json!({})),
    };
    cdp::call(&me.site()?, method, params).await?;
    Ok(())
}

/// Hasta dónde se desplazó la página. Con `to`, la devuelve ahí: al cambiar la densidad, el navegador
/// conserva los píxeles de la pantalla y no los de la página, que salta a otro lugar.
#[tauri::command]
pub async fn scrolled(me: Me, to: Option<[f64; 2]>) -> Result<Value> {
    let code = match to {
        Some([x, y]) => format!("{{ const go = () => scrollTo({{ left: {x}, top: {y}, behavior: 'instant' }}); go(); requestAnimationFrame(go); }}"),
        None => "[scrollX, scrollY]".into(),
    };
    let out = cdp::call(&me.site()?, "Runtime.evaluate", json!({"expression": code, "returnByValue": true})).await?;
    Ok(out["result"]["value"].clone())
}

/// Densidad a la que se dibuja el sitio. Sin ella, la del monitor.
#[tauri::command]
pub fn density(me: Me, scale: Option<f64>) -> Result<()> {
    let monitor = me.window()?.scale_factor().map_err(text)?;
    *me.agent.reel.sharp.lock().unwrap() = scale.unwrap_or(monitor);
    me.site()?
        .with_webview(move |wv| {
            let set = || -> windows::core::Result<()> {
                let c = wv.controller().cast::<ICoreWebView2Controller3>()?;
                unsafe {
                    c.SetShouldDetectMonitorScaleChanges(scale.is_none())?;
                    c.SetRasterizationScale(scale.unwrap_or(monitor))
                }
            };
            if let Err(e) = set() {
                eprintln!("densidad: {e}");
            }
        })
        .map_err(text)
}

// --- Grabar ------------------------------------------------------------------

/// El próximo cuadro de la grabación, para mostrarla en vivo. Vacío si no llega ninguno.
#[tauri::command]
pub async fn live(me: Me) -> Response {
    let mut newest = me.agent.reel.newest.subscribe();
    let shown = me.agent.reel.shown.load(SeqCst);
    let wait = newest.wait_for(|n| n.as_ref().is_some_and(|n| n.0 != shown));
    let next = tokio::time::timeout(Duration::from_millis(500), wait).await;
    let Ok(Ok(next)) = next else { return Response::new(vec![]) };
    let Some((number, picture)) = next.clone() else { return Response::new(vec![]) };
    me.agent.reel.shown.store(number, SeqCst);
    Response::new(picture.to_vec())
}

/// Dedos del usuario sobre la copia en vivo, en píxeles CSS del sitio.
#[tauri::command]
pub async fn finger(me: Me, kind: String, points: Vec<(f64, f64)>) -> Result<()> {
    if !matches!(kind.as_str(), "touchStart" | "touchMove" | "touchEnd" | "touchCancel") {
        return Err("gesto desconocido".into());
    }
    me.touch(&kind, &points).await
}

#[tauri::command]
pub async fn wheel(me: Me, x: f64, y: f64, dx: f64, dy: f64) -> Result<()> {
    let turn = json!({"type": "mouseWheel", "x": x, "y": y, "deltaX": dx, "deltaY": dy});
    cdp::call(&me.site()?, "Input.dispatchMouseEvent", turn).await.map(drop)
}

/// La interfaz anota lo que solo ella sabe, como el aspecto del teléfono.
#[tauri::command]
pub fn film_note(me: Me, kind: String, event: Value) {
    me.film(&kind, event);
}

fn film(me: &Me) -> Result<Arc<Film>> {
    me.state().control.film().ok_or("No hay ninguna grabación".into())
}

#[tauri::command]
pub fn film_script(me: Me) -> Result<Value> {
    Ok(film(&me)?.script())
}

#[tauri::command]
pub async fn film_frame(me: Me, n: usize) -> Result<Response> {
    Ok(Response::new(film(&me)?.picture(n)?))
}

/// Un trozo del archivo que se está montando; la cabecera `x-file` dice de cuál.
#[tauri::command]
pub async fn film_write(me: Me, request: Request<'_>) -> Result<()> {
    let name = request.headers().get("x-file").and_then(|h| h.to_str().ok()).unwrap_or_default();
    match request.body() {
        InvokeBody::Raw(data) => film(&me)?.write(name, data),
        InvokeBody::Json(_) => Err("se esperaban bytes".into()),
    }
}

#[tauri::command]
pub fn film_progress(me: Me, done: f64) -> Result<()> {
    film(&me)?.progress.send_replace(done);
    Ok(())
}

/// Monta la última grabación a gusto del usuario y la guarda en su carpeta de videos.
#[tauri::command]
pub async fn film_export(me: Me, options: Value) -> Result<()> {
    let film = film(&me)?;
    let file = film::destination(&me).await?;
    film::produce(&film, &me, file, options, |_| {}).await.map(drop)
}

/// Muestra en su carpeta el último video guardado.
#[tauri::command]
pub fn film_reveal(me: Me) -> Result<()> {
    if let Some(file) = film(&me)?.saved.lock().unwrap().as_deref() {
        connect::show(file);
    }
    Ok(())
}

/// El usuario empieza o termina de grabar lo que hace con sus manos.
#[tauri::command]
pub async fn record(me: Me, on: bool) -> Result<()> {
    if !on {
        film::cut(&me.app, Cut::Keep).await;
        return Ok(());
    }
    if me.state().control.film().is_some_and(|f| f.rolling()) {
        return Err("Ya hay una grabación en curso".into());
    }
    me.wake().await;
    film::roll(&me.app, film::fresh(true, vec![])?, "1", &[me.clone()]).await.map_err(|_| "No se pudo grabar esta página. Recárgala y prueba otra vez.".into())
}

// --- Programas de IA ---------------------------------------------------------

/// Detiene a la IA hasta que el usuario la deje seguir. Lo que estuviera grabando se conserva.
#[tauri::command]
pub async fn agent_stop(app: AppHandle, on: bool) {
    let control = &app.state::<App>().control;
    control.stop(on);
    let _ = app.emit("agent-stopped", on);
    if on && control.film().is_some_and(|f| f.rolling() && !f.by_hand) {
        film::cut(&app, Cut::Spare).await;
    }
}

#[tauri::command]
pub async fn connect_status() -> Result<Value> {
    connect::status()
}

#[tauri::command]
pub async fn connect_code(on: bool) -> Result<Value> {
    tauri::async_runtime::spawn_blocking(move || connect::claude_code(on)).await.map_err(text)??;
    connect::status()
}

/// El Claude Code de cada Linux de este equipo. Con `name`, antes lo conecta o lo desconecta.
#[tauri::command]
pub async fn connect_wsl(name: Option<String>, on: bool) -> Result<Vec<(String, bool)>> {
    let work = move || {
        if let Some(name) = name {
            wsl::connect(&name, on)?;
        }
        Ok(wsl::found())
    };
    tauri::async_runtime::spawn_blocking(work).await.map_err(text)?
}

/// Deja la extensión de Claude Desktop en Descargas y la muestra.
#[tauri::command]
pub async fn connect_desktop(app: AppHandle) -> Result<()> {
    let folder = app.state::<App>().media("mcpb");
    std::fs::create_dir_all(&folder).map_err(text)?;
    connect::show(&connect::extension(&folder)?);
    Ok(())
}

// --- Sitio -------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    width: u32,
    height: u32,
    screen_width: u32,
    screen_height: u32,
    dpr: f64,
    zoom: f64,
    landscape: bool,
    dark: bool,
    os: String,
    model: String,
    /// Márgenes seguros: arriba, derecha, abajo, izquierda.
    insets: [u32; 4],
}

#[tauri::command]
pub async fn apply_view(me: Me, view: View) -> Result<()> {
    let site = me.site()?;
    let (kind, angle) = if view.landscape { ("landscapePrimary", 90) } else { ("portraitPrimary", 0) };
    let metrics = json!({
        "width": view.width, "height": view.height, "deviceScaleFactor": view.dpr,
        "mobile": true, "scale": view.zoom,
        "screenWidth": view.screen_width, "screenHeight": view.screen_height,
        "screenOrientation": {"type": kind, "angle": angle},
    });
    me.agent.measured(view.zoom, &metrics);
    cdp::call(&site, "Emulation.setDeviceMetricsOverride", metrics).await?;
    let [top, right, bottom, left] = view.insets;
    let insets = json!({"insets": {"top": top, "right": right, "bottom": bottom, "left": left}});
    // Método experimental: si falta, solo se pierden los env(safe-area-inset-*).
    let _ = cdp::call(&site, "Emulation.setSafeAreaInsetsOverride", insets).await;
    cdp::call(&site, "Emulation.setTouchEmulationEnabled", json!({"enabled": true, "maxTouchPoints": 5})).await?;
    cdp::call(&site, "Emulation.setEmitTouchEventsForMouse", json!({"enabled": true, "configuration": "mobile"})).await?;
    let scheme = json!({"name": "prefers-color-scheme", "value": if view.dark { "dark" } else { "light" }});
    cdp::call(&site, "Emulation.setEmulatedMedia", json!({"features": [scheme]})).await?;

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
    *me.user_agent.lock().unwrap() = ua;
    me.restore_user_agent().await;
    Ok(())
}

#[tauri::command]
pub async fn navigate(me: Me, address: String, share: bool) -> Result<String> {
    let url = address::normalize(&address)?;
    if share {
        me.spread(json!({"do": "go", "url": url}));
    }
    me.dismiss_dialog();
    me.site()?.navigate(url.clone()).map_err(text)?;
    me.edit(|r| r.address = url.to_string());
    broadcast(&me.app);
    Ok(url.into())
}

#[tauri::command]
pub async fn history_go(me: Me, delta: i64) -> Result<()> {
    me.spread(json!({"do": "step", "delta": delta}));
    step(&me, delta).await.map(drop)
}

/// Avanza o retrocede. Devuelve si había adónde ir.
pub async fn step(phone: &Phone, delta: i64) -> Result<bool> {
    let site = phone.site()?;
    phone.dismiss_dialog();
    let history = cdp::call(&site, "Page.getNavigationHistory", json!({})).await?;
    let index = history["currentIndex"].as_i64().unwrap_or(0) + delta;
    let entry = usize::try_from(index).ok().and_then(|i| history["entries"].get(i));
    let entry = entry.filter(|e| e["url"].as_str().is_some_and(|u| u.starts_with("http") && !session::is_blank(u)));
    let Some(entry) = entry else { return Ok(false) };
    cdp::call(&site, "Page.navigateToHistoryEntry", json!({"entryId": entry["id"]})).await?;
    Ok(true)
}

#[tauri::command]
pub async fn reload(me: Me, hard: bool, share: bool) -> Result<()> {
    if share {
        me.spread(json!({"do": "reload", "hard": hard}));
    }
    refresh(&me, hard).await
}

pub async fn refresh(phone: &Phone, hard: bool) -> Result<()> {
    phone.dismiss_dialog();
    cdp::call(&phone.site()?, "Page.reload", json!({"ignoreCache": hard})).await?;
    Ok(())
}

#[tauri::command]
pub async fn set_network(me: Me, profile: String) -> Result<()> {
    // Latencia en ms y velocidades en kbit/s, según los perfiles de Chrome DevTools.
    let (offline, latency, down, up) = match profile.as_str() {
        "offline" => (true, 0, 0.0, 0.0),
        "slow3g" => (false, 2000, 400.0, 400.0),
        "4g" => (false, 165, 8100.0, 1350.0),
        _ => (false, 0, -1.0, -1.0),
    };
    let bytes = |kbit: f64| if kbit < 0.0 { -1.0 } else { kbit * 1000.0 / 8.0 };
    let conditions = json!({"offline": offline, "latency": latency,
                            "downloadThroughput": bytes(down), "uploadThroughput": bytes(up)});
    cdp::call(&me.site()?, "Network.emulateNetworkConditions", conditions).await?;
    Ok(())
}

/// Imagen rápida de la página, para dejarla congelada mientras se tapa el sitio.
#[tauri::command]
pub async fn freeze(me: Me) -> Result<Value> {
    let options = json!({"format": "jpeg", "quality": 80, "optimizeForSpeed": true});
    let _blind = me.blind();
    Ok(cdp::call(&me.site()?, "Page.captureScreenshot", options).await?["data"].take())
}

#[tauri::command]
pub async fn capture(me: Me) -> Result<Value> {
    let _blind = me.blind();
    Ok(cdp::call(&me.site()?, "Page.captureScreenshot", json!({"format": "png"})).await?["data"].take())
}

/// Pregunta por un archivo o carpeta sin detener los demás comandos.
async fn ask(run: impl FnOnce() -> Option<PathBuf> + Send + 'static) -> Result<Option<PathBuf>> {
    tauri::async_runtime::spawn_blocking(run).await.map_err(text)
}

#[tauri::command]
pub async fn save_png(me: Me, data: String, name: String) -> Result<Option<String>> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(text)?;
    let dialog = rfd::FileDialog::new().add_filter("PNG", &["png"]).set_file_name(name).set_parent(&me.window()?);
    let Some(path) = ask(|| dialog.save_file()).await? else { return Ok(None) };
    std::fs::write(&path, bytes).map_err(|e| format!("No se pudo guardar: {e}"))?;
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
pub async fn watch_pick(me: Me) -> Result<Option<String>> {
    let dialog = rfd::FileDialog::new().set_parent(&me.window()?);
    let Some(path) = ask(|| dialog.pick_folder()).await? else { return Ok(None) };
    if wsl::owner(&path).is_some() {
        return Err("Windows no avisa de los cambios en carpetas de WSL. Usa la recarga de tu servidor.".into());
    }
    me.watch(path.clone())?;
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
pub fn watch_stop(me: Me) {
    *me.watching.lock().unwrap() = None;
}

/// Lo que solo sabe la página: cuándo se vio el contenido, cuánto se movió y cuánto estuvo trabada.
const VITALS: &str = r#"(async () => {
  const page = performance.getEntriesByType("navigation")[0];
  const past = (type) => new Promise((ok) => {
    try { new PerformanceObserver((list, self) => { self.disconnect(); ok(list.getEntries()); }).observe({ type, buffered: true }); } catch { ok([]); }
    setTimeout(ok, 80, []);
  });
  const [paints, shifts, tasks] = await Promise.all(["largest-contentful-paint", "layout-shift", "longtask"].map(past));
  // El CLS es la peor ráfaga: movimientos a menos de 1 s entre sí, hasta 5 s.
  let cls = 0, sum = 0, first = 0, last = -Infinity;
  for (const s of shifts) {
    if (s.hadRecentInput) continue;
    if (s.startTime - last > 1000 || s.startTime - first > 5000) { sum = 0; first = s.startTime; }
    sum += s.value; last = s.startTime; cls = Math.max(cls, sum);
  }
  return { origin: performance.timeOrigin, lcp: paints.at(-1)?.startTime, ttfb: page?.responseStart, cls,
    blocked: tasks.reduce((n, t) => n + t.duration - 50, 0), fcp: performance.getEntriesByName("first-contentful-paint")[0]?.startTime };
})()"#;

#[tauri::command]
pub async fn perf(me: Me) -> Result<Value> {
    measure(&me).await
}

pub async fn measure(phone: &Phone) -> Result<Value> {
    let vitals = run_js(phone, VITALS, true).await?["result"]["value"].take();
    let summary = phone.perf.lock().unwrap().summary(vitals["origin"].as_f64());
    Ok(json!({"vitals": vitals, "summary": summary}))
}

// --- Teléfonos ---------------------------------------------------------------

#[tauri::command]
pub fn save(me: Me, view: Value, on_top: bool) -> Result<()> {
    if me.record().on_top != on_top {
        me.window()?.set_always_on_top(on_top).map_err(text)?;
    }
    me.edit(|r| (r.view, r.on_top) = (view, on_top));
    Ok(())
}

#[tauri::command]
pub fn save_prefs(app: AppHandle, prefs: Value) {
    app.state::<App>().store.lock().unwrap().edit(|d| d.prefs = prefs.clone());
    let _ = app.emit("prefs", prefs);
}

fn clean(name: &str) -> Result<String> {
    let name: String = name.trim().chars().take(40).collect();
    if name.is_empty() { Err("Escribe un nombre".into()) } else { Ok(name) }
}

/// Centro para un teléfono nuevo: el hueco libre más cercano a los lados del actual; si no hay
/// ninguno, un poco corrido hacia abajo.
fn beside((x, y): Point, width: i32, work: Area, taken: &[Point]) -> Point {
    let step = width + GAP;
    let fits = |&(x, _): &Point| x - width / 2 >= work.x && x + width / 2 <= work.x + work.w;
    let free = |c: &Point| taken.iter().all(|t| (t.0 - c.0).abs() >= width || (t.1 - c.1).abs() >= width);
    let sides = (1..9).flat_map(|n| [(x + n * step, y), (x - n * step, y)]);
    sides.into_iter().find(|c| fits(c) && free(c)).unwrap_or_else(|| {
        let mut down = (1..).map(|n| (x + n * GAP, y + n * GAP));
        down.find(|c| !taken.contains(c)).unwrap_or((x, y))
    })
}

#[tauri::command]
pub async fn clone_phone(me: Me, name: String, tone: String, session: bool, width: i32) -> Result<()> {
    duplicate(&me, name, tone, session, width, false).await.map(drop)
}

/// Abre un clon al lado y devuelve su identificador. `quiet` no le da el foco.
pub async fn duplicate(phone: &Phone, name: String, tone: String, session: bool, width: i32, quiet: bool) -> Result<String> {
    let name = clean(&name)?;
    let import = if session { Some(session::export(&phone.site()?, &phone.id).await?) } else { None };
    let id = uuid::Uuid::new_v4().simple().to_string();
    let state = phone.state();
    let center = phone.place.home().map(|home| beside(home, width, phone.place.work(), &state.homes()));
    let record = Record { id: id.clone(), name, tone, center, ..phone.record() };
    state.store.lock().unwrap().edit(|d| d.phones.push(record));
    // Primero en disco: un perfil que no esté anotado no se podría borrar después.
    state.flush()?;
    if let Err(e) = open(&phone.app, &id, import, quiet).await {
        delete_phone(phone.app.clone(), id).await?;
        return Err(e);
    }
    let folder = phone.watching.lock().unwrap().as_ref().map(|(path, _)| path.clone());
    if let (Some(folder), Some(copy)) = (folder, state.phone(&id)) {
        copy.watch(folder)?;
    }
    Ok(id)
}

#[tauri::command]
pub async fn open_phone(app: AppHandle, id: String) -> Result<()> {
    open(&app, &id, None, false).await
}

#[tauri::command]
pub fn edit_phone(app: AppHandle, id: String, name: String, tone: String) -> Result<()> {
    let name = clean(&name)?;
    let state = app.state::<App>();
    let record = {
        let mut store = state.store.lock().unwrap();
        store.edit_phone(&id, |r| (r.name, r.tone) = (name, tone));
        store.find(&id).cloned().ok_or("Ese teléfono ya no existe")?
    };
    if let Some(window) = app.get_window(&format!("phone-{id}")) {
        let _ = window.set_title(&title(&record));
    }
    broadcast(&app);
    Ok(())
}

#[tauri::command]
pub async fn delete_phone(app: AppHandle, id: String) -> Result<()> {
    if id == MAIN || store::profile(&id).is_err() {
        return Err("Ese teléfono no se puede borrar".into());
    }
    let state = app.state::<App>();
    state.store.lock().unwrap().edit(|d| {
        d.phones.retain(|p| p.id != id);
        d.trash.push(id.clone());
    });
    state.flush()?;
    if let Some(window) = app.get_window(&format!("phone-{id}")) {
        window.close().map_err(text)?;
    }
    broadcast(&app);
    let app = app.clone();
    tauri::async_runtime::spawn(async move { empty_trash(&app).await });
    Ok(())
}

// --- Inspector ---------------------------------------------------------------

#[tauri::command]
pub async fn open_inspector(me: Me) -> Result<()> {
    let label = format!("inspector-{}", me.id);
    if let Some(window) = me.app.get_webview_window(&label) {
        let _ = window.unminimize();
        return window.set_focus().map_err(text);
    }
    let window = WebviewWindowBuilder::new(&me.app, &label, WebviewUrl::App("inspector.html".into()))
        .title(format!("Inspector · {}", me.record().name))
        .decorations(false)
        .transparent(true)
        .inner_size(960.0, 640.0)
        .min_inner_size(600.0, 380.0);
    let window = me.with_folder(window).build().map_err(text)?;
    let hwnd = window.hwnd().map_err(text)?.0 as isize;
    let app = me.app.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::Moved(_) => moved(&app, &label),
        WindowEvent::Destroyed => glass::forget(HWND(hwnd as _)),
        _ => {}
    });
    let (phone, handle) = (me.clone(), window.clone());
    keys::listen(window.as_ref(), move |name| match name {
        "close" | "inspector" => {
            let _ = handle.close();
        }
        _ => phone.emit("action", name),
    })
    .map_err(text)
}

#[tauri::command]
pub async fn open_devtools(me: Me) -> Result<()> {
    me.site()?.open_devtools();
    // No hay aviso de cuándo terminan de cargar, así que se insiste unos segundos.
    let phone = me.clone();
    tauri::async_runtime::spawn(async move {
        for _ in 0..5 {
            crate::instance::pause(1000).await;
            phone.restore_user_agent().await;
        }
    });
    Ok(())
}

/// Cristal del inspector, adaptado al tema con el que se ve.
#[tauri::command]
pub fn inspector_glass(window: tauri::Window, dark: bool) -> Result<()> {
    if glass::enabled() {
        glass::fill(window.hwnd().map_err(text)?, dark);
    }
    Ok(())
}

#[tauri::command]
pub fn inspector_boot(me: Me) -> Value {
    let i = me.inspector.lock().unwrap();
    let state = me.state();
    let prefs = state.store.lock().unwrap().data.prefs.clone();
    json!({"id": me.id, "entries": i.entries, "console": i.console, "preserve": i.preserve,
           "phones": state.list(), "prefs": prefs, "glass": glass::enabled()})
}

#[tauri::command]
pub fn inspector_clear(me: Me) {
    me.inspector.lock().unwrap().clear();
    me.publish(vec![Change::Cleared]);
}

#[tauri::command]
pub fn inspector_options(me: Me, preserve: Option<bool>, on_top: Option<bool>) -> Result<()> {
    if let Some(preserve) = preserve {
        me.inspector.lock().unwrap().preserve = preserve;
    }
    if let (Some(on_top), Some(window)) = (on_top, me.app.get_webview_window(&format!("inspector-{}", me.id))) {
        window.set_always_on_top(on_top).map_err(text)?;
    }
    Ok(())
}

fn entry(phone: &Phone, key: u64) -> Result<Entry> {
    phone.inspector.lock().unwrap().find(key).cloned().ok_or("La petición ya no está en la lista".into())
}

#[tauri::command]
pub async fn response_body(me: Me, key: u64) -> Result<Value> {
    let id = entry(&me, key)?.request_id;
    cdp::call(&me.site()?, "Network.getResponseBody", json!({"requestId": id})).await
}

pub async fn with_body(phone: &Phone, key: u64) -> Result<Entry> {
    let mut e = entry(phone, key)?;
    if e.has_body && e.post_data.is_none() {
        let params = json!({"requestId": e.request_id});
        let body = cdp::call(&phone.site()?, "Network.getRequestPostData", params).await?;
        e.post_data = body["postData"].as_str().map(Into::into);
    }
    Ok(e)
}

#[tauri::command]
pub async fn request_body(me: Me, key: u64) -> Result<Option<String>> {
    Ok(with_body(&me, key).await?.post_data)
}

#[tauri::command]
pub async fn as_curl(me: Me, key: u64) -> Result<String> {
    Ok(inspector::curl(&with_body(&me, key).await?))
}

async fn run_js(phone: &Phone, code: &str, by_value: bool) -> Result<Value> {
    let params = json!({"expression": code, "replMode": !by_value, "awaitPromise": true, "userGesture": !by_value,
                        "generatePreview": !by_value, "returnByValue": by_value});
    cdp::call(&phone.site()?, "Runtime.evaluate", params).await
}

#[tauri::command]
pub async fn evaluate(me: Me, code: String) -> Result<()> {
    let log = |level: &str, item: Value| {
        let change = me.inspector.lock().unwrap().log(level, item);
        me.publish(vec![change]);
    };
    log("input", json!({"text": code}));
    let result = run_js(&me, &code, false).await?;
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
pub async fn storage(me: Me) -> Result<Value> {
    stored(&me).await
}

/// Cookies y datos que guardó el sitio abierto.
pub async fn stored(phone: &Phone) -> Result<Value> {
    let cookies = cdp::call(&phone.site()?, "Network.getCookies", json!({})).await?;
    let read = |name: &str| format!("(() => {{ try {{ return Object.entries({name}) }} catch {{ return [] }} }})()");
    let local = run_js(phone, &read("localStorage"), true).await?;
    let session = run_js(phone, &read("sessionStorage"), true).await?;
    Ok(json!({
        "cookies": cookies["cookies"],
        "local": local["result"]["value"],
        "session": session["result"]["value"],
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_clon_se_abre_al_lado() {
        let work = Area { x: 0, y: 0, w: 2560, h: 1392, r: 0 };
        assert_eq!(beside((800, 700), 440, work, &[(800, 700)]), (1284, 700));
        assert_eq!(beside((2300, 700), 440, work, &[(2300, 700)]), (1816, 700), "sin sitio a la derecha");
        assert_eq!(beside((800, 700), 440, work, &[(800, 700), (1284, 700)]), (316, 700), "derecha ocupada");
        assert_eq!(beside((800, 700), 440, work, &[(800, 700), (1200, 650), (400, 700)]), (1768, 700), "el siguiente hueco");
        let small = Area { w: 900, ..work };
        assert_eq!(beside((450, 300), 440, small, &[(450, 300)]), (494, 344), "sin sitio a ningún lado");
        assert_eq!(beside((450, 300), 440, small, &[(450, 300), (494, 344)]), (538, 388), "ni encima de otro");
    }

    #[test]
    fn nombres() {
        assert_eq!(clean("  Admin ").unwrap(), "Admin");
        assert!(clean("   ").is_err());
        assert_eq!(clean(&"ñ".repeat(90)).unwrap().chars().count(), 40);
    }
}
