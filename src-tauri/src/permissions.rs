//! Permisos de cada sitio: ubicación, cámara y demás. El navegador los guarda en el perfil de cada
//! teléfono y, una vez decididos, no vuelve a preguntar. Aquí se consultan y se cambian.
use serde::Serialize;
use std::{cell::RefCell, collections::HashMap};
use tauri::{async_runtime::channel, webview::PlatformWebview, Url, Webview};
use webview2_com::{
    take_pwstr, GetNonDefaultPermissionSettingsCompletedHandler,
    Microsoft::Web::WebView2::Win32::{
        ICoreWebView2, ICoreWebView2PermissionSettingCollectionView, ICoreWebView2Profile4, ICoreWebView2_13,
        COREWEBVIEW2_PERMISSION_KIND as Kind, COREWEBVIEW2_PERMISSION_KIND_CAMERA as CAMERA,
        COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ as CLIPBOARD, COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION as LOCATION,
        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE as MICROPHONE, COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS as NOTIFICATIONS,
        COREWEBVIEW2_PERMISSION_STATE as State, COREWEBVIEW2_PERMISSION_STATE_ALLOW as ALLOW,
        COREWEBVIEW2_PERMISSION_STATE_DEFAULT as ASK, COREWEBVIEW2_PERMISSION_STATE_DENY as BLOCK,
    },
    SetPermissionStateCompletedHandler,
};
use windows::core::{Interface, Result, HSTRING, PWSTR};

pub const KINDS: [(&str, Kind); 5] = [
    ("location", LOCATION),
    ("notifications", NOTIFICATIONS),
    ("camera", CAMERA),
    ("microphone", MICROPHONE),
    ("clipboard", CLIPBOARD),
];

pub fn name(kind: Kind) -> Option<&'static str> {
    KINDS.iter().find(|k| k.1 == kind).map(|k| k.0)
}

fn state(name: &str) -> crate::Result<State> {
    Ok(match name {
        "ask" => ASK,
        "allow" => ALLOW,
        "block" => BLOCK,
        _ => return Err(format!("Estado desconocido: {name}")),
    })
}

/// Un permiso ya decidido.
#[derive(Clone, Serialize, Debug, PartialEq)]
pub struct Decision {
    pub kind: &'static str,
    pub origin: String,
    pub allowed: bool,
    /// Vale hasta que la página se recargue.
    pub brief: bool,
}

thread_local! {
    /// Lo que cada teléfono concedió o negó solo hasta recargar. Vive en el hilo principal.
    static BRIEF: RefCell<HashMap<String, Vec<(Kind, String)>>> = Default::default();
}

/// Sitio al que pertenece una dirección, como lo identifica el navegador.
pub fn origin(url: &str) -> Option<String> {
    let url = Url::parse(url).ok().filter(|u| u.has_host())?;
    Some(url.origin().ascii_serialization())
}

/// Cambia un permiso y avisa con `done` cuando el navegador ya lo aplica.
pub fn apply(core: &ICoreWebView2, kind: Kind, origin: &str, state: State, done: impl FnOnce() + 'static) -> Result<()> {
    let profile = unsafe { core.cast::<ICoreWebView2_13>()?.Profile()? }.cast::<ICoreWebView2Profile4>()?;
    let handler = SetPermissionStateCompletedHandler::create(Box::new(move |_| {
        done();
        Ok(())
    }));
    unsafe { profile.SetPermissionState(kind, &HSTRING::from(origin), state, &handler) }
}

/// Responde a una petición de la página. `brief` la olvida al recargar.
pub fn decide(core: &ICoreWebView2, phone: &str, kind: Kind, origin: &str, allow: bool, brief: bool, done: impl FnOnce() + 'static) -> Result<()> {
    BRIEF.with_borrow_mut(|all| {
        let mine = all.entry(phone.into()).or_default();
        mine.retain(|b| b.0 != kind || b.1 != origin);
        if brief {
            mine.push((kind, origin.into()));
        }
    });
    apply(core, kind, origin, if allow { ALLOW } else { BLOCK }, done)
}

