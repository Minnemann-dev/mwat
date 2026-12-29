//! Grabar lo que pasa en uno o varios teléfonos. Aquí se guardan los cuadros de la página y todo lo
//! que ocurre, cada cosa con su hora. El video lo monta después la interfaz (`ui/studio.js`), que es
//! quien sabe dibujar un teléfono.
use super::{Call, Reply};
use crate::{
    cdp,
    instance::{App, Phone},
    Result,
};
use base64::Engine;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs::{File, OpenOptions},
    os::windows::fs::{FileExt, OpenOptionsExt},
    path::PathBuf,
    sync::{
        atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst},
        Arc, Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::Manager;
use tokio::{sync::watch, time::sleep};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_DELETE_ON_CLOSE, FILE_SHARE_DELETE, FILE_SHARE_READ};

/// Lo más que dura una grabación que nadie detiene, en segundos.
const LONGEST: f64 = 900.0;
/// Primera regla de lo que oculta cosas, para reconocerlo y quitarlo.
const CONCEALED: &str = ":root{--mwat-hidden:1}";

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64()
}

/// Ancho y alto de un JPEG.
fn size(jpeg: &[u8]) -> Option<(f64, f64)> {
    let word = |at: usize| Some(u16::from_be_bytes([*jpeg.get(at)?, *jpeg.get(at + 1)?]));
    let mut at = 2;
    while !matches!(jpeg.get(at + 1)?, 0xc0..=0xc3) {
        at += 2 + word(at + 2)? as usize;
    }
    Some((word(at + 7)?.into(), word(at + 5)?.into()))
}

/// Una grabación, en curso o terminada. La última se conserva para poder montarla de otra forma o
/// repetir una de sus partes.
pub struct Film {
    /// La empezó el usuario, y no la IA.
    pub by_hand: bool,
    /// Hora desde la que se cuenta todo lo demás.
    epoch: f64,
    /// Los cuadros, uno tras otro. Windows borra el archivo al cerrarlo, aunque la app se caiga.
    tape: File,
    log: Mutex<Log>,
    /// Selectores de lo que no debe salir, como una barra de depuración.
    hide: Vec<String>,
    /// Cómo se montó la última vez.
    options: Mutex<Value>,
    /// Archivos que está escribiendo el montaje, y cuánto lleva hecho.
    output: Mutex<HashMap<String, File>>,
    pub progress: watch::Sender<f64>,
    /// El último video que salió de ella.
    pub saved: Mutex<Option<PathBuf>>,
}

#[derive(Default)]
struct Log {
    size: u64,
    /// Dónde empieza cada cuadro y cuánto ocupa.
    cuts: Vec<(u64, usize)>,
    /// Lo ya grabado, en orden.
    chapters: Vec<Chapter>,
    /// Lo que se está grabando. Al terminar ocupa el lugar del que se llame igual, si lo hay.
    live: Option<Chapter>,
}

/// Una parte de la grabación, que se puede repetir sin tocar las demás.
#[derive(Clone, Default)]
struct Chapter {
    name: String,
    phones: Vec<String>,
    events: Vec<Value>,
    begin: f64,
    end: f64,
}

/// Qué hacer con lo que se está grabando al cortar.
#[derive(Clone, Copy, PartialEq)]
pub enum Cut {
    Keep,
    Drop,
    /// Se conserva, salvo que fuera a sustituir a una toma terminada.
    Spare,
}

impl Film {
    fn new(by_hand: bool, hide: Vec<String>) -> std::io::Result<Self> {
        let path = std::env::temp_dir().join(format!("mwat-{}.film", uuid::Uuid::new_v4().simple()));
        let tape = OpenOptions::new().read(true).write(true).create_new(true)
            .share_mode((FILE_SHARE_READ | FILE_SHARE_DELETE).0)
            .custom_flags(FILE_FLAG_DELETE_ON_CLOSE.0)
            .open(path)?;
        Ok(Self { by_hand, epoch: now(), tape, log: Default::default(), hide, options: Default::default(), output: Default::default(), progress: Default::default(), saved: Default::default() })
    }

    pub fn rolling(&self) -> bool {
        self.log.lock().unwrap().live.is_some()
    }

    /// Lleva grabando más de lo razonable.
    pub fn expired(&self) -> bool {
        self.log.lock().unwrap().live.as_ref().is_some_and(|c| now() - self.epoch - c.begin > LONGEST)
    }

