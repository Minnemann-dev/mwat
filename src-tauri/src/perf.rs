//! Resumen de la carga: cuándo y cuánto ocupó cada tipo de recurso, y cómo responden las APIs.
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;

pub const KINDS: [&str; 5] = ["html", "css", "js", "img", "api"];
const API: usize = 4;
const MAX_CALLS: usize = 1000;
/// Lo que empieza más tarde que esto tras el evento `load` ya no es parte de la carga.
const SETTLE: f64 = 1.0;

struct Pending {
    kind: usize,
    start: f64,
    method: String,
    url: String,
    failed: bool,
    charted: bool,
    cached: bool,
}

#[derive(Default)]
struct Group {
    spans: Vec<(f64, f64)>,
    count: u32,
    cached: u32,
    bytes: f64,
}

#[derive(Clone, Serialize)]
struct Call {
    ms: f64,
    method: String,
    url: String,
    failed: bool,
}

#[derive(Default)]
pub struct Perf {
    /// Petición del documento principal: reloj monotónico y hora Unix, en segundos.
    start: f64,
    wall: f64,
    load: Option<f64>,
    pending: HashMap<String, Pending>,
    groups: [Group; 5],
    calls: Vec<Call>,
}

fn kind(name: &str) -> Option<usize> {
    Some(match name {
        "Document" => 0,
        "Stylesheet" => 1,
        "Script" => 2,
        "Image" => 3,
        "Fetch" | "XHR" => API,
        _ => return None,
    })
}

/// Une los tramos que se tocan: dos descargas a la vez no cuentan doble.
fn union(mut spans: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f64, f64)> = vec![];
    for (from, to) in spans {
        match out.last_mut() {
            Some(last) if from <= last.1 => last.1 = last.1.max(to),
            _ => out.push((from, to)),
        }
    }
    out
}

impl Perf {
    pub fn handle(&mut self, event: &str, p: &Value, main_frame: &str) {
        let id = p["requestId"].as_str().unwrap_or_default();
        let now = p["timestamp"].as_f64().unwrap_or(0.0);
        match event {
            "Network.requestWillBeSent" => {
                let redirect = !p["redirectResponse"].is_null();
                let main = p["type"] == "Document" && p["requestId"] == p["loaderId"] && p["frameId"] == main_frame;
                if main && !redirect {
                    *self = Self { start: now, wall: p["wallTime"].as_f64().unwrap_or(0.0), ..Default::default() };
                }
                let url = p["request"]["url"].as_str().unwrap_or_default();
                // En una redirección el tiempo cuenta desde la primera petición.
                if redirect && self.pending.contains_key(id) || !url.starts_with("http") {
                    return;
                }
                if let Some(kind) = kind(p["type"].as_str().unwrap_or_default()) {
                    let request = Pending {
                        kind,
                        start: now,
                        method: p["request"]["method"].as_str().unwrap_or("GET").into(),
                        url: url.into(),
                        failed: false,
                        charted: self.load.is_none_or(|load| now <= load + SETTLE),
                        cached: false,
                    };
                    self.pending.insert(id.into(), request);
                }
            }
            "Network.requestServedFromCache" => {
                if let Some(r) = self.pending.get_mut(id) {
                    r.cached = true;
                }
            }
            "Network.responseReceived" => {
                if let Some(r) = self.pending.get_mut(id) {
                    r.failed = p["response"]["status"].as_u64().unwrap_or(0) >= 400;
                    r.cached |= p["response"]["fromDiskCache"].as_bool().unwrap_or(false);
                }
            }
            "Network.loadingFinished" => self.finish(id, now, p["encodedDataLength"].as_f64().unwrap_or(0.0), false),
            "Network.loadingFailed" => {
                if p["canceled"].as_bool().unwrap_or(false) {
                    self.pending.remove(id);
                } else {
                    self.finish(id, now, 0.0, true);
                }
            }
            "Page.loadEventFired" => self.load = Some(now),
            _ => {}
        }
    }

    fn finish(&mut self, id: &str, now: f64, bytes: f64, failed: bool) {
        let Some(r) = self.pending.remove(id) else { return };
        if r.charted {
            let group = &mut self.groups[r.kind];
            group.spans.push((r.start, now));
            group.count += 1;
            group.cached += u32::from(r.cached);
            group.bytes += if r.cached { 0.0 } else { bytes };
        }
        if r.kind == API {
            if self.calls.len() >= MAX_CALLS {
                self.calls.remove(0);
            }
            let ms = (now - r.start) * 1000.0;
            self.calls.push(Call { ms, method: r.method, url: r.url, failed: r.failed || failed });
        }
    }

