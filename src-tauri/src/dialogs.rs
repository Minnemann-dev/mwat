//! Lo que la página pregunta: `alert()`, `confirm()`, `prompt()` y permisos como la ubicación. Los
//! avisos del navegador son más anchos que un teléfono y quedarían cortados, así que los dibuja la
//! interfaz. Aquí esperan en fila hasta que llega la respuesta.
use crate::permissions;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    rc::Rc,
};
use tauri::{Runtime, Webview};
use webview2_com::{
    take_pwstr,
    Microsoft::Web::WebView2::Win32::{
        ICoreWebView2, ICoreWebView2Deferral, ICoreWebView2PermissionRequestedEventArgs, ICoreWebView2PermissionRequestedEventArgs3,
        ICoreWebView2ScriptDialogOpeningEventArgs, COREWEBVIEW2_PERMISSION_KIND, COREWEBVIEW2_PERMISSION_STATE_ALLOW,
        COREWEBVIEW2_PERMISSION_STATE_DENY, COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT,
        COREWEBVIEW2_SCRIPT_DIALOG_KIND_CONFIRM, COREWEBVIEW2_SCRIPT_DIALOG_KIND_PROMPT,
    },
    NavigationStartingEventHandler, PermissionRequestedEventHandler, ScriptDialogOpeningEventHandler,
};
use windows::core::{Interface, Result, HSTRING, PWSTR};

enum Question {
    /// La página está detenida hasta que se responda.
    Script(ICoreWebView2ScriptDialogOpeningEventArgs, ICoreWebView2Deferral),
    /// La página sigue funcionando mientras tanto.
    Permission(Permission),
}

struct Permission {
    core: ICoreWebView2,
    args: ICoreWebView2PermissionRequestedEventArgs,
    wait: ICoreWebView2Deferral,
    kind: COREWEBVIEW2_PERMISSION_KIND,
    origin: String,
}

#[derive(Deserialize, Default, Debug, Clone)]
#[serde(default)]
pub struct Reply {
    pub accept: bool,
    /// Lo escrito en un `prompt()`.
    pub text: String,
    /// No volver a preguntar por este permiso.
    pub remember: bool,
}

thread_local! {
    /// Por teléfono. Los objetos de WebView2 pertenecen al hilo principal.
    static OPEN: RefCell<HashMap<String, VecDeque<(Value, Question)>>> = Default::default();
}

/// Pregunta que toca mostrar, o `null`.
pub fn current(id: &str) -> Value {
    OPEN.with_borrow(|open| open.get(id).and_then(|q| q.front()).map(|q| q.0.clone())).unwrap_or_default()
}

fn ask(id: &str, payload: Value, question: Question) {
    OPEN.with_borrow_mut(|open| {
        let line = open.entry(id.into()).or_default();
        // Una página detenida no puede seguir con nada más: su aviso pasa primero.
        let at = if matches!(question, Question::Script(..)) { 0 } else { line.len() };
        line.insert(at, (payload, question));
    });
}