    /// Los teléfonos que se están grabando.
    fn cast(&self) -> Vec<String> {
        self.log.lock().unwrap().live.as_ref().map(|c| c.phones.clone()).unwrap_or_default()
    }

    /// Todos los que salen en alguna parte.
    fn everyone(&self) -> Vec<String> {
        let log = self.log.lock().unwrap();
        log.live.iter().chain(&log.chapters).flat_map(|c| c.phones.clone()).collect()
    }

    fn titles(&self) -> Vec<String> {
        self.log.lock().unwrap().chapters.iter().map(|c| c.name.clone()).collect()
    }

    /// Termina una parte y empieza otra sin dejar de grabar: sigue lo que se ve ahora.
    fn turn_page(&self, name: String, keep: bool) {
        let t = now() - self.epoch;
        let mut log = self.log.lock().unwrap();
        let Some(mut old) = log.live.take() else { return };
        let mut events = vec![];
        for phone in 0..old.phones.len() {
            for kind in ["look", "frame", "dialog"] {
                if let Some(e) = old.events.iter().rev().find(|e| e["kind"] == kind && e["phone"] == phone) {
                    let mut e = e.clone();
                    e["t"] = t.into();
                    events.push(e);
                }
            }
        }
        let next = Chapter { name, phones: old.phones.clone(), events, begin: t, end: t };
        old.end = t;
        if keep {
            log.file(old);
        }
        log.live = Some(next);
    }

    /// Anota algo que acaba de pasar.
    pub fn note(&self, phone: usize, kind: &str, mut event: Value) {
        event["t"] = (now() - self.epoch).into();
        event["phone"] = phone.into();
        event["kind"] = kind.into();
        if let Some(live) = &mut self.log.lock().unwrap().live {
            live.events.push(event);
        }
    }

    fn frame(&self, phone: usize, info: &Value, sharp: f64, picture: &[u8]) {
        // Una captura deja a veces algún cuadro con otro tamaño.
        let (Some((w, h)), Some(wide), Some(tall)) = (size(picture), info["deviceWidth"].as_f64(), info["deviceHeight"].as_f64()) else { return };
        if (wide * sharp - w).abs() > 3.0 || (tall * sharp - h).abs() > 3.0 {
            return;
        }
        let mut log = self.log.lock().unwrap();
        let at = log.size;
        if log.live.is_none() || !self.tape.seek_write(picture, at).is_ok_and(|n| n == picture.len()) {
            return;
        }
        let n = log.cuts.len();
        log.cuts.push((at, picture.len()));
        log.size += picture.len() as u64;
        // La hora del cuadro es la de cuando se dibujó, no la de cuando llegó.
        let t = info["timestamp"].as_f64().map_or(now(), |t| t.min(now())) - self.epoch;
        if let Some(live) = &mut log.live {
            live.events.push(json!({"t": t, "phone": phone, "kind": "frame", "n": n, "w": info["deviceWidth"], "h": info["deviceHeight"]}));
        }
    }

    fn frames(&self, phone: usize) -> usize {
        let log = self.log.lock().unwrap();
        log.live.iter().flat_map(|c| &c.events).filter(|e| e["kind"] == "frame" && e["phone"] == phone).count()
    }

    /// Todo lo ocurrido, para el montaje.
    pub fn script(&self) -> Value {
        let log = self.log.lock().unwrap();
        // La parte que aún se graba no se monta; solo la miran las pruebas.
        let live = log.live.iter().filter(|_| cfg!(debug_assertions));
        let tell = |c: &Chapter| json!({"name": c.name, "events": c.events, "begin": c.begin, "end": c.end});
        json!({"chapters": log.chapters.iter().map(tell).collect::<Vec<_>>(), "live": live.map(tell).next()})
    }

    pub fn picture(&self, n: usize) -> Result<Vec<u8>> {
        let (at, size) = *self.log.lock().unwrap().cuts.get(n).ok_or("ese cuadro no existe")?;
        let mut data = vec![0; size];
        let mut read = 0;
        while read < size {
            match self.tape.seek_read(&mut data[read..], at + read as u64) {
                Ok(n) if n > 0 => read += n,
                other => return Err(format!("no se pudo leer la grabación: {other:?}")),
            }
        }
        Ok(data)
    }

