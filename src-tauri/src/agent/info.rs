//! Lo que ocurre detrás de la página: consola, red, datos guardados y rendimiento.
use super::{outline::shorten, page, page::brief, Call, Reply};
use crate::{cdp, commands, inspector::Entry, permissions, Result};
use serde::Deserialize;
use serde_json::{json, Value};

/// Valor de JavaScript descrito por el navegador, en una línea.
fn remote(v: &Value) -> String {
    let preview = &v["preview"];
    match v["type"].as_str().unwrap_or_default() {
        "string" => v["value"].as_str().unwrap_or_default().into(),
        "undefined" => "undefined".into(),
        "object" if v["subtype"] == "null" => "null".into(),
        "object" if v["subtype"] != "error" && preview["properties"].is_array() => {
            let list = v["subtype"] == "array";
            let mut all: Vec<String> = preview["properties"].as_array().into_iter().flatten().map(|p| {
                let value = p["value"].as_str().unwrap_or("…");
                let value = if p["type"] == "string" { format!("\"{value}\"") } else { value.into() };
                if list { value } else { format!("{}: {value}", p["name"].as_str().unwrap_or_default()) }
            }).collect();
            if preview["overflow"] == true {
                all.push("…".into());
            }
            if list { format!("[{}]", all.join(", ")) } else { format!("{{{}}}", all.join(", ")) }
        }
        _ => match (v["unserializableValue"].as_str(), v["description"].as_str(), &v["value"]) {
            (Some(s), ..) | (_, Some(s), _) => s.into(),
            (.., value) => value.to_string(),
        },
    }
}

