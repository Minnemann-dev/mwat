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

/// Una grabación, en curso o terminada. La última se conserva para poder montarla de otra forma.
pub struct Film {
    pub phones: Vec<String>,
    /// La empezó el usuario, y no la IA.
    pub by_hand: bool,
    /// Hora desde la que se cuenta todo lo demás.
    epoch: f64,
    /// Los cuadros, uno tras otro. Windows borra el archivo al cerrarlo, aunque la app se caiga.
    tape: File,
    log: Mutex<Log>,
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
    events: Vec<Value>,
    begin: f64,
    end: Option<f64>,
}

impl Film {
    fn new(phones: Vec<String>, by_hand: bool) -> std::io::Result<Self> {
        let path = std::env::temp_dir().join(format!("mwat-{}.film", uuid::Uuid::new_v4().simple()));
        let tape = OpenOptions::new().read(true).write(true).create_new(true)
            .share_mode((FILE_SHARE_READ | FILE_SHARE_DELETE).0)
            .custom_flags(FILE_FLAG_DELETE_ON_CLOSE.0)
            .open(path)?;
        Ok(Self { phones, by_hand, epoch: now(), tape, log: Default::default(), output: Default::default(), progress: Default::default(), saved: Default::default() })
    }

    pub fn rolling(&self) -> bool {
        self.log.lock().unwrap().end.is_none()
    }

    /// Lleva grabando más de lo razonable.
    pub fn expired(&self) -> bool {
        now() - self.epoch > LONGEST
    }