    /// Añade un trozo a uno de los archivos que se están escribiendo.
    pub fn write(&self, name: &str, data: &[u8]) -> Result<()> {
        use std::io::Write;
        let mut output = self.output.lock().unwrap();
        output.get_mut(name).ok_or("ese archivo no se pidió")?.write_all(data).map_err(|e| format!("No se pudo escribir el video: {e}"))
    }
}

impl Log {
    /// Guarda una parte terminada en su sitio.
    fn file(&mut self, chapter: Chapter) {
        match self.chapters.iter_mut().find(|c| c.name == chapter.name) {
            Some(old) => *old = chapter,
            None => self.chapters.push(chapter),
        }
    }
}

/// Lo que un teléfono aporta a la grabación.
#[derive(Default)]
pub struct Reel {
    /// La grabación en la que sale, y qué número tiene en ella.
    film: Mutex<Option<(Arc<Film>, usize)>>,
    /// El último cuadro, con su número, para enseñarlo en vivo; y el último que se enseñó.
    pub newest: watch::Sender<Option<(usize, Arc<Vec<u8>>)>>,
    pub shown: AtomicUsize,
    /// Una captura cambia por un instante el tamaño de lo que se dibuja: los cuadros anteriores a
    /// esta hora no valen.
    blind: Mutex<f64>,
    /// Píxeles que se dibujan por cada píxel CSS.
    pub sharp: Mutex<f64>,
    /// Lo que oculta cosas en cada página que se abre, para quitarlo al terminar.
    veil: Mutex<Option<String>>,
}

impl Reel {
    pub fn film(&self) -> Option<(Arc<Film>, usize)> {
        self.film.lock().unwrap().clone().filter(|(f, _)| f.rolling())
    }
}

/// Una acción que debe verse en el video, desde que se crea hasta que se suelta.
pub struct Scene(Arc<Phone>, u32);

impl Drop for Scene {
    fn drop(&mut self) {
        self.0.film("act", json!({"id": self.1, "on": false}));
    }
}

/// Mientras exista, no se graban cuadros de ese teléfono.
pub struct Blind<'a>(&'a Reel);

impl Drop for Blind<'_> {
    fn drop(&mut self) {
        *self.0.blind.lock().unwrap() = now();
    }
}

impl Phone {
    /// Si se está grabando: entonces los movimientos deben verse, no solo ocurrir.
    pub fn filmed(&self) -> bool {
        self.agent.reel.film().is_some()
    }

    /// Anota en la grabación, si la hay, algo que acaba de pasar en este teléfono.
    pub fn film(&self, kind: &str, event: Value) {
        if let Some((film, i)) = self.agent.reel.film() {
            film.note(i, kind, event);
        }
    }

    /// `tool` es `hold` para una pausa a propósito y `wait` para una espera que se puede acortar.
    pub(super) fn scene(self: &Arc<Self>, tool: &str) -> Scene {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let id = NEXT.fetch_add(1, SeqCst);
        self.film("act", json!({"id": id, "on": true, "tool": tool}));
        Scene(self.clone(), id)
    }