/// Vuelve a preguntar lo que se decidió solo por esta vez.
pub fn expire(core: &ICoreWebView2, phone: &str) {
    for (kind, origin) in BRIEF.with_borrow_mut(|all| all.remove(phone)).unwrap_or_default() {
        if let Err(e) = apply(core, kind, &origin, ASK, || ()) {
            eprintln!("permisos: {e}");
        }
    }
}

/// Lo mismo, al cerrar el teléfono.
pub fn end(site: &Webview, phone: &str) {
    let phone = phone.to_string();
    let _ = site.with_webview(move |wv| {
        if let Ok(core) = unsafe { wv.controller().CoreWebView2() } {
            expire(&core, &phone);
        }
    });
}

/// Hace algo con el navegador en el hilo principal y espera su resultado.
async fn on_core<T: Send + 'static>(
    site: &Webview,
    work: impl FnOnce(&ICoreWebView2, Box<dyn FnOnce(T)>) -> Result<()> + Send + 'static,
) -> crate::Result<T> {
    let (tx, mut rx) = channel::<std::result::Result<T, String>>(2);
    site.with_webview(move |wv: PlatformWebview| {
        let answer = tx.clone();
        let done = Box::new(move |value| drop(answer.try_send(Ok(value))));
        if let Err(e) = unsafe { wv.controller().CoreWebView2() }.and_then(|core| work(&core, done)) {
            let _ = tx.try_send(Err(e.message()));
        }
    })
    .map_err(|e| e.to_string())?;
    rx.recv().await.unwrap_or_else(|| Err("El visor se cerró".into()))
}

pub async fn set(site: &Webview, phone: &str, kind: &str, origin: &str, to: &str) -> crate::Result<()> {
    let kind = KINDS.iter().find(|k| k.0 == kind).ok_or_else(|| format!("Permiso desconocido: {kind}"))?.1;
    let (phone, origin, to) = (phone.to_string(), origin.to_string(), state(to)?);
    on_core(site, move |core, done| {
        BRIEF.with_borrow_mut(|all| all.get_mut(&phone).map(|mine| mine.retain(|b| b.0 != kind || b.1 != origin)));
        apply(core, kind, &origin, to, move || done(()))
    })
    .await
}

fn read(list: Option<ICoreWebView2PermissionSettingCollectionView>, brief: &[(Kind, String)]) -> Result<Vec<Decision>> {
    let Some(list) = list else { return Ok(vec![]) };
    let mut count = 0;
    unsafe { list.Count(&mut count)? };
    let mut all = vec![];
    for i in 0..count {
        let (mut kind, mut url, mut state) = (Kind::default(), PWSTR::null(), State::default());
        unsafe {
            let item = list.GetValueAtIndex(i)?;
            item.PermissionKind(&mut kind)?;
            item.PermissionOrigin(&mut url)?;
            item.PermissionState(&mut state)?;
        }
        if let (Some(name), Some(origin)) = (name(kind), origin(&take_pwstr(url))) {
            let brief = brief.iter().any(|b| b.0 == kind && b.1 == origin);
            all.push(Decision { kind: name, origin, allowed: state == ALLOW, brief });
        }
    }
    Ok(all)
}

/// Todo lo decidido en este teléfono; lo que no aparece se pregunta.
pub async fn list(site: &Webview, phone: &str) -> crate::Result<Vec<Decision>> {
    let phone = phone.to_string();
    on_core(site, move |core, done| {
        let profile = unsafe { core.cast::<ICoreWebView2_13>()?.Profile()? }.cast::<ICoreWebView2Profile4>()?;
        let brief = BRIEF.with_borrow(|all| all.get(&phone).cloned()).unwrap_or_default();
        let handler = GetNonDefaultPermissionSettingsCompletedHandler::create(Box::new(move |_, list| {
            done(read(list, &brief).unwrap_or_default());
            Ok(())
        }));
        unsafe { profile.GetNonDefaultPermissionSettings(&handler) }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::origin;

    #[test]
    fn origenes() {
        assert_eq!(origin("http://localhost:4599/cuenta?x=1").as_deref(), Some("http://localhost:4599"));
        assert_eq!(origin("https://Ejemplo.com").as_deref(), Some("https://ejemplo.com"), "el puerto habitual no se escribe");
        assert_eq!(origin("about:blank"), None);
        assert_eq!(origin(""), None);
    }
}
