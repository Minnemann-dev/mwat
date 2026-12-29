//! Puente con el Chrome DevTools Protocol del WebView2 que muestra el sitio.
use serde_json::Value;
use crate::address;
use tauri::{Runtime, Webview};
use webview2_com::{
    CallDevToolsProtocolMethodCompletedHandler, DevToolsProtocolEventReceivedEventHandler,
    Microsoft::Web::WebView2::Win32::{ICoreWebView2_14, COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_ALWAYS_ALLOW},
    ServerCertificateErrorDetectedEventHandler,
};
use windows::core::{Interface, HSTRING, PWSTR};

/// Llama a un método CDP y espera su respuesta.
pub async fn call<R: Runtime>(
    site: &Webview<R>,
    method: &str,
    params: Value,
) -> Result<Value, String> {
    let (tx, mut rx) = tauri::async_runtime::channel::<Result<Value, String>>(1);
    let name = method.to_string();
    site.with_webview(move |wv| {
        let on_error = tx.clone();
        let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
            move |status, json: String| {
                let result = match status {
                    Ok(()) => serde_json::from_str(&json).map_err(|e| e.to_string()),
                    Err(e) if json.is_empty() => Err(e.message()),
                    Err(_) => Err(json),
                };
                let _ = tx.try_send(result);
                Ok(())
            },
        ));
        let started = unsafe {
            wv.controller().CoreWebView2().and_then(|core| {
                core.CallDevToolsProtocolMethod(
                    &HSTRING::from(name.as_str()),
                    &HSTRING::from(params.to_string()),
                    &handler,
                )
            })
        };
        if let Err(e) = started {
            let _ = on_error.try_send(Err(e.message()));
        }
    })
    .map_err(|e| e.to_string())?;
    rx.recv()
        .await
        .unwrap_or_else(|| Err("el visor se cerró".into()))
        .map_err(|e| format!("{method}: {e}"))
}

/// Acepta certificados hechos en casa, pero solo de direcciones locales.
pub fn trust_local<R: Runtime>(site: &Webview<R>) -> tauri::Result<()> {
    site.with_webview(|wv| {
        let handler = ServerCertificateErrorDetectedEventHandler::create(Box::new(|_, args| {
            if let Some(args) = args {
                let mut raw = PWSTR::null();
                unsafe { args.RequestUri(&mut raw)? };
                if webview2_com::take_pwstr(raw).parse().is_ok_and(|url| address::is_private(&url)) {
                    unsafe { args.SetAction(COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_ALWAYS_ALLOW)? };
                }
            }
            Ok(())
        }));
        let mut token = 0;
        let core = unsafe { wv.controller().CoreWebView2() }.and_then(|c| c.cast::<ICoreWebView2_14>());
        if let Err(e) = core.and_then(|c| unsafe { c.add_ServerCertificateErrorDetected(&handler, &mut token) }) {
            eprintln!("certificados: {e}");
        }
    })
}

/// Suscribe `handler` a varios eventos CDP. Se ejecuta en el hilo principal.
pub fn subscribe<R: Runtime>(
    site: &Webview<R>,
    events: &'static [&'static str],
    handler: impl Fn(&str, Value) + Send + Sync + 'static,
) -> tauri::Result<()> {
    let handler = std::sync::Arc::new(handler);
    site.with_webview(move |wv| {
        let Ok(core) = (unsafe { wv.controller().CoreWebView2() }) else {
            return;
        };
        for event in events {
            let handler = handler.clone();
            let callback =
                DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut raw = PWSTR::null();
                        unsafe { args.ParameterObjectAsJson(&mut raw)? };
                        let json = webview2_com::take_pwstr(raw);
                        if let Ok(value) = serde_json::from_str(&json) {
                            handler(event, value);
                        }
                    }
                    Ok(())
                }));
            let mut token = 0;
            let result = unsafe {
                core.GetDevToolsProtocolEventReceiver(&HSTRING::from(*event))
                    .and_then(|r| r.add_DevToolsProtocolEventReceived(&callback, &mut token))
            };
            if let Err(e) = result {
                eprintln!("no se pudo escuchar {event}: {e}");
            }
        }
    })
}