    pub fn blind(&self) -> Blind<'_> {
        *self.agent.reel.blind.lock().unwrap() = f64::INFINITY;
        Blind(&self.agent.reel)
    }

    /// Llegó un cuadro de la página.
    pub fn frame(&self, p: &Value) {
        if let Ok(site) = self.site() {
            let session = p["sessionId"].clone();
            // Sin confirmarlo no llegaría el siguiente.
            tauri::async_runtime::spawn(async move { cdp::call(&site, "Page.screencastFrameAck", json!({"sessionId": session})).await });
        }
        let Some((film, i)) = self.agent.reel.film() else { return };
        let info = &p["metadata"];
        if info["timestamp"].as_f64().unwrap_or(0.0) < *self.agent.reel.blind.lock().unwrap() {
            return;
        }
        if let Ok(picture) = base64::engine::general_purpose::STANDARD.decode(p["data"].as_str().unwrap_or_default()) {
            film.frame(i, info, *self.agent.reel.sharp.lock().unwrap(), &picture);
            self.agent.reel.newest.send_modify(|n| *n = Some((n.as_ref().map_or(1, |n| n.0 + 1), Arc::new(picture))));
        }
    }

    /// Los otros teléfonos que se están grabando.
    pub(super) fn costars(&self) -> Vec<Arc<Phone>> {
        let cast = self.agent.reel.film().map(|(f, _)| f.cast()).unwrap_or_default();
        cast.iter().filter(|id| **id != self.id).filter_map(|id| self.state().phone(id)).collect()
    }

    /// Oculta en este sitio lo que cumpla unos selectores, también en las páginas que abra después.
    async fn conceal(&self, hide: &[String]) -> Result<()> {
        if hide.is_empty() {
            return Ok(());
        }
        let rules: String = hide.iter().map(|css| format!("{css}{{display:none!important}}")).collect();
        let code = format!("(() => {{ const s = new CSSStyleSheet(); s.replaceSync({}); document.adoptedStyleSheets = [...document.adoptedStyleSheets, s]; }})()", json!(format!("{CONCEALED}{rules}")));
        let added = self.page("Page.addScriptToEvaluateOnNewDocument", json!({"source": code})).await?;
        *self.agent.reel.veil.lock().unwrap() = added["identifier"].as_str().map(Into::into);
        self.page("Runtime.evaluate", json!({"expression": code})).await.map(drop)
    }

    async fn reveal(&self) {
        let Some(id) = self.agent.reel.veil.lock().unwrap().take() else { return };
        if let Ok(site) = self.site() {
            let _ = cdp::call(&site, "Page.removeScriptToEvaluateOnNewDocument", json!({"identifier": id})).await;
            let code = "document.adoptedStyleSheets = document.adoptedStyleSheets.filter((s) => !s.cssRules[0]?.cssText.includes('--mwat-hidden'))";
            // Con un aviso abierto, la página no contestaría.
            let _ = tokio::time::timeout(Duration::from_secs(1), cdp::call(&site, "Runtime.evaluate", json!({"expression": code}))).await;
        }
    }

    /// Deja de grabar este teléfono y le devuelve su aspecto normal.
    async fn unfilm(&self) {
        *self.agent.reel.film.lock().unwrap() = None;
        self.agent.reel.newest.send_replace(None);
        self.agent.reel.shown.store(0, SeqCst);
        if let Ok(site) = self.site() {
            let _ = cdp::call(&site, "Page.stopScreencast", json!({})).await;
        }
        self.reveal().await;
        let _ = self.ui("mwat.film(false)").await;
    }
}

impl super::Control {
    /// La última grabación.
    pub fn film(&self) -> Option<Arc<Film>> {
        self.film.lock().unwrap().clone()
    }
}

/// Termina lo que se esté grabando, si hay algo. Queda guardado para montarlo.
pub async fn cut(app: &tauri::AppHandle, how: Cut) -> Option<Arc<Film>> {
    let state = app.state::<App>();
    let film = state.control.film()?;
    let phones = {
        let mut log = film.log.lock().unwrap();
        let Some(mut live) = log.live.take() else { return Some(film.clone()) };
        live.end = now() - film.epoch;
        let phones = live.phones.clone();
        let again = log.chapters.iter().any(|c| c.name == live.name);
        if how == Cut::Keep || how == Cut::Spare && !again {
            log.file(live);
        }
        phones
    };
    for id in &phones {
        if let Some(phone) = state.phone(id) {
            phone.unfilm().await;
        }
    }
    Some(film)
}

/// Una grabación nueva, aún vacía.
pub fn fresh(by_hand: bool, hide: Vec<String>) -> Result<Arc<Film>> {
    Film::new(by_hand, hide).map(Arc::new).map_err(|e| format!("The recording can't be saved: {e}"))
}

/// Graba una parte de `film` con unos teléfonos que ya tienen una página abierta.
pub async fn roll(app: &tauri::AppHandle, film: Arc<Film>, name: &str, phones: &[Arc<Phone>]) -> Result<()> {
    let by_hand = film.by_hand;
    let cast = phones.iter().map(|p| p.id.clone()).collect();
    film.log.lock().unwrap().live = Some(Chapter { name: name.into(), phones: cast, begin: now() - film.epoch, ..Default::default() });
    *app.state::<App>().control.film.lock().unwrap() = Some(film.clone());
    let begin = async {
        for (i, phone) in phones.iter().enumerate() {
            phone.conceal(&film.hide).await?;
            *phone.agent.reel.film.lock().unwrap() = Some((film.clone(), i));
            phone.ui(&format!("mwat.film(true, {by_hand})")).await?;
            phone.page("Page.startScreencast", json!({"format": "jpeg", "quality": 92})).await?;
        }
        for i in 0..phones.len() {
            let mut left = 60;
            while film.frames(i) == 0 {
                left -= 1;
                if left == 0 {
                    return Err("The page could not be recorded: it is not drawing anything.".to_string());
                }
                sleep(Duration::from_millis(50)).await;
            }
        }
        Ok(())
    };
    if let Err(e) = begin.await {
        cut(app, Cut::Drop).await;
        if film.titles().is_empty() {
            *app.state::<App>().control.film.lock().unwrap() = None;
        }
        return Err(e);
    }
    let begin = now() - film.epoch;
    if let Some(live) = &mut film.log.lock().unwrap().live {
        live.begin = begin;
    }
    Ok(())
}

