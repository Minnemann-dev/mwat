//! Estado del inspector: une los eventos de red de CDP en una entrada por petición.
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};

pub const MAX_ENTRIES: usize = 1000;

#[derive(Clone, Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// Identificador propio: el de CDP se repite en las redirecciones.
    pub key: u64,
    pub request_id: String,
    pub method: String,
    pub url: String,
    pub kind: String,
    pub status: Option<u64>,
    pub status_text: String,
    pub mime: String,
    pub request_headers: Value,
    pub response_headers: Value,
    pub has_body: bool,
    pub post_data: Option<String>,
    pub size: Option<u64>,
    pub from_cache: bool,
    /// Duración en milisegundos.
    pub duration: Option<f64>,
    pub error: Option<String>,
    /// Hora de inicio en segundos Unix.
    pub wall_time: f64,
    #[serde(skip)]
    started: f64,
    #[serde(skip)]
    redirected: bool,
}

#[derive(Default)]
pub struct Inspector {
    pub entries: VecDeque<Entry>,
    pub console: VecDeque<Value>,
    pub preserve: bool,
    main_frame: Option<String>,
    /// Cabeceras reales que llegaron antes que la petición a la que pertenecen.
    early_headers: HashMap<String, Value>,
    next_key: u64,
}

/// Qué cambió y debe avisarse al panel.
#[derive(Debug)]
pub enum Change {
    Cleared,
    Entry(Box<Entry>),
    Console(Value),
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn merge(target: &mut Value, extra: &Value) {
    if !target.is_object() {
        *target = json!({});
    }
    let (Some(target), Some(extra)) = (target.as_object_mut(), extra.as_object()) else {
        return;
    };
    for (name, value) in extra {
        // Los nombres de cabecera no distinguen mayúsculas.
        target.retain(|k, _| !k.eq_ignore_ascii_case(name));
        target.insert(name.clone(), value.clone());
    }
}

fn apply_response(entry: &mut Entry, response: &Value) {
    entry.status = response["status"].as_u64();
    entry.status_text = text(&response["statusText"]);
    entry.mime = text(&response["mimeType"]);
    entry.from_cache = response["fromDiskCache"].as_bool().unwrap_or(false)
        || response["fromServiceWorker"].as_bool().unwrap_or(false);
    let extra = std::mem::take(&mut entry.response_headers);
    entry.response_headers = response["headers"].clone();
    merge(&mut entry.response_headers, &extra);
}

impl Inspector {
    fn key(&mut self) -> u64 {
        self.next_key += 1;
        self.next_key
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.console.clear();
        self.early_headers.clear();
    }

    pub fn set_main_frame(&mut self, id: &str) {
        self.main_frame = Some(id.to_string());
    }

    pub fn find(&self, key: u64) -> Option<&Entry> {
        self.entries.iter().find(|e| e.key == key)
    }

    fn active(&mut self, id: &str) -> Option<&mut Entry> {
        self.entries
            .iter_mut()
            .rev()
            .find(|e| e.request_id == id && !e.redirected)
    }

    fn update(&mut self, id: &Value, f: impl FnOnce(&mut Entry)) -> Vec<Change> {
        match self.active(id.as_str().unwrap_or_default()) {
            Some(entry) => {
                f(entry);
                vec![Change::Entry(Box::new(entry.clone()))]
            }
            None => vec![],
        }
    }

    pub fn log(&mut self, level: &str, mut item: Value) -> Change {
        item["key"] = self.key().into();
        item["level"] = level.into();
        self.console.push_back(item.clone());
        if self.console.len() > MAX_ENTRIES {
            self.console.pop_front();
        }
        Change::Console(item)
    }

