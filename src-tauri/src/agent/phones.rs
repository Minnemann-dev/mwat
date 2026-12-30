//! Los teléfonos y sus condiciones: abrirlos, clonarlos, cambiar de dispositivo, de red o de permisos.
use super::{mirror, outline, page, Call, Reply};
use crate::{
    commands,
    devices::DEVICES, group,
    instance::{App, Phone},
    permissions,
    store::{Record, MAIN},
    wsl, Result,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::{atomic::Ordering::SeqCst, Arc};
use tauri::Manager;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Nothing {}

/// Dispositivo y condiciones, en una línea.
fn summary(s: &Value) -> String {
    let d = &s["device"];
    let mut out = vec![
        format!("{} ({}×{}, pixel ratio {})", d["name"].as_str().unwrap_or("custom size"), d["width"], d["height"], d["dpr"]),
        if s["landscape"] == true { "landscape" } else { "portrait" }.into(),
        if s["full"] == true { "full screen" } else { "with browser bars" }.into(),
        format!("page area {}×{}", s["area"][0], s["area"][1]),
        format!("{} theme", if s["dark"] == true { "dark" } else { "light" }),
        format!("network {}", s["network"].as_str().unwrap_or("online")),
    ];
    match s["gps"]["mode"].as_str() {
        Some("fixed") => out.push(format!("GPS at {}", s["gps"]["at"].as_str().unwrap_or_default())),
        Some("off") => out.push("GPS without signal".into()),
        _ => {}
    }
    if let Some(folder) = s["watching"].as_str() {
        out.push(format!("reloads when {folder} changes"));
    }
    out.join(", ")
}

/// Lo que se sabe de un teléfono cerrado.
fn closed(r: &Record) -> String {
    let id = r.view["device"].as_str().unwrap_or("iphone-16-pro");
    DEVICES.iter().find(|d| d.id == id).map_or("custom size", |d| d.name).into()
}

pub async fn list(call: &Call, _: Nothing) -> Result<Reply> {
    let records = call.app.state::<App>().store.lock().unwrap().data.phones.clone();
    let mut out = vec![format!("{} phone(s). The first one is used when no phone is given.", records.len())];
    for r in records {
        let place = if r.address.is_empty() { "no page yet".into() } else { r.address.clone() };
        let open = call.app.state::<App>().phone(&r.id);
        let state = match &open {
            Some(p) => p.ui("globalThis.mwat?.state()").await.unwrap_or_default(),
            None => Value::Null,
        };
        out.push(match (open, state) {
            (None, _) => format!("- \"{}\": closed. {}. {place}", r.name, closed(&r)),
            (_, Value::Null) => format!("- \"{}\": opening. {place}", r.name),
            (_, s) => format!("- \"{}\": open. {}. {place}", r.name, summary(&s)),
        });
    }
    if call.app.state::<App>().shared.load(SeqCst) {
        out.push("They share touches and text: what you do in one is repeated in the others. Turn it off with arrange_phones.".into());
    }
    Ok(out.join("\n").into())
}

async fn state(phone: &Phone) -> Result<Value> {
    phone.ui("mwat.state()").await
}

/// Cómo quedó un teléfono recién abierto, tras cargar una dirección si se dio.
async fn opened(phone: Arc<Phone>, url: Option<String>, screenshot: bool) -> Result<Reply> {
    let name = phone.record().name;
    let head = format!("\"{name}\" is open: {}.", summary(&state(&phone).await?));
    if url.is_none() && phone.record().address.is_empty() {
        return Ok(format!("{head}\nIt shows no page yet: open one with navigate.").into());
    }
    let mut reply = page::load(&phone, url, screenshot).await?;
    reply.text = format!("{head}\n{}", reply.text);
    Ok(reply)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Open {
    phone: Option<String>,
    url: Option<String>,
    #[serde(default)]
    screenshot: bool,
}

pub async fn open(call: &Call, a: Open) -> Result<Reply> {
    let phone = call.phone(&a.phone).await?;
    opened(phone, a.url, a.screenshot).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Duplicate {
    phone: Option<String>,
    name: String,
    session: bool,
    tone: Option<String>,
    url: Option<String>,
    #[serde(default)]
    screenshot: bool,
}

pub async fn duplicate(call: &Call, a: Duplicate) -> Result<Reply> {
    let phone = call.phone(&a.phone).await?;
    let taken = call.app.state::<App>().store.lock().unwrap().data.phones.iter().any(|p| outline::fold(&p.name) == outline::fold(&a.name));
    if taken {
        return Err(format!("There is already a phone called \"{}\". Use it with open_phone, or choose another name.", a.name));
    }
    let s = state(&phone).await?;
    let tone = a.tone.or_else(|| s["nextTone"].as_str().map(Into::into)).unwrap_or_else(|| "blue".into());
    let id = commands::duplicate(&phone, a.name, tone, a.session, s["wide"].as_i64().unwrap_or(400) as i32, true).await?;
    let copy = call.phone(&Some(id)).await?;
    opened(copy, a.url, a.screenshot).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Arrange {
    layout: Option<String>,
    window_zoom: Option<f64>,
    group: Option<bool>,
    share: Option<bool>,
}

pub async fn arrange(call: &Call, a: Arrange) -> Result<Reply> {
    one_of("layout", &a.layout, &["align", "fit", "minimize", "restore"])?;
    if a.window_zoom.is_some_and(|z| !(40.0..=150.0).contains(&z)) {
        return Err("window_zoom must be between 40 and 150.".into());
    }
    if a.layout.is_none() && a.window_zoom.is_none() && a.group.is_none() && a.share.is_none() {
        return Err("Say what to do: layout, window_zoom, group or share.".into());
    }
    let mut said = vec![];
    if let Some(on) = a.group {
        let state = call.app.state::<App>();
        let mut prefs = state.store.lock().unwrap().data.prefs.clone();
        if !prefs.is_object() {
            prefs = json!({});
        }
        prefs["group"] = on.into();
        commands::save_prefs(call.app.clone(), prefs);
        said.push(if on { "The phones now move, resize and minimize together." } else { "Each phone moves on its own again." }.to_string());
    }
    if let Some(on) = a.share {
        mirror::share(&call.app, on);
        said.push(if on { "The phones now share touches and text: what is done in one is repeated in the others. Reports still speak only of the phone you use." } else { "Each phone gets only its own touches and text again." }.to_string());
    }
    if let Some(z) = a.window_zoom {
        group::zoom(&call.app, MAIN, |_| z / 100.0).await?;
        said.push(format!("All the phones are at {z}%."));
    }
    match a.layout.as_deref() {
        Some("minimize") => {
            group::minimize(&call.app);
            said.push("All the phones are minimized. You can keep using them.".into());
        }
        Some("restore") => {
            group::restore(&call.app, None);
            said.push("The phones are back on screen.".into());
        }
        Some(layout) => {
            let open = call.app.state::<App>().open_phones();
            let by = open.iter().find(|p| p.id == MAIN).or(open.first()).ok_or("No phone is open.")?;
            said.push(format!("{} phone(s) side by side.", group::align(by, layout == "fit").await?));
        }
        None => {}
    }
    Ok(said.join(" ").into())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Close {
    phone: Option<String>,
}

pub async fn close(call: &Call, a: Close) -> Result<Reply> {
    let id = call.find(&a.phone)?;
    let Some(phone) = call.app.state::<App>().phone(&id) else { return Ok("It was already closed.".to_string().into()) };
    phone.window()?.close().map_err(|e| e.to_string())?;
    Ok(format!("\"{}\" was closed. Its session is kept for the next time it opens.", phone.record().name).into())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Delete {
    phone: String,
}

pub async fn delete(call: &Call, a: Delete) -> Result<Reply> {
    let id = call.find(&Some(a.phone))?;
    if id == MAIN {
        return Err("The main phone can't be deleted. To start clean in it, use clear_site_data.".into());
    }
    let name = call.app.state::<App>().store.lock().unwrap().find(&id).map(|r| r.name.clone()).unwrap_or_default();
    commands::delete_phone(call.app.clone(), id).await?;
    Ok(format!("\"{name}\" and its session were deleted.").into())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Configure {
    phone: Option<String>,
    device: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    pixel_ratio: Option<f64>,
    landscape: Option<bool>,
    full_screen: Option<bool>,
    theme: Option<String>,
    network: Option<String>,
    window_zoom: Option<Value>,
    on_top: Option<bool>,
    cards: Option<bool>,
    watch: Option<String>,
    name: Option<String>,
    tone: Option<String>,
    #[serde(default)]
    screenshot: bool,
}

fn one_of(what: &str, value: &Option<String>, all: &[&str]) -> Result<()> {
    match value {
        Some(v) if !all.contains(&v.as_str()) => Err(format!("Unknown {what}: {v}. Use one of: {}.", all.join(", "))),
        _ => Ok(()),
    }
}

pub async fn configure(call: &Call, a: Configure) -> Result<Reply> {
    let mut known: Vec<&str> = DEVICES.iter().map(|d| d.id).collect();
    known.push("custom");
    one_of("device", &a.device, &known)?;
    one_of("theme", &a.theme, &["light", "dark", "auto"])?;
    one_of("network", &a.network, &["online", "4g", "slow3g", "offline"])?;
    let sized = a.width.is_some() || a.height.is_some() || a.pixel_ratio.is_some();
    if sized && a.device.as_deref().is_some_and(|d| d != "custom") {
        return Err("width, height and pixel_ratio only apply to device custom.".into());
    }
    for (what, size) in [("width", a.width), ("height", a.height)] {
        if size.is_some_and(|s| !(200..=2000).contains(&s)) {
            return Err(format!("{what} must be between 200 and 2000."));
        }
    }
    if a.pixel_ratio.is_some_and(|r| !(1.0..=5.0).contains(&r)) {
        return Err("pixel_ratio must be between 1 and 5.".into());
    }
    let zoom = match &a.window_zoom {
        None => Value::Null,
        Some(v) if v == "fit" => "fit".into(),
        Some(v) => match v.as_f64().or(v.as_str().and_then(|s| s.trim_end_matches('%').parse().ok())) {
            Some(n) if (40.0..=150.0).contains(&n) => json!(n / 100.0),
            _ => return Err("window_zoom must be \"fit\" or a percentage from 40 to 150.".into()),
        },
    };
    let phone = call.phone(&a.phone).await?;
    let _turn = phone.agent.turn.lock().await;
    let _busy = phone.busy("Cambia las condiciones");
    if a.name.is_some() || a.tone.is_some() {
        let r = phone.record();
        commands::edit_phone(call.app.clone(), phone.id.clone(), a.name.unwrap_or(r.name), a.tone.unwrap_or(r.tone))?;
    }
    if let Some(folder) = &a.watch {
        if folder.is_empty() {
            *phone.watching.lock().unwrap() = None;
        } else {
            let folder = call.path(folder);
            if !folder.is_dir() {
                return Err(format!("There is no folder {}", call.say(&folder)));
            }
            if wsl::owner(&folder).is_some() {
                return Err(format!("{} is inside WSL, and Windows doesn't report changes there, so the phone can't reload by itself. Use the live reload of the dev server, or navigate with action reload after each change.", call.say(&folder)));
            }
            phone.watch(folder)?;
        }
    }
    // Una lista vacía es «ninguna carpeta»; `null`, «sin cambios».
    let watching = a.watch.is_some().then(|| phone.watching.lock().unwrap().iter().map(|w| w.0.display().to_string()).collect::<Vec<_>>());
    let change = json!({
        "device": if sized { Some("custom".into()) } else { a.device }, "width": a.width, "height": a.height, "dpr": a.pixel_ratio,
        "landscape": a.landscape, "full": a.full_screen, "theme": a.theme, "network": a.network, "zoom": zoom,
        "onTop": a.on_top, "cards": a.cards, "watching": watching,
    });
    let before = phone.record().address;
    *phone.agent.seen.lock().unwrap() = Default::default();
    let scene = phone.scene("configure");
    let reloaded = phone.ui(&format!("mwat.configure({change})")).await? == true;
    if reloaded {
        phone.arrive().await;
    }
    phone.settle().await;
    drop(scene);
    let mut said = format!("\"{}\": {}.", phone.record().name, summary(&state(&phone).await?));
    if reloaded {
        said += " The page was reloaded so it notices the new device.";
    }
    phone.tell(said, &before, a.screenshot).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Permissions {
    phone: Option<String>,
    location: Option<String>,
    notifications: Option<String>,
    camera: Option<String>,
    microphone: Option<String>,
    clipboard: Option<String>,
    gps: Option<String>,
    #[serde(default)]
    reload: bool,
}

pub async fn permissions(call: &Call, a: Permissions) -> Result<Reply> {
    let asked = [("location", a.location), ("notifications", a.notifications), ("camera", a.camera), ("microphone", a.microphone), ("clipboard", a.clipboard)];
    for (kind, to) in &asked {
        one_of(kind, to, &["ask", "allow", "block"])?;
    }
    let gps = match a.gps.as_deref().map(str::trim) {
        None => None,
        Some("real") => Some(json!({"mode": "real", "at": ""})),
        Some("off") => Some(json!({"mode": "off", "at": ""})),
        Some(at) => {
            let point = at.split_once(',').and_then(|(a, b)| Some((a.trim().parse::<f64>().ok()?, b.trim().parse::<f64>().ok()?)));
            let Some((latitude, longitude)) = point.filter(|p| p.0.abs() <= 90.0 && p.1.abs() <= 180.0) else {
                return Err("gps must be \"real\", \"off\" or \"latitude,longitude\", such as \"-33.4489,-70.6693\".".into());
            };
            Some(json!({"mode": "fixed", "at": format!("{latitude}, {longitude}")}))
        }
    };
    let phone = call.phone(&a.phone).await?;
    let _busy = phone.busy("Cambia los permisos");
    let address = phone.record().address;
    let origin = permissions::origin(&address).ok_or("No page is open in this phone: permissions belong to a site. Open it with navigate first.")?;
    let site = phone.site()?;
    for (kind, to) in &asked {
        if let Some(to) = to {
            permissions::set(&site, &phone.id, kind, &origin, to).await?;
        }
    }
    if let Some(gps) = gps {
        phone.ui(&format!("mwat.locate({gps})")).await?;
    }
    phone.ui("mwat.permits()").await?;
    let list = permissions::list(&site, &phone.id).await?;
    let now = permissions::KINDS.map(|(kind, _)| {
        let state = list.iter().find(|d| d.kind == kind && d.origin == origin);
        format!("{kind}: {}", state.map_or("ask", |d| match (d.allowed, d.brief) {
            (true, false) => "allow",
            (false, false) => "block",
            (true, true) => "allowed until the page reloads",
            (false, true) => "blocked until the page reloads",
        }))
    });
    let s = state(&phone).await?;
    let source = match s["gps"]["mode"].as_str() {
        Some("fixed") => format!("simulated at {}", s["gps"]["at"].as_str().unwrap_or_default()),
        Some("off") => "no signal (the page gets \"position unavailable\")".into(),
        _ => "this computer's real location".into(),
    };
    let mut said = format!("Permissions of {origin}: {}. GPS: {source}.", now.join(", "));
    if s["secure"] == false {
        said += "\nThis page is not https or localhost, so the browser refuses location, camera, microphone, notifications and clipboard no matter what is set here.";
    }
    if !a.reload {
        return Ok(said.into());
    }
    let mut reply = page::again(&phone).await?;
    reply.text = format!("{said}\n{}", reply.text);
    Ok(reply)
}