// --- Herramientas ------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Start {
    phones: Option<Vec<String>>,
    chapter: Option<String>,
    #[serde(default)]
    hide: Vec<String>,
}

/// Los teléfonos que se nombraron, con una página abierta cada uno.
async fn cast(call: &Call, names: Vec<Option<String>>) -> Result<Vec<Arc<Phone>>> {
    let mut phones: Vec<Arc<Phone>> = vec![];
    for name in &names {
        let phone = call.phone(name).await?;
        phone.open_page().await.map_err(|e| format!("{}: {e}", phone.record().name))?;
        if !phones.iter().any(|p| p.id == phone.id) {
            phones.push(phone);
        }
    }
    if phones.len() > 3 { Err("Up to 3 phones fit in a video.".into()) } else { Ok(phones) }
}

fn title(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 60 { Err("Give the chapter a name of up to 60 characters.".into()) } else { Ok(name.into()) }
}

pub async fn start(call: &Call, a: Start) -> Result<Reply> {
    let state = call.app.state::<App>();
    if state.control.film().is_some_and(|f| f.rolling()) {
        return Err("A recording is already in progress. End it with record_stop.".into());
    }
    let chapter = a.chapter.as_deref().map_or(Ok("1".into()), title)?;
    let phones = cast(call, a.phones.filter(|n| !n.is_empty()).map_or(vec![None], |n| n.into_iter().map(Some).collect())).await?;
    let mut absent = vec![];
    for css in &a.hide {
        let mut found = false;
        for phone in &phones {
            found |= phone.select(css).await.map_err(|_| format!("{css} is not a valid CSS selector"))?.is_some();
        }
        if !found {
            absent.push(css.as_str());
        }
    }
    let note = if absent.is_empty() { String::new() } else { format!(" Nothing matches {} right now; it will be hidden if it appears.", absent.join(", ")) };
    roll(&call.app, fresh(false, a.hide.clone())?, &chapter, &phones).await?;
    let names: Vec<_> = phones.iter().map(|p| format!("\"{}\"", p.record().name)).collect();
    Ok(format!(
        "Recording {}. From now on taps, typing and scrolling happen at a pace people can follow. The time you spend thinking or reading is cut out of the video, so take as long as you need. To hold the picture, use wait with seconds. In anything longer than a few steps, start each part with chapter: a mistake will cost only that part. End with record_stop.{note}",
        names.join(" and ")
    ).into())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    name: Option<String>,
    phones: Option<Vec<String>>,
    #[serde(default)]
    pause: bool,
    #[serde(default)]
    discard: bool,
}