    /// Anota algo que acaba de pasar.
    pub fn note(&self, phone: usize, kind: &str, mut event: Value) {
        event["t"] = (now() - self.epoch).into();
        event["phone"] = phone.into();
        event["kind"] = kind.into();
        let mut log = self.log.lock().unwrap();
        if log.end.is_none() {
            log.events.push(event);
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
        if log.end.is_some() || !self.tape.seek_write(picture, at).is_ok_and(|n| n == picture.len()) {
            return;
        }
        let n = log.cuts.len();
        log.cuts.push((at, picture.len()));
        log.size += picture.len() as u64;
        // La hora del cuadro es la de cuando se dibujó, no la de cuando llegó.
        let t = info["timestamp"].as_f64().map_or(now(), |t| t.min(now())) - self.epoch;
        log.events.push(json!({"t": t, "phone": phone, "kind": "frame", "n": n, "w": info["deviceWidth"], "h": info["deviceHeight"]}));
    }

    fn frames(&self, phone: usize) -> usize {
        self.log.lock().unwrap().events.iter().filter(|e| e["kind"] == "frame" && e["phone"] == phone).count()
    }

    /// Todo lo ocurrido, para el montaje.
    pub fn script(&self) -> Value {
        let log = self.log.lock().unwrap();
        json!({"events": log.events, "begin": log.begin, "end": log.end.unwrap_or(now() - self.epoch)})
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

    /// Deja de grabar este teléfono y le devuelve su aspecto normal.
    async fn unfilm(&self) {
        *self.agent.reel.film.lock().unwrap() = None;
        self.agent.reel.newest.send_replace(None);
        self.agent.reel.shown.store(0, SeqCst);
        if let Ok(site) = self.site() {
            let _ = cdp::call(&site, "Page.stopScreencast", json!({})).await;
        }
        let _ = self.ui("mwat.film(false)").await;
    }
}

impl super::Control {
    /// La última grabación.
    pub fn film(&self) -> Option<Arc<Film>> {
        self.film.lock().unwrap().clone()
    }
}

/// Termina la grabación en curso, si la hay. Queda guardada para montarla.
pub async fn cut(app: &tauri::AppHandle) -> Option<Arc<Film>> {
    let state = app.state::<App>();
    let film = state.control.film()?;
    {
        let mut log = film.log.lock().unwrap();
        if log.end.is_some() {
            return Some(film.clone());
        }
        log.end = Some(now() - film.epoch);
    }
    for id in &film.phones {
        if let Some(phone) = state.phone(id) {
            phone.unfilm().await;
        }
    }
    Some(film)
}

/// Empieza a grabar unos teléfonos que ya tienen una página abierta.
pub async fn roll(app: &tauri::AppHandle, phones: &[Arc<Phone>], by_hand: bool) -> Result<Arc<Film>> {
    let film = Film::new(phones.iter().map(|p| p.id.clone()).collect(), by_hand).map_err(|e| format!("The recording can't be saved: {e}"))?;
    let film = Arc::new(film);
    *app.state::<App>().control.film.lock().unwrap() = Some(film.clone());
    let begin = async {
        for (i, phone) in phones.iter().enumerate() {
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
        cut(app).await;
        *app.state::<App>().control.film.lock().unwrap() = None;
        return Err(e);
    }
    film.log.lock().unwrap().begin = now() - film.epoch;
    Ok(film)
}

// --- Herramientas ------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Start {
    phones: Option<Vec<String>>,
}

pub async fn start(call: &Call, a: Start) -> Result<Reply> {
    let state = call.app.state::<App>();
    if state.control.film().is_some_and(|f| f.rolling()) {
        return Err("A recording is already in progress. End it with record_stop.".into());
    }
    let names = a.phones.filter(|n| !n.is_empty()).map_or(vec![None], |n| n.into_iter().map(Some).collect());
    let mut phones: Vec<Arc<Phone>> = vec![];
    for name in &names {
        let phone = call.phone(name).await?;
        phone.open_page().await.map_err(|e| format!("{}: {e}", phone.record().name))?;
        if !phones.iter().any(|p| p.id == phone.id) {
            phones.push(phone);
        }
    }
    if phones.len() > 3 {
        return Err("Up to 3 phones fit in a video.".into());
    }
    roll(&call.app, &phones, false).await?;
    let names: Vec<_> = phones.iter().map(|p| format!("\"{}\"", p.record().name)).collect();
    Ok(format!(
        "Recording {}. From now on taps, typing and scrolling happen at a pace people can follow. The time you spend thinking or reading is cut out of the video, so take as long as you need. To hold the picture, use wait with seconds. End with record_stop.",
        names.join(" and ")
    ).into())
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
    let phone = call.phone(&a.phone).await?;
    let Some((_, i)) = phone.agent.reel.film() else { return Err(format!("{} is not being recorded.", phone.record().name)) };
    let (zone, said) = match (&a.target, &a.area) {
        (Some(_), Some(_)) => return Err("Use only one of target and area.".into()),
        (None, None) => (Value::Null, "The video goes back to showing the whole phone.".to_string()),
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
    film.note(i, "camera", json!({"zone": zone}));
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
    let background = a.background.clone().unwrap_or("tone".into());
    let hex = background.strip_prefix('#').is_some_and(|h| h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()));
    if !hex && !matches!(background.as_str(), "tone" | "light" | "dark") {
        return Err("background must be tone, light, dark or #rrggbb.".into());
    }
    let state = call.app.state::<App>();
    let film = state.control.film().ok_or("There is no recording yet. Start with record_start.")?;
    if a.discard {
        cut(&call.app).await;
        *state.control.film.lock().unwrap() = None;
        return Ok("The recording was discarded.".to_string().into());
    }
    let editor = film.phones.iter().find_map(|id| state.phone(id)).map_or_else(|| Err("Every recorded phone was closed. Open one again and call record_stop.".to_string()), Ok)?;
    // La ruta se comprueba antes de cortar: así un error no deja a medias la grabación.
    let file = match &a.save {
        Some(path) => call.output(path, &name(&editor).await?, a.overwrite)?,
        None => destination(&editor).await?,
    };
    cut(&call.app).await;
    let options = json!({"format": format, "zoom": zoom, "background": background, "gif": a.gif, "realTime": a.real_time});
    let made = produce(&film, &editor, file, options, |done| call.progress((done * 100.0).round(), 100.0, "Rendering the video")).await;
    let made = made.map_err(|e| format!("The video could not be made: {e}. The recording is kept: call record_stop to try again."))?;
    let mut said: Vec<_> = made.files.iter().map(|(file, size)| {
        let shape = if file.extension().is_some_and(|e| e == "mp4") { format!("{:.1} s, {}×{}, ", made.info["seconds"].as_f64().unwrap_or_default(), made.info["width"], made.info["height"]) } else { String::new() };
        format!("Saved to {} ({shape}{:.1} MB)", file.display(), *size as f64 / 1e6)
    }).collect();
    said.push("The image shows moments of the video, with their time. Look at it to make sure the video tells what it should. Calling record_stop again makes another version of the same recording, with other options.".into());
    let mut reply = Reply::from(said.join("\n"));
    if let Some(sheet) = made.info["sheet"].as_str() {
        reply.images.push(("image/jpeg", sheet.into()));
    }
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
    Ok(Made { files, info })
}