/// `show` recibe la pregunta que toca mostrar, o `null` si ya no queda ninguna.
pub fn listen<R: Runtime>(site: &Webview<R>, id: String, show: impl Fn(Value) + Send + 'static) -> tauri::Result<()> {
    site.with_webview(move |wv| {
        let show = Rc::new(show);
        let (name, tell) = (id.clone(), show.clone());
        let script = ScriptDialogOpeningEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let (mut kind, mut url, mut message, mut value) = (Default::default(), PWSTR::null(), PWSTR::null(), PWSTR::null());
            let wait = unsafe {
                args.Kind(&mut kind)?;
                args.Uri(&mut url)?;
                args.Message(&mut message)?;
                args.DefaultText(&mut value)?;
                args.GetDeferral()?
            };
            let kind = match kind {
                COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT => "alert",
                COREWEBVIEW2_SCRIPT_DIALOG_KIND_CONFIRM => "confirm",
                COREWEBVIEW2_SCRIPT_DIALOG_KIND_PROMPT => "prompt",
                _ => "leave",
            };
            let payload = json!({"kind": kind, "url": take_pwstr(url), "message": take_pwstr(message), "value": take_pwstr(value)});
            ask(&name, payload, Question::Script(args, wait));
            tell(current(&name));
            Ok(())
        }));
        let (name, tell) = (id.clone(), show.clone());
        let permission = PermissionRequestedEventHandler::create(Box::new(move |core, args| {
            let (Some(core), Some(args)) = (core, args) else { return Ok(()) };
            let (mut kind, mut url) = (Default::default(), PWSTR::null());
            unsafe {
                args.PermissionKind(&mut kind)?;
                args.Uri(&mut url)?;
            }
            let url = take_pwstr(url);
            // Lo poco común lo pregunta el propio navegador.
            let (Some(permission), Some(origin)) = (permissions::name(kind), permissions::origin(&url)) else { return Ok(()) };
            let wait = unsafe {
                // Quien lo guarda, o no, es `permissions::decide`.
                args.cast::<ICoreWebView2PermissionRequestedEventArgs3>()?.SetSavesInProfile(false)?;
                args.GetDeferral()?
            };
            let payload = json!({"kind": "permission", "permission": permission, "url": url});
            ask(&name, payload, Question::Permission(Permission { core, args, wait, kind, origin }));
            tell(current(&name));
            Ok(())
        }));
        let leave = NavigationStartingEventHandler::create(Box::new(move |core, _| {
            if let Some(core) = core {
                permissions::expire(&core, &id);
            }
            if drop_permissions(&id) {
                show(current(&id));
            }
            Ok(())
        }));
        let mut token = 0;
        let ready = unsafe { wv.controller().CoreWebView2() }.and_then(|core| unsafe {
            core.Settings()?.SetAreDefaultScriptDialogsEnabled(false)?;
            core.add_ScriptDialogOpening(&script, &mut token)?;
            core.add_PermissionRequested(&permission, &mut token)?;
            core.add_NavigationStarting(&leave, &mut token)
        });
        if let Err(e) = ready {
            eprintln!("diálogos: {e}");
        }
    })
}

/// La página que pedía los permisos ya no está.
fn drop_permissions(id: &str) -> bool {
    OPEN.with_borrow_mut(|open| {
        let Some(line) = open.get_mut(id) else { return false };
        let before = line.len();
        line.retain(|q| matches!(q.1, Question::Script(..)));
        line.len() != before
    })
}

/// El aviso que tenía detenida a la página se cerró solo, por ejemplo al recargar.
pub fn script_closed(id: &str) {
    OPEN.with_borrow_mut(|open| open.get_mut(id).map(|line| line.retain(|q| matches!(q.1, Question::Permission(_)))));
}

/// Responde a la pregunta que está a la vista.
pub fn answer(id: &str, reply: &Reply) -> Result<()> {
    let first = OPEN.with_borrow_mut(|open| open.get_mut(id).and_then(|line| line.pop_front()));
    match first {
        None => Ok(()),
        Some((_, Question::Script(args, wait))) => unsafe {
            if reply.accept {
                args.SetResultText(&HSTRING::from(reply.text.as_str()))?;
                args.Accept()?;
            }
            wait.Complete()
        },
        Some((_, Question::Permission(p))) => {
            unsafe { p.args.SetState(if reply.accept { COREWEBVIEW2_PERMISSION_STATE_ALLOW } else { COREWEBVIEW2_PERMISSION_STATE_DENY })? };
            // Primero el perfil: así `navigator.permissions` ya dice lo mismo cuando la página sigue.
            let wait = p.wait.clone();
            let done = move || drop(unsafe { wait.Complete() });
            permissions::decide(&p.core, id, p.kind, &p.origin, reply.accept, !reply.remember, done).or_else(|e| {
                eprintln!("permisos: {e}");
                unsafe { p.wait.Complete() }
            })
        }
    }
}

/// Descarta el aviso que tiene detenida a la página.
pub fn dismiss(id: &str) -> Result<()> {
    let stopped = OPEN.with_borrow(|open| open.get(id).and_then(|q| q.front()).is_some_and(|q| matches!(q.1, Question::Script(..))));
    if stopped { answer(id, &Reply::default()) } else { Ok(()) }
}

pub fn forget(id: &str) {
    OPEN.with_borrow_mut(|open| open.remove(id));
}