/// Divide la grabación en partes: la siguiente, otra toma de una que ya está, o un alto.
pub async fn chapter(call: &Call, a: Part) -> Result<Reply> {
    if [a.name.is_some(), a.pause, a.discard].iter().filter(|o| **o).count() != 1 {
        return Err("Give one of: name, to film a chapter; pause; or discard.".into());
    }
    let state = call.app.state::<App>();
    let film = state.control.film().filter(|f| !f.by_hand).ok_or("There is no recording yet. Start with record_start.")?;
    let list = || film.titles().iter().map(|t| format!("\"{t}\"")).collect::<Vec<_>>().join(", ");
    let live = film.log.lock().unwrap().live.as_ref().map(|c| c.name.clone());
    let Some(name) = a.name else {
        let Some(live) = live else { return Err(format!("Nothing is being recorded now. Chapters kept: {}.", list())) };
        cut(&call.app, if a.discard { Cut::Drop } else { Cut::Keep }).await;
        let fate = if !a.discard { format!("\"{live}\" is kept") } else if film.titles().contains(&live) { format!("This take of \"{live}\" was thrown away; the previous one is still there") } else { format!("\"{live}\" was thrown away") };
        let kept = if film.titles().is_empty() { "none yet".into() } else { list() };
        return Ok(format!("{fate}. Not recording now: put the page where the next chapter begins, and call chapter with its name. Chapters kept: {kept}.").into());
    };
    let name = title(&name)?;
    let again = film.titles().contains(&name);
    let old = { let log = film.log.lock().unwrap(); log.chapters.iter().find(|c| c.name == name).or(log.live.as_ref()).or(log.chapters.last()).map(|c| c.phones.clone()).unwrap_or_default() };
    let wanted = match a.phones.filter(|p| !p.is_empty()) {
        Some(names) => names.into_iter().map(Some).collect(),
        None => old.into_iter().map(Some).collect(),
    };
    let phones = cast(call, wanted).await?;
    let same = live.is_some() && film.cast() == phones.iter().map(|p| p.id.clone()).collect::<Vec<_>>();
    let restart = live.as_ref() == Some(&name);
    if same {
        film.turn_page(name.clone(), !restart);
    } else {
        cut(&call.app, if restart { Cut::Drop } else { Cut::Keep }).await;
        roll(&call.app, film.clone(), &name, &phones).await?;
    }
    Ok(if restart {
        format!("Recording \"{name}\" again from what is on screen now. What had been filmed of it was thrown away.")
    } else if again {
        format!("Recording \"{name}\" again. This take will replace the previous one, in its place.")
    } else {
        format!("Recording \"{name}\".")
    }.into())
}

