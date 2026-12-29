//! Copia la sesión de un teléfono a otro: cookies de todo el perfil y datos del sitio abierto.
//! Vive solo en memoria, no pasa por la interfaz y no se registra. Lo único que se guarda, y
//! cifrado, son las cookies que el navegador olvidaría al cerrarse.
use crate::{
    cdp,
    permissions::{self, Decision},
    Result,
};
use base64::Engine;
use serde_json::{json, Value};
use std::time::Duration;
use tauri::Webview;

const SCRIPT: &str = include_str!("session.js");
/// Página vacía que se sirve en el origen de destino para poder escribir sus datos.
const BLANK: &str = "/.mwat-session";

pub struct Session {
    cookies: Vec<Value>,
    data: Option<Value>,
    permissions: Vec<Decision>,
    /// Lo que no se pudo copiar, para avisar.
    pub lost: Vec<String>,
}

pub fn is_blank(url: &str) -> bool {
    url.ends_with(BLANK)
}

/// Pasa una cookie leída al formato que se usa para escribirla.
fn cookie(mut c: Value) -> Value {
    if let Some(c) = c.as_object_mut() {
        for extra in ["size", "session", "partitionKeyOpaque"] {
            c.remove(extra);
        }
        // Las cookies de sesión llegan con -1, que al escribir significaría caducada.
        if c.get("expires").and_then(Value::as_f64).is_none_or(|e| e <= 0.0) {
            c.remove("expires");
        }
    }
    c
}

/// Ejecuta `read()` o `write(datos)` de `session.js` en el documento actual.
async fn run(site: &Webview, call: &str) -> Result<Value> {
    let tree = cdp::call(site, "Page.getFrameTree", json!({})).await?;
    let frame = &tree["frameTree"]["frame"]["id"];
    let world = cdp::call(site, "Page.createIsolatedWorld", json!({"frameId": frame, "worldName": "mwat"})).await?;
    let out = cdp::call(
        site,
        "Runtime.evaluate",
        json!({"contextId": world["executionContextId"], "expression": format!("{SCRIPT}.{call}"),
               "awaitPromise": true, "returnByValue": true}),
    )
    .await?;
    match out.get("exceptionDetails") {
        Some(_) => Err("No se pudieron leer los datos del sitio".into()),
        None => Ok(out["result"]["value"].clone()),
    }
}

async fn read_cookies(site: &Webview) -> Result<Vec<Value>> {
    let mut all = cdp::call(site, "Network.getAllCookies", json!({})).await?;
    Ok(serde_json::from_value(all["cookies"].take()).unwrap_or_default())
}

/// Devuelve cuántas no se pudieron escribir.
pub async fn write_cookies(site: &Webview, cookies: Vec<Value>) -> usize {
    if cdp::call(site, "Network.setCookies", json!({"cookies": cookies})).await.is_ok() {
        return 0;
    }
    // Una sola cookie inválida hace fallar el lote: se escriben de una en una.
    let mut failed = 0;
    for c in cookies {
        failed += usize::from(cdp::call(site, "Network.setCookies", json!({"cookies": [c]})).await.is_err());
    }
    failed
}

/// Cookies sin caducidad: el navegador las olvida al cerrarse, aunque la sesión siga viva.
pub async fn temporary(site: &Webview) -> Result<Vec<Value>> {
    let all = read_cookies(site).await?;
    Ok(all.into_iter().filter(|c| c["session"] == true).map(cookie).collect())
}

pub async fn export(site: &Webview, phone: &str) -> Result<Session> {
    let cookies = read_cookies(site).await?.into_iter().map(cookie).collect();
    let mut permissions = permissions::list(site, phone).await?;
    permissions.retain(|p| !p.brief);
    let mut session = Session { cookies, data: None, permissions, lost: vec![] };
    let page = cdp::call(site, "Page.getFrameTree", json!({})).await?;
    if page["frameTree"]["frame"]["url"].as_str().is_some_and(|u| u.starts_with("http")) {
        let mut data = run(site, "read()").await?;
        session.lost = serde_json::from_value(data["lost"].take()).unwrap_or_default();
        session.data = Some(data);
    }
    Ok(session)
}

/// Escribe la sesión en un perfil nuevo. Devuelve lo que no se pudo copiar.
pub async fn import(site: &Webview, phone: &str, session: Session) -> Vec<String> {
    let mut lost = session.lost;
    for p in session.permissions {
        let to = if p.allowed { "allow" } else { "block" };
        if permissions::set(site, phone, p.kind, &p.origin, to).await.is_err() {
            lost.push(format!("el permiso de {}", p.kind));
        }
    }
    let failed = write_cookies(site, session.cookies).await;
    if failed > 0 {
        lost.push(format!("{failed} cookies"));
    }
    if let Some(data) = session.data {
        match write_data(site, &data).await {
            Ok(more) => lost.extend(more),
            Err(_) => lost.push("los datos guardados del sitio".into()),
        }
        let _ = cdp::call(site, "Fetch.disable", json!({})).await;
    }
    lost
}

async fn write_data(site: &Webview, data: &Value) -> Result<Vec<String>> {
    let url = format!("{}{BLANK}", data["origin"].as_str().ok_or("sin origen")?);
    cdp::call(site, "Fetch.enable", json!({"patterns": [{"urlPattern": url}]})).await?;
    cdp::call(site, "Page.navigate", json!({"url": url})).await?;
    for _ in 0..100 {
        let tree = cdp::call(site, "Page.getFrameTree", json!({})).await?;
        if tree["frameTree"]["frame"]["url"] == url.as_str() {
            let lost = run(site, &format!("write({data})")).await?;
            return Ok(serde_json::from_value(lost).unwrap_or_default());
        }
        let _ = tauri::async_runtime::spawn_blocking(|| std::thread::sleep(Duration::from_millis(30))).await;
    }
    Err("la página de copia no cargó".into())
}

/// Responde a la petición de la página vacía sin salir a la red. Las demás siguen su camino.
pub async fn fulfill(site: &Webview, p: &Value) {
    let request = p["requestId"].clone();
    if !p["request"]["url"].as_str().is_some_and(is_blank) {
        let _ = cdp::call(site, "Fetch.continueRequest", json!({"requestId": request})).await;
        return;
    }
    let body = base64::engine::general_purpose::STANDARD.encode("<!doctype html><title></title>");
    let response = json!({
        "requestId": request, "responseCode": 200, "body": body,
        "responseHeaders": [{"name": "content-type", "value": "text/html"}, {"name": "cache-control", "value": "no-store"}],
    });
    let _ = cdp::call(site, "Fetch.fulfillRequest", response).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convierte_cookies() {
        let read = json!({"name": "s", "value": "1", "domain": "localhost", "path": "/", "expires": -1, "size": 2,
                          "httpOnly": true, "session": true, "priority": "Medium", "sourcePort": 3000});
        let write = json!({"name": "s", "value": "1", "domain": "localhost", "path": "/",
                           "httpOnly": true, "priority": "Medium", "sourcePort": 3000});
        assert_eq!(cookie(read), write);
        assert_eq!(cookie(json!({"name": "s", "expires": 1893456000.5}))["expires"], 1893456000.5);
    }
}