/// Texto de un mensaje de la consola.
pub fn message(item: &Value) -> String {
    let args: Vec<String> = item["args"].as_array().into_iter().flatten().map(remote).collect();
    // `%s`, `%c` y compañía: se deja lo que diría el mensaje, sin los estilos.
    let text = if args.first().is_some_and(|a| a.contains('%')) {
        let mut rest = args[1..].iter();
        let mut out = String::new();
        let mut chars = args[0].chars().peekable();
        while let Some(c) = chars.next() {
            match (c, chars.peek()) {
                ('%', Some('c')) => { chars.next(); rest.next(); }
                ('%', Some('s' | 'd' | 'i' | 'f' | 'o' | 'O')) => { chars.next(); out += rest.next().map_or("", String::as_str); }
                _ => out.push(c),
            }
        }
        rest.fold(out, |all, next| all + " " + next)
    } else {
        args.join(" ")
    };
    let text = if text.is_empty() { item["text"].as_str().unwrap_or_default() } else { &text };
    match (item["source"].as_str().filter(|s| !s.is_empty()), item["line"].as_u64()) {
        (Some(source), Some(line)) => format!("{text}  ({}:{})", source.rsplit('/').next().unwrap_or(source), line + 1),
        _ => text.into(),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Console {
    phone: Option<String>,
    #[serde(default)]
    errors: bool,
    find: Option<String>,
    limit: Option<usize>,
}

pub async fn console(call: &Call, a: Console) -> Result<Reply> {
    let phone = call.phone(&a.phone).await?;
    let items = phone.inspector.lock().unwrap().console.clone();
    let find = a.find.unwrap_or_default().to_lowercase();
    let lines: Vec<String> = items
        .iter()
        .filter(|i| !matches!(i["level"].as_str(), Some("input" | "result")))
        .filter(|i| !a.errors || matches!(i["level"].as_str(), Some("error" | "assert" | "warning")))
        .map(|i| format!("[{}] {}", i["level"].as_str().unwrap_or("log"), shorten(&message(i), 2_000)))
        .filter(|l| l.to_lowercase().contains(&find))
        .collect();
    if lines.is_empty() {
        return Ok(if items.is_empty() { "The console is empty." } else { "Nothing in the console matches." }.to_string().into());
    }
    let skip = lines.len().saturating_sub(a.limit.unwrap_or(50));
    let more = if skip > 0 { format!("({skip} older messages not shown)\n") } else { String::new() };
    Ok(format!("{more}{}", lines[skip..].join("\n")).into())
}

const SECRET: &[&str] = &["cookie", "set-cookie", "authorization", "proxy-authorization", "x-api-key", "x-auth-token", "x-csrf-token"];

fn size(bytes: u64) -> String {
    match bytes {
        0..1_000 => format!("{bytes} B"),
        1_000..1_000_000 => format!("{:.1} kB", bytes as f64 / 1e3),
        _ => format!("{:.1} MB", bytes as f64 / 1e6),
    }
}

/// Lo que el inspector dice en español, para la IA.
pub fn failure(e: &str) -> String {
    e.replace("Cancelada", "canceled").replace("Bloqueada", "blocked")
}

/// Si salió mal. Lo que la propia página cancela no cuenta.
fn failed(e: &Entry) -> bool {
    let error = e.error.as_ref().is_some_and(|e| e != "Cancelada");
    (error || e.status.is_some_and(|s| s >= 400)) && !e.url.ends_with("/favicon.ico")
}

fn line(e: &Entry, home: &str) -> String {
    let result = match (&e.error, e.status) {
        (Some(e), _) => format!("failed: {}", failure(e)),
        (_, Some(s)) => s.to_string(),
        _ => "pending".into(),
    };
    let mut notes = vec![];
    notes.extend(e.duration.map(|d| format!("{d:.0} ms")));
    if e.from_cache { notes.push("cache".into()) } else { notes.extend(e.size.map(size)) }
    if !e.mime.is_empty() { notes.push(e.mime.clone()) }
    format!("#{} {} {} → {result}  {}", e.key, e.method, brief(&e.url, home), notes.join(", "))
}

fn headers(all: &Value, full: bool) -> String {
    let line = |(name, value): (&String, &Value)| {
        let value = value.as_str().unwrap_or_default();
        let hide = !full && SECRET.contains(&name.to_lowercase().as_str());
        format!("  {name}: {}", if hide { format!("({} characters hidden; use full to see them)", value.chars().count()) } else { value.replace('\n', "\n    ") })
    };
    all.as_object().into_iter().flatten().map(line).collect::<Vec<_>>().join("\n")
}

/// Un JSON se lee mejor con sangría.
fn body(text: &str, limit: usize) -> String {
    let pretty = serde_json::from_str::<Value>(text).ok().and_then(|v| serde_json::to_string_pretty(&v).ok());
    let text = pretty.as_deref().filter(|p| p.len() <= limit).unwrap_or(text);
    let count = text.chars().count();
    if count > limit { format!("{}\n… (cut: {count} characters in total)", shorten(text, limit)) } else { text.into() }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Network {
    phone: Option<String>,
    request: Option<u64>,
    find: Option<String>,
    kind: Option<String>,
    #[serde(default)]
    failed: bool,
    limit: Option<usize>,
    #[serde(default)]
    full: bool,
}

pub async fn network(call: &Call, a: Network) -> Result<Reply> {
    let phone = call.phone(&a.phone).await?;
    let home = phone.record().address;
    let Some(key) = a.request else {
        let kinds: &[&str] = match a.kind.as_deref().unwrap_or("all") {
            "all" => &[],
            "api" => &["Fetch", "XHR", "EventSource", "WebSocket"],
            "page" => &["Document"],
            "script" => &["Script"],
            "style" => &["Stylesheet"],
            "image" => &["Image", "Media"],
            "font" => &["Font"],
            other => return Err(format!("Unknown kind: {other}. Use all, api, page, script, style, image or font.")),
        };
        let find = a.find.unwrap_or_default().to_lowercase();
        let lines: Vec<String> = {
            let all = phone.inspector.lock().unwrap();
            let wanted = |e: &&Entry| {
                (kinds.is_empty() || kinds.contains(&e.kind.as_str()))
                    && (!a.failed || failed(e))
                    && e.url.to_lowercase().contains(&find)
                    && !e.url.starts_with("data:")
            };
            all.entries.iter().filter(wanted).map(|e| line(e, &home)).collect()
        };
        if lines.is_empty() {
            return Ok("No requests match.".to_string().into());
        }
        let skip = lines.len().saturating_sub(a.limit.unwrap_or(40));
        let more = if skip > 0 { format!("({skip} older requests not shown)\n") } else { String::new() };
        return Ok(format!("{more}{}\nFor headers and bodies, call network again with request: <number>.", lines[skip..].join("\n")).into());
    };
    let e = commands::with_body(&phone, key).await.map_err(|_| format!("Request #{key} is no longer in the list: it is cleared when the page changes."))?;
    let limit = if a.full { 200_000 } else { 12_000 };
    let mut out = vec![line(&e, ""), format!("Request headers:\n{}", headers(&e.request_headers, a.full))];
    if let Some(sent) = &e.post_data {
        out.push(format!("Request body:\n{}", body(sent, limit)));
    }
    if e.status.is_some() {
        out.push(format!("Response headers:\n{}", headers(&e.response_headers, a.full)));
        let answer = cdp::call(&phone.site()?, "Network.getResponseBody", json!({"requestId": e.request_id})).await;
        out.push(match answer {
            Ok(r) if r["base64Encoded"] == true => format!("Response body: binary, {}", size(r["body"].as_str().map_or(0, str::len) as u64 * 3 / 4)),
            Ok(r) => format!("Response body:\n{}", body(r["body"].as_str().unwrap_or_default(), limit)),
            Err(_) => "Response body: the browser no longer keeps it.".into(),
        });
    }
    Ok(out.join("\n\n").into())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Storage {
    phone: Option<String>,
    find: Option<String>,
    #[serde(default)]
    full: bool,
}

pub async fn storage(call: &Call, a: Storage) -> Result<Reply> {
    let phone = call.phone(&a.phone).await?;
    phone.open_page().await?;
    let all = commands::stored(&phone).await?;
    let find = a.find.unwrap_or_default().to_lowercase();
    let mut out = vec![];
    let cookies: Vec<String> = all["cookies"].as_array().into_iter().flatten()
        .filter(|c| c["name"].as_str().is_some_and(|n| n.to_lowercase().contains(&find)))
        .map(|c| {
            let value = c["value"].as_str().unwrap_or_default();
            let value = if a.full { value.into() } else { format!("({} characters hidden)", value.chars().count()) };
            let mut notes = vec![format!("{}{}", c["domain"].as_str().unwrap_or_default(), c["path"].as_str().unwrap_or_default())];
            for (key, name) in [("httpOnly", "HttpOnly"), ("secure", "Secure"), ("session", "until the browser closes")] {
                if c[key] == true { notes.push(name.into()) }
            }
            notes.extend(c["sameSite"].as_str().map(|s| format!("SameSite={s}")));
            format!("  {} = {value}  [{}]", c["name"].as_str().unwrap_or_default(), notes.join(", "))
        }).collect();
    out.push(format!("Cookies ({}):\n{}", cookies.len(), cookies.join("\n")));
    for (key, name) in [("local", "localStorage"), ("session", "sessionStorage")] {
        let items: Vec<String> = all[key].as_array().into_iter().flatten()
            .filter(|i| i[0].as_str().is_some_and(|n| n.to_lowercase().contains(&find)))
            .map(|i| {
                let value = i[1].as_str().unwrap_or_default();
                format!("  {} = {}", i[0].as_str().unwrap_or_default(), if a.full { value.into() } else { shorten(value, 200) })
            }).collect();
        out.push(format!("{name} ({}):\n{}", items.len(), items.join("\n")));
    }
    if !a.full && !cookies.is_empty() {
        out.push("Cookie values are secrets: ask for them with full only if you need them.".into());
    }
    Ok(out.join("\n").into())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clear {
    phone: Option<String>,
}

pub async fn clear(call: &Call, a: Clear) -> Result<Reply> {
    let phone = call.phone(&a.phone).await?;
    let _busy = phone.busy("Borra los datos del sitio");
    let origin = permissions::origin(&phone.record().address).ok_or("No page is open in this phone.")?;
    phone.dismiss_dialog();
    let site = phone.site()?;
    cdp::call(&site, "Storage.clearDataForOrigin", json!({"origin": origin, "storageTypes": "all"})).await?;
    // sessionStorage pertenece a la pestaña y no entra en lo anterior.
    let _ = phone.page("Runtime.evaluate", json!({"expression": "sessionStorage.clear()"})).await;
    let mut reply = page::again(&phone).await?;
    reply.text = format!("Deleted the cookies, storage, databases, caches and service workers of {origin} in \"{}\".\n{}", phone.record().name, reply.text);
    Ok(reply)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Performance {
    phone: Option<String>,
    #[serde(default)]
    reload: bool,
}

pub async fn performance(call: &Call, a: Performance) -> Result<Reply> {
    let phone = call.phone(&a.phone).await?;
    let _busy = phone.busy("Mide el rendimiento");
    phone.open_page().await?;
    if a.reload {
        page::again(&phone).await?;
    }
    let all = commands::measure(&phone).await?;
    let (v, s) = (&all["vitals"], &all["summary"]);
    let ms = |v: &Value| v.as_f64().map_or("not available".into(), |n| if n >= 1000.0 { format!("{:.2} s", n / 1000.0) } else { format!("{n:.0} ms") });
    // Umbrales públicos de Google.
    let rate = |v: &Value, good: f64, poor: f64| v.as_f64().map_or("", |n| if n <= good { " (good)" } else if n <= poor { " (needs improvement)" } else { " (poor)" });
    let mut out = vec![
        format!("Main content visible (LCP): {}{}", ms(&v["lcp"]), rate(&v["lcp"], 2500.0, 4000.0)),
        format!("First content (FCP): {}{}", ms(&v["fcp"]), rate(&v["fcp"], 1800.0, 3000.0)),
        format!("Server answered (TTFB): {}{}", ms(&v["ttfb"]), rate(&v["ttfb"], 800.0, 1800.0)),
        format!("Layout shift (CLS): {}{}", v["cls"].as_f64().map_or("not available".into(), |n| format!("{n:.3}")), rate(&v["cls"], 0.1, 0.25)),
        format!("Main thread blocked by long tasks: {}", ms(&v["blocked"])),
        format!("Load event: {}", ms(&s["load"])),
    ];
    let names = [("html", "HTML"), ("css", "CSS"), ("js", "JavaScript"), ("img", "Images"), ("api", "APIs")];
    for r in s["rows"].as_array().into_iter().flatten().filter(|r| r["count"] != 0) {
        let name = names.iter().find(|n| r["kind"] == n.0).map_or("", |n| n.1);
        let cached = if r["cached"] == 0 { String::new() } else { format!(", {} from cache", r["cached"]) };
        out.push(format!("{name}: {} request(s), {} downloaded, busy {}{cached}", r["count"], size(r["bytes"].as_f64().unwrap_or(0.0) as u64), ms(&r["busy"])));
    }
    let api = &s["api"];
    if api["count"] != 0 {
        let slow = &api["slowest"];
        out.push(format!("API calls since the page opened: {}, typical {}, slowest {} {} ({}), failed {}", api["count"], ms(&api["typical"]),
            slow["method"].as_str().unwrap_or_default(), brief(slow["url"].as_str().unwrap_or_default(), &phone.record().address), ms(&slow["ms"]), api["errors"]));
    }
    out.push("Measured on this computer, which is faster than a phone. Compare versions of the same page, and use configure network: \"4g\" or \"slow3g\" for realistic loads.".into());
    Ok(out.join("\n").into())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    phone: Option<String>,
}

pub async fn check(call: &Call, a: Check) -> Result<Reply> {
    let phone = call.phone(&a.phone).await?;
    let _busy = phone.busy("Revisa la página");
    phone.open_page().await?;
    let found = phone.js("audit()").await?;
    let list: Vec<String> = found.as_array().into_iter().flatten().map(|p| {
        let items: Vec<String> = p["items"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|i| format!("  - {i}")).collect();
        let more = p["count"].as_u64().unwrap_or(0).saturating_sub(items.len() as u64);
        let more = if more > 0 && !items.is_empty() { format!("\n  … and {more} more") } else { String::new() };
        let count = if items.is_empty() { String::new() } else { format!(" ({})", p["count"]) };
        format!("{}{count}: {}\n{}{more}", p["title"].as_str().unwrap_or_default(), p["why"].as_str().unwrap_or_default(), items.join("\n"))
    }).collect();
    let failed = phone.inspector.lock().unwrap().entries.iter().filter(|e| failed(e)).count();
    let errors = phone.inspector.lock().unwrap().console.iter().filter(|i| i["level"] == "error").count();
    let mut out = if list.is_empty() { "No common mobile problems found on this screen.".to_string() } else { list.join("\n") };
    if failed + errors > 0 {
        out += &format!("\nAlso: {failed} failed request(s) and {errors} console error(s). See network and console.");
    }
    out += "\nThis only covers what is on the page right now, on this device. Repeat it on other screens and sizes.";
    Ok(out.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mensajes_de_la_consola() {
        let text = |v: &str| json!({"type": "string", "value": v});
        let item = json!({"args": [text("Total:"), {"type": "number", "value": 3, "description": "3"},
            {"type": "object", "description": "Object", "preview": {"overflow": false, "properties": [{"name": "a", "type": "string", "value": "x"}, {"name": "b", "type": "number", "value": "2"}]}},
            {"type": "object", "subtype": "array", "description": "Array(2)", "preview": {"overflow": true, "properties": [{"name": "0", "type": "number", "value": "1"}]}},
            {"type": "object", "subtype": "null", "value": null}, {"type": "undefined"}],
            "source": "http://x/js/app.js", "line": 9});
        assert_eq!(message(&item), "Total: 3 {a: \"x\", b: 2} [1, …] null undefined  (app.js:10)");
        let styled = json!({"args": [text("%cHola %s, 100% listo"), text("color: red"), text("Ana"), text("fin")]});
        assert_eq!(message(&styled), "Hola Ana, 100% listo fin");
        assert_eq!(message(&json!({"text": "Uncaught Error: x"})), "Uncaught Error: x");
    }

    #[test]
    fn los_secretos_no_se_muestran_solos() {
        let all = json!({"Authorization": "Bearer abc", "accept": "*/*"});
        assert!(!headers(&all, false).contains("abc") && headers(&all, false).contains("accept: */*"));
        assert!(headers(&all, true).contains("Bearer abc"));
    }
}