fn rolling(call: &Call) -> Result<Arc<Film>> {
    call.app.state::<App>().control.film().filter(|f| f.rolling()).ok_or("Nothing is being recorded. Start with record_start.".into())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Caption {
    text: String,
    seconds: Option<f64>,
}

pub async fn caption(call: &Call, a: Caption) -> Result<Reply> {
    let film = rolling(call)?;
    let text = a.text.trim();
    let long = text.chars().count();
    if long > 160 {
        return Err(format!("That caption has {long} characters. Nobody reads that much in a video: keep it under 160, better under 60."));
    }
    film.note(0, "caption", json!({"text": text, "seconds": a.seconds.map(|s| s.clamp(0.5, 60.0))}));
    Ok(if text.is_empty() { "The caption ends here.".to_string() } else { format!("Caption added: \"{text}\". It stays until the next one, at least as long as it takes to read.") }.into())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Camera {
    phone: Option<String>,
    target: Option<String>,
    area: Option<String>,
}

pub async fn camera(call: &Call, a: Camera) -> Result<Reply> {
    let film = rolling(call)?;
    if a.phone.is_none() && a.target.is_none() && a.area.is_none() {
        film.note(0, "camera", json!({"zone": null}));
        return Ok("The video goes back to showing everything.".to_string().into());
    }
    let phone = call.phone(&a.phone).await?;
    let Some((_, i)) = phone.agent.reel.film() else { return Err(format!("{} is not being recorded.", phone.record().name)) };
    let (zone, said) = match (&a.target, &a.area) {
        (Some(_), Some(_)) => return Err("Use only one of target and area.".into()),
        (None, None) => (Value::Null, format!("The video moves to \"{}\" and dims the others, until you call camera again.", phone.record().name)),
        (Some(target), None) => {
            let (zone, what) = phone.zone(target).await?;
            (json!(zone), format!("The video zooms in on {what}, until you call camera again."))
        }
        (None, Some(area)) => {
            let zone: Vec<f64> = area.split(',').filter_map(|n| n.trim().parse().ok()).collect();
            if zone.len() != 4 || zone[2] < 1.0 || zone[3] < 1.0 {
                return Err("area must be x,y,width,height in screenshot pixels, such as 0,300,402,120.".into());
            }
            (json!(zone), format!("The video zooms in on {area}, until you call camera again."))
        }
    };
    film.note(i, "camera", json!({"zone": zone, "spot": zone.is_null()}));
    Ok(said.into())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stop {
    save: Option<String>,
    #[serde(default)]
    overwrite: bool,
    format: Option<String>,
    zoom: Option<String>,
    background: Option<String>,
    quality: Option<String>,
    chapters: Option<Vec<String>>,
    #[serde(default)]
    gif: bool,
    #[serde(default)]
    real_time: bool,
    #[serde(default)]
    discard: bool,
}

pub async fn stop(call: &Call, a: Stop) -> Result<Reply> {
    let one = |name: &str, given: &Option<String>, all: &[&str]| match given {
        Some(v) if !all.contains(&v.as_str()) => Err(format!("{name} must be one of: {}.", all.join(", "))),
        given => Ok(given.clone().unwrap_or(all[0].into())),
    };
    let format = one("format", &a.format, &["tall", "wide"])?;
    let zoom = one("zoom", &a.zoom, &["auto", "none"])?;
    let quality = one("quality", &a.quality, &["standard", "high", "small"])?;
    let background = a.background.clone().unwrap_or("tone".into());
    let hex = background.strip_prefix('#').is_some_and(|h| h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()));
    if !hex && !matches!(background.as_str(), "tone" | "light" | "dark") {
        return Err("background must be tone, light, dark or #rrggbb.".into());
    }
    let state = call.app.state::<App>();
    let film = state.control.film().ok_or("There is no recording yet. Start with record_start.")?;
    if a.discard {
        cut(&call.app, Cut::Drop).await;
        *state.control.film.lock().unwrap() = None;
        return Ok("The recording was discarded.".to_string().into());
    }
    let editor = editor(&state, &film)?;
    let mut known = film.titles();
    known.extend(film.log.lock().unwrap().live.as_ref().map(|c| c.name.clone()));
    if let Some(odd) = a.chapters.iter().flatten().find(|c| !known.contains(c)) {
        return Err(format!("There is no chapter called \"{odd}\". Chapters: {}.", known.join(", ")));
    }
    if known.is_empty() {
        return Err("Every chapter was thrown away. Film one with chapter.".into());
    }
    // La ruta se comprueba antes de cortar: así un error no deja a medias la grabación.
    let file = match &a.save {
        Some(path) => call.output(path, &name(&editor).await?, a.overwrite)?,
        None => destination(&editor).await?,
    };
    cut(&call.app, Cut::Keep).await;
    let options = json!({"format": format, "zoom": zoom, "background": background, "gif": a.gif, "realTime": a.real_time, "quality": quality, "chapters": a.chapters});
    let made = produce(&film, &editor, file, options, |done| call.progress((done * 100.0).round(), 100.0, "Rendering the video")).await;
    let made = made.map_err(|e| format!("The video could not be made: {e}. The recording is kept: call record_stop to try again."))?;
    let mut said: Vec<_> = made.files.iter().map(|(file, size)| {
        let shape = if file.extension().is_some_and(|e| e == "mp4") { format!("{:.1} s, {}×{}, ", made.info["seconds"].as_f64().unwrap_or_default(), made.info["width"], made.info["height"]) } else { String::new() };
        format!("Saved to {} ({shape}{:.1} MB)", call.say(file), *size as f64 / 1e6)
    }).collect();
    let parts: Vec<_> = made.info["chapters"].as_array().into_iter().flatten().map(|c| format!("\"{}\" at {:.1} s", c["name"].as_str().unwrap_or_default(), c["at"].as_f64().unwrap_or_default())).collect();
    if parts.len() > 1 {
        said.push(format!("Chapters: {}. If one is wrong, film only that one again: chapter with its name, act, record_stop.", parts.join(", ")));
    }
    said.push("The images show the video at every caption, notice and step, with their time. Look at them to make sure it tells what it should; video_frame shows any other second at full size. Calling record_stop again makes another version of the same recording, with other options.".into());
    let mut reply = Reply::from(said.join("\n"));
    reply.images = made.info["sheets"].as_array().into_iter().flatten().filter_map(|s| Some(("image/jpeg", s.as_str()?.to_string()))).collect();
    Ok(reply)
}

/// Un teléfono abierto de los que salen en la grabación: su interfaz es quien monta.
fn editor(state: &App, film: &Film) -> Result<Arc<Phone>> {
    film.everyone().iter().find_map(|id| state.phone(id)).ok_or("Every recorded phone was closed. Open one again and try once more.".into())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    second: f64,
    save: Option<String>,
    #[serde(default)]
    overwrite: bool,
}

/// Un instante del último video montado, a tamaño completo.
pub async fn frame(call: &Call, a: Frame) -> Result<Reply> {
    let state = call.app.state::<App>();
    let film = state.control.film().ok_or("There is no recording yet. Start with record_start.")?;
    let mut options = film.options.lock().unwrap().clone();
    if film.rolling() || options.is_null() {
        return Err("Finish the video first with record_stop.".into());
    }
    let editor = editor(&state, &film)?;
    let file = match &a.save {
        Some(path) => Some(call.output(path, &name(&editor).await?.replace(".mp4", ".png"), a.overwrite)?),
        None => None,
    };
    options["still"] = a.second.into();
    options["png"] = file.is_some().into();
    let _busy = editor.busy("Mira el video");
    let made = editor.ui_for(120, &format!("mwat.produce({options})")).await?;
    let mut said = format!("Second {:.1} of {:.1}.", made["at"].as_f64().unwrap_or_default(), made["seconds"].as_f64().unwrap_or_default());
    if let Some(file) = file {
        let data = base64::engine::general_purpose::STANDARD.decode(made["png"].as_str().unwrap_or_default()).map_err(|e| e.to_string())?;
        std::fs::write(&file, data).map_err(|e| format!("The image can't be saved in {}: {e}", call.say(&file)))?;
        said += &format!(" Saved to {}", call.say(&file));
    }
    let mut reply = Reply::from(said);
    reply.images.push(("image/jpeg", made["picture"].as_str().unwrap_or_default().into()));
    Ok(reply)
}

/// Nombre de un video: el sitio y la hora.
async fn name(phone: &Phone) -> Result<String> {
    let host = tauri::Url::parse(&phone.record().address).ok().and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_string()));
    Ok(format!("{}-{}.mp4", host.unwrap_or("demo".into()), phone.ui("mwat.stamp()").await?.as_str().unwrap_or_default()))
}

