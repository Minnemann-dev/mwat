//! `alert()`, `confirm()` y `prompt()` de la página. El diálogo del navegador es más ancho que un
//! teléfono y quedaría cortado, así que lo dibuja la interfaz. Aquí se guarda la pregunta, con la
//! página detenida, hasta que llega la respuesta.
use serde_json::{json, Value};
use std::{cell::RefCell, collections::HashMap};
use tauri::{Runtime, Webview};
use webview2_com::{
    take_pwstr,
    Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Deferral, ICoreWebView2ScriptDialogOpeningEventArgs,
        COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT, COREWEBVIEW2_SCRIPT_DIALOG_KIND_CONFIRM,
        COREWEBVIEW2_SCRIPT_DIALOG_KIND_PROMPT,
    },
    ScriptDialogOpeningEventHandler,
};
use windows::core::{Result, HSTRING, PWSTR};

type Question = (ICoreWebView2ScriptDialogOpeningEventArgs, ICoreWebView2Deferral);

thread_local! {
    /// Por teléfono. Los objetos de WebView2 pertenecen al hilo principal.
    static OPEN: RefCell<HashMap<String, Question>> = Default::default();
}

pub fn listen<R: Runtime>(site: &Webview<R>, id: String, show: impl Fn(Value) + Send + 'static) -> tauri::Result<()> {
    site.with_webview(move |wv| {
        let handler = ScriptDialogOpeningEventHandler::create(Box::new(move |_, args| {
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
            OPEN.with_borrow_mut(|open| open.insert(id.clone(), (args, wait)));
            show(json!({"kind": kind, "url": take_pwstr(url), "message": take_pwstr(message), "value": take_pwstr(value)}));
            Ok(())
        }));
        let mut token = 0;
        let ready = unsafe { wv.controller().CoreWebView2() }.and_then(|core| unsafe {
            core.Settings()?.SetAreDefaultScriptDialogsEnabled(false)?;
            core.add_ScriptDialogOpening(&handler, &mut token)
        });
        if let Err(e) = ready {
            eprintln!("diálogos: {e}");
        }
    })
}

/// Responde a la página para que siga.
pub fn answer(id: &str, accept: bool, text: &str) -> Result<()> {
    let Some((args, wait)) = forget(id) else { return Ok(()) };
    unsafe {
        if accept {
            args.SetResultText(&HSTRING::from(text))?;
            args.Accept()?;
        }
        wait.Complete()
    }
}

pub fn forget(id: &str) -> Option<Question> {
    OPEN.with_borrow_mut(|open| open.remove(id))
}