    /// Tiempos en milisegundos desde `origin` (`performance.timeOrigin`), que es un poco
    /// anterior a la petición del documento.
    pub fn summary(&self, origin: Option<f64>) -> Value {
        let lead = origin.map(|o| self.wall * 1000.0 - o).filter(|l| (0.0..2000.0).contains(l)).unwrap_or(0.0);
        let ms = |t: f64| (t - self.start) * 1000.0 + lead;
        let rows: Vec<_> = KINDS
            .iter()
            .zip(&self.groups)
            .map(|(kind, g)| {
                let spans: Vec<_> = union(g.spans.clone()).into_iter().map(|(a, b)| (ms(a), ms(b))).collect();
                json!({
                    "kind": kind, "count": g.count, "cached": g.cached, "bytes": g.bytes,
                    "busy": spans.iter().map(|(a, b)| b - a).sum::<f64>(), "spans": spans,
                })
            })
            .collect();
        let mut times: Vec<f64> = self.calls.iter().map(|c| c.ms).collect();
        times.sort_by(f64::total_cmp);
        let middle = times.len() / 2;
        let typical = match times.len() {
            0 => None,
            n if n % 2 == 0 => Some((times[middle - 1] + times[middle]) / 2.0),
            _ => Some(times[middle]),
        };
        json!({
            "started": self.start > 0.0,
            "load": self.load.map(ms),
            "rows": rows,
            "api": {
                "count": times.len(),
                "typical": typical,
                "slowest": self.calls.iter().max_by(|a, b| a.ms.total_cmp(&b.ms)),
                "errors": self.calls.iter().filter(|c| c.failed).count(),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn send(p: &mut Perf, id: &str, kind: &str, at: f64) {
        let loader = if kind == "Document" { id } else { "doc" };
        let v = json!({"requestId": id, "loaderId": loader, "frameId": "F", "type": kind, "timestamp": at,
                       "wallTime": 1000.0 + at, "request": {"url": format!("http://x/{id}"), "method": "GET"}});
        p.handle("Network.requestWillBeSent", &v, "F");
    }
    fn end(p: &mut Perf, id: &str, status: u64, at: f64, bytes: f64) {
        p.handle("Network.responseReceived", &json!({"requestId": id, "response": {"status": status}}), "F");
        p.handle("Network.loadingFinished", &json!({"requestId": id, "timestamp": at, "encodedDataLength": bytes}), "F");
    }
    fn near(v: &Value, expected: f64) -> bool {
        (v.as_f64().unwrap() - expected).abs() < 0.01
    }

    #[test]
    fn tramos_solapados_no_cuentan_doble() {
        let mut p = Perf::default();
        send(&mut p, "doc", "Document", 10.0);
        end(&mut p, "doc", 200, 10.1, 500.0);
        for (id, from, to) in [("a", 10.1, 10.3), ("b", 10.2, 10.4), ("c", 10.6, 10.7)] {
            send(&mut p, id, "Script", from);
            end(&mut p, id, 200, to, 100.0);
        }
        // timeOrigin es 20 ms anterior a la petición del documento.
        let s = p.summary(Some((1010.0 - 0.02) * 1000.0));
        let js = &s["rows"][2];
        assert_eq!((js["count"].as_u64(), js["spans"].as_array().unwrap().len()), (Some(3), 2));
        assert!(near(&js["busy"], 400.0) && near(&js["bytes"], 300.0));
        assert!(near(&js["spans"][0][0], 120.0), "{js}");
    }

    #[test]
    fn apis_errores_y_cache() {
        let mut p = Perf::default();
        send(&mut p, "doc", "Document", 1.0);
        for (id, ms, status) in [("a", 0.1, 200), ("b", 0.3, 500), ("c", 0.2, 200)] {
            send(&mut p, id, "Fetch", 1.0);
            end(&mut p, id, status, 1.0 + ms, 10.0);
        }
        send(&mut p, "css", "Stylesheet", 1.0);
        p.handle("Network.requestServedFromCache", &json!({"requestId": "css"}), "F");
        end(&mut p, "css", 200, 1.0, 900.0);
        send(&mut p, "x", "XHR", 1.0);
        p.handle("Network.loadingFailed", &json!({"requestId": "x", "timestamp": 1.05, "canceled": true}), "F");
        let s = p.summary(None);
        assert!(near(&s["api"]["typical"], 200.0));
        assert_eq!((s["api"]["count"].as_u64(), s["api"]["errors"].as_u64()), (Some(3), Some(1)));
        assert_eq!(s["api"]["slowest"]["url"], "http://x/b");
        assert_eq!((s["rows"][1]["cached"].as_u64(), s["rows"][1]["bytes"].as_f64()), (Some(1), Some(0.0)));
    }

    #[test]
    fn lo_posterior_a_la_carga_solo_cuenta_como_api() {
        let mut p = Perf::default();
        send(&mut p, "doc", "Document", 1.0);
        p.handle("Page.loadEventFired", &json!({"timestamp": 2.0}), "F");
        for (id, at) in [("pronto", 2.5), ("tarde", 9.0)] {
            send(&mut p, id, "Fetch", at);
            end(&mut p, id, 200, at + 0.1, 1.0);
        }
        let s = p.summary(None);
        assert_eq!((s["rows"][4]["count"].as_u64(), s["api"]["count"].as_u64()), (Some(1), Some(2)));
        // Un iframe no reinicia el resumen; una página nueva sí.
        let frame = json!({"requestId": "i", "loaderId": "i", "frameId": "otro", "type": "Document", "timestamp": 9.5, "request": {"url": "http://x"}});
        p.handle("Network.requestWillBeSent", &frame, "F");
        assert_eq!(p.summary(None)["api"]["count"], 2);
        send(&mut p, "nueva", "Document", 20.0);
        let s = p.summary(None);
        assert_eq!((s["api"]["count"].as_u64(), s["load"].is_null()), (Some(0), true));
    }
}