    pub fn handle(&mut self, event: &str, p: &Value) -> Vec<Change> {
        let id = &p["requestId"];
        match event {
            "Network.requestWillBeSent" => self.request(p),
            "Network.requestWillBeSentExtraInfo" => {
                let headers = &p["headers"];
                let changes = self.update(id, |e| merge(&mut e.request_headers, headers));
                if changes.is_empty() {
                    if self.early_headers.len() >= MAX_ENTRIES {
                        self.early_headers.clear();
                    }
                    self.early_headers.insert(text(id), headers.clone());
                }
                changes
            }
            "Network.responseReceivedExtraInfo" => {
                self.update(id, |e| merge(&mut e.response_headers, &p["headers"]))
            }
            "Network.responseReceived" => self.update(id, |e| {
                e.kind = text(&p["type"]);
                apply_response(e, &p["response"]);
            }),
            "Network.requestServedFromCache" => self.update(id, |e| e.from_cache = true),
            "Network.loadingFinished" => self.update(id, |e| {
                e.size = p["encodedDataLength"].as_f64().map(|n| n as u64);
                e.duration = p["timestamp"].as_f64().map(|t| (t - e.started) * 1000.0);
            }),
            "Network.loadingFailed" => self.update(id, |e| {
                let canceled = p["canceled"].as_bool().unwrap_or(false);
                let blocked = p["blockedReason"].as_str();
                let cors = p["corsErrorStatus"]["corsError"].as_str();
                e.error = Some(match (cors, blocked) {
                    (Some(c), _) => format!("CORS: {c}"),
                    (_, Some(b)) => format!("Bloqueada: {b}"),
                    _ if canceled => "Cancelada".into(),
                    _ => text(&p["errorText"]),
                });
                e.duration = p["timestamp"].as_f64().map(|t| (t - e.started) * 1000.0);
            }),
            "Runtime.consoleAPICalled" => {
                let frame = &p["stackTrace"]["callFrames"][0];
                let item = json!({
                    "args": p["args"], "time": p["timestamp"],
                    "source": frame["url"], "line": frame["lineNumber"],
                });
                vec![self.log(p["type"].as_str().unwrap_or("log"), item)]
            }
            "Runtime.exceptionThrown" => {
                let d = &p["exceptionDetails"];
                let message = d["exception"]["description"]
                    .as_str()
                    .or(d["text"].as_str())
                    .unwrap_or("Error");
                let item = json!({
                    "text": message, "time": p["timestamp"],
                    "source": d["url"], "line": d["lineNumber"],
                });
                vec![self.log("error", item)]
            }
            "Log.entryAdded" => {
                let e = &p["entry"];
                let item = json!({
                    "text": e["text"], "time": e["timestamp"],
                    "source": e["url"], "line": e["lineNumber"],
                });
                vec![self.log(e["level"].as_str().unwrap_or("info"), item)]
            }
            _ => vec![],
        }
    }