/// Dónde se guarda un video si nadie dice otra cosa.
pub async fn destination(phone: &Phone) -> Result<PathBuf> {
    let folder = phone.state().media("mp4");
    std::fs::create_dir_all(&folder).map_err(|e| format!("The folder {} can't be created: {e}", folder.display()))?;
    Ok(folder.join(name(phone).await?))
}

/// Un video terminado: sus archivos con su tamaño, y lo que cuenta el estudio de él.
pub struct Made {
    pub files: Vec<(PathBuf, u64)>,
    pub info: Value,
}

/// Un montaje en curso. Termine bien, mal o porque a quien lo pidió ya no le interesa, no deja restos.
struct Editing {
    film: Arc<Film>,
    /// Quien monta, mientras no haya terminado.
    editor: Option<Arc<Phone>>,
    parts: Vec<PathBuf>,
}

impl Drop for Editing {
    fn drop(&mut self) {
        self.film.output.lock().unwrap().clear();
        for part in &self.parts {
            let _ = std::fs::remove_file(part);
        }
        if let Some(phone) = self.editor.take() {
            tauri::async_runtime::spawn(async move { phone.ui("mwat.abandon()").await });
        }
    }
}

/// Monta el video y lo guarda. Se escribe aparte y se pone en su sitio al terminar.
pub async fn produce(film: &Arc<Film>, editor: &Arc<Phone>, file: PathBuf, options: Value, progress: impl Fn(f64)) -> Result<Made> {
    let _busy = editor.busy("Prepara el video");
    let kinds: &[&str] = if options["gif"] == true { &["mp4", "gif"] } else { &["mp4"] };
    let part = |kind: &str| file.with_extension(format!("{kind}.part"));
    let problem = |e: std::io::Error| format!("{}: {e}", file.display());
    let mut editing = Editing { film: film.clone(), editor: None, parts: kinds.iter().map(|kind| part(kind)).collect() };
    for kind in kinds {
        let new = File::create(part(kind)).map_err(problem)?;
        film.output.lock().unwrap().insert(kind.to_string(), new);
    }
    editing.editor = Some(editor.clone());
    let mut done = film.progress.subscribe();
    let result = {
        let order = format!("mwat.produce({options})");
        let work = editor.ui_for(1800, &order);
        tokio::pin!(work);
        loop {
            tokio::select! {
                result = &mut work => break result,
                _ = done.changed() => progress(*done.borrow_and_update()),
            }
        }
    };
    editing.editor = None;
    let info = result?;
    film.output.lock().unwrap().clear();
    let mut files = vec![];
    for kind in kinds {
        let to = file.with_extension(kind);
        std::fs::rename(part(kind), &to).map_err(problem)?;
        let size = std::fs::metadata(&to).map(|m| m.len()).unwrap_or_default();
        files.push((to, size));
    }
    *film.saved.lock().unwrap() = Some(files[0].0.clone());
    *film.options.lock().unwrap() = options;
    Ok(Made { files, info })
}