    fn request(&mut self, p: &Value) -> Vec<Change> {
        let id = text(&p["requestId"]);
        let mut changes = vec![];
        let redirect = &p["redirectResponse"];
        let main_document = p["type"] == "Document"
            && p["requestId"] == p["loaderId"]
            && self
                .main_frame
                .as_deref()
                .is_none_or(|main| p["frameId"] == main);
        if main_document && redirect.is_null() && !self.preserve {
            let early = self.early_headers.remove(&id);
            self.clear();
            self.early_headers.extend(early.map(|h| (id.clone(), h)));
            changes.push(Change::Cleared);
        }
        let now = p["timestamp"].as_f64().unwrap_or(0.0);
        if !redirect.is_null() {
            changes.extend(self.update(&p["requestId"], |e| {
                apply_response(e, redirect);
                e.duration = Some((now - e.started) * 1000.0);
                e.redirected = true;
            }));
        }
        let request = &p["request"];
        let mut entry = Entry {
            key: self.key(),
            method: text(&request["method"]),
            url: text(&request["url"]),
            kind: p["type"].as_str().unwrap_or("Other").to_string(),
            request_headers: request["headers"].clone(),
            has_body: request["hasPostData"].as_bool().unwrap_or(false),
            post_data: request["postData"].as_str().map(Into::into),
            wall_time: p["wallTime"].as_f64().unwrap_or(0.0),
            started: now,
            ..Default::default()
        };
        if let Some(extra) = self.early_headers.remove(&id) {
            merge(&mut entry.request_headers, &extra);
        }
        entry.request_id = id;
        self.entries.push_back(entry.clone());
        if self.entries.len() > MAX_ENTRIES {
            self.entries.pop_front();
        }
        changes.push(Change::Entry(Box::new(entry)));
        changes
    }
}

/// Genera un comando cURL para una terminal POSIX (Git Bash, WSL, macOS, Linux).
pub fn curl(entry: &Entry) -> String {
    let quote = |s: &str| format!("'{}'", s.replace('\'', r"'\''"));
    let mut out = format!("curl {}", quote(&entry.url));
    if entry.method != "GET" {
        out += &format!(" \\\n  -X {}", quote(&entry.method));
    }
    for (name, value) in entry.request_headers.as_object().into_iter().flatten() {
        // Las pseudocabeceras HTTP/2 y la longitud las pone curl.
        if name.starts_with(':') || name.eq_ignore_ascii_case("content-length") {
            continue;
        }
        let value = value.as_str().unwrap_or_default();
        out += &format!(" \\\n  -H {}", quote(&format!("{name}: {value}")));
    }
    if let Some(body) = &entry.post_data {
        out += &format!(" \\\n  --data-raw {}", quote(body));
    }
    out + " \\\n  --compressed"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn send(id: &str, url: &str) -> Value {
        json!({"requestId": id, "loaderId": "L", "type": "Fetch", "timestamp": 10.0,
               "request": {"url": url, "method": "GET", "headers": {"accept": "*/*"}}})
    }

    #[test]
    fn une_eventos() {
        let mut i = Inspector::default();
        i.handle("Network.requestWillBeSentExtraInfo", &json!({"requestId": "1", "headers": {"Accept": "a", "Cookie": "c"}}));
        i.handle("Network.requestWillBeSent", &send("1", "http://x/a"));
        i.handle("Network.responseReceived", &json!({"requestId": "1", "type": "Fetch", "response": {"status": 404, "headers": {}, "mimeType": "application/json"}}));
        i.handle("Network.loadingFinished", &json!({"requestId": "1", "timestamp": 10.25, "encodedDataLength": 99.0}));
        let e = &i.entries[0];
        assert_eq!((i.entries.len(), e.status, e.size), (1, Some(404), Some(99)));
        assert_eq!(e.duration, Some(250.0));
        assert_eq!(e.request_headers, json!({"Accept": "a", "Cookie": "c"}));
    }

    #[test]
    fn redireccion_crea_dos_entradas() {
        let mut i = Inspector::default();
        i.handle("Network.requestWillBeSent", &send("1", "http://x/a"));
        let mut second = send("1", "http://x/b");
        second["redirectResponse"] = json!({"status": 302, "headers": {}});
        i.handle("Network.requestWillBeSent", &second);
        i.handle("Network.responseReceived", &json!({"requestId": "1", "type": "Fetch", "response": {"status": 200, "headers": {}}}));
        let statuses: Vec<_> = i.entries.iter().map(|e| e.status).collect();
        assert_eq!(statuses, [Some(302), Some(200)]);
    }

    #[test]
    fn bufer_limitado() {
        let mut i = Inspector::default();
        for n in 0..MAX_ENTRIES + 5 {
            i.handle("Network.requestWillBeSent", &send(&n.to_string(), "http://x"));
            i.log("log", json!({}));
        }
        assert_eq!((i.entries.len(), i.console.len()), (MAX_ENTRIES, MAX_ENTRIES));
        assert_eq!(i.entries[0].request_id, "5");
    }

    #[test]
    fn navegar_limpia_salvo_que_se_conserve() {
        let nav = |id: &str, frame: &str| {
            let mut v = send(id, "http://x");
            v["type"] = "Document".into();
            v["loaderId"] = id.into();
            v["frameId"] = frame.into();
            v
        };
        let mut i = Inspector::default();
        i.set_main_frame("main");
        i.handle("Network.requestWillBeSent", &send("1", "http://x"));
        i.handle("Network.requestWillBeSent", &nav("2", "iframe"));
        assert_eq!(i.entries.len(), 2, "un iframe no limpia");
        i.handle("Network.requestWillBeSent", &nav("3", "main"));
        assert_eq!(i.entries.len(), 1);
        i.preserve = true;
        i.handle("Network.requestWillBeSent", &nav("4", "main"));
        assert_eq!(i.entries.len(), 2);
    }

    #[test]
    fn genera_curl() {
        let e = Entry {
            url: "http://x/a".into(),
            method: "POST".into(),
            request_headers: json!({":path": "/a", "Content-Type": "application/json"}),
            post_data: Some(r#"{"a":"it's"}"#.into()),
            ..Default::default()
        };
        let c = curl(&e);
        assert!(c.contains("-X 'POST'") && c.contains("-H 'Content-Type: application/json'"));
        assert!(c.contains(r#"--data-raw '{"a":"it'\''s"}'"#) && !c.contains(":path"));
    }
}
