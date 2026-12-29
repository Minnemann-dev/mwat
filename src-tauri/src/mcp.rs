//! `mwat mcp`: servidor del Model Context Protocol por la entrada y la salida estándar. Lo arranca
//! el programa de IA (Claude Code, Claude Desktop…), y pasa cada llamada a la app, que abre si hace
//! falta. Los textos van en inglés porque los lee la IA.
use crate::{connect, pipe, single, wsl, Result};
use serde_json::{json, Map, Value};
use std::{
    collections::HashMap,
    io::{BufRead, Write},
    path::{Path, PathBuf},
    process::{exit, Command, Stdio},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::windows::named_pipe::NamedPipeClient,
    sync::mpsc,
    task::AbortHandle,
};
use windows::Win32::{
    Foundation::{SetHandleInformation, HANDLE_FLAGS, HANDLE_FLAG_INHERIT},
    Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE},
    System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE},
};

/// Versión sin saludo inicial: cada petición dice qué versión y qué capacidades usa.
const MODERN: &str = "2026-07-28";
/// Versiones que empiezan con `initialize`, de la más nueva a la más vieja.
const GREETED: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const META: &str = "io.modelcontextprotocol";
const SKILLS: &str = "io.modelcontextprotocol/skills";

pub const TOOLS: &str = include_str!("agent/tools.json");
const INSTRUCTIONS: &str = include_str!("agent/instructions.md");
/// Las guías de uso. Son las mismas que lleva el plugin de Claude Code.
const GUIDES: [(&str, &str); 2] = [
    ("test", include_str!("../../claude/skills/test/SKILL.md")),
    ("demo", include_str!("../../claude/skills/demo/SKILL.md")),
];

/// Error de JSON-RPC: código, mensaje y datos.
type Failure = (i64, String, Value);

fn failure(code: i64, message: impl Into<String>) -> Failure {
    (code, message.into(), Value::Null)
}

struct Guide {
    name: &'static str,
    /// Con finales de línea de Unix: la huella y el tamaño deben coincidir con lo que se entrega.
    text: String,
    front: Map<String, Value>,
}

impl Guide {
    fn new((name, text): (&'static str, &str)) -> Self {
        let text = text.replace("\r\n", "\n");
        let head = text.strip_prefix("---\n").and_then(|t| t.split_once("\n---\n")).map(|t| t.0).unwrap_or_default();
        let front = head.lines().filter_map(|l| l.split_once(": ")).map(|(k, v)| (k.to_string(), v.trim().into())).collect();
        Self { name, text, front }
    }

    fn uri(&self) -> String {
        format!("skill://{}/SKILL.md", self.name)
    }

    fn body(&self) -> &str {
        self.text.splitn(3, "---\n").nth(2).unwrap_or(&self.text).trim_start()
    }

    fn listing(&self) -> Value {
        json!({"uri": self.uri(), "frontmatter": self.front,
               "resources": [{"uri": self.uri(), "digest": format!("sha256:{}", sha256(self.text.as_bytes())), "size": self.text.len()}]})
    }
}

fn sha256(bytes: &[u8]) -> String {
    let mut hash = [0u8; 32];
    let _ = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, bytes, &mut hash) };
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

struct Server {
    tools: Value,
    guides: Vec<Guide>,
    /// El plugin ya trae las guías: ofrecerlas también aquí las mostraría dos veces.
    offer: bool,
    /// El Linux de este equipo en el que está el programa de IA, si es el caso.
    distro: Option<String>,
    /// Datos de la app.
    home: PathBuf,
    /// Llamadas en curso, por identificador, para poder cancelarlas.
    running: Mutex<HashMap<String, AbortHandle>>,
    opening: tokio::sync::Mutex<()>,
    client: Mutex<String>,
}

/// Atiende al cliente hasta que cierre la entrada.
pub fn run(args: &[String]) -> ! {
    // La app que se abra desde aquí no debe heredar la conversación: la mantendría abierta.
    for handle in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        let _ = unsafe { GetStdHandle(handle).and_then(|h| SetHandleInformation(h, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0))) };
    }
    let home = std::env::var_os("MWAT_HOME").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("dev.mwat.app")
    });
    let server = Arc::new(Server {
        tools: serde_json::from_str(TOOLS).expect("tools.json"),
        guides: GUIDES.into_iter().map(Guide::new).collect(),
        offer: !args.iter().any(|a| a == "--no-skills"),
        distro: args.iter().skip_while(|a| *a != "--wsl").nth(1).cloned(),
        home,
        running: Default::default(),
        opening: Default::default(),
        client: Default::default(),
    });
    let (tx, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut input = std::io::stdin().lock();
        let mut line = vec![];
        while input.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
            if tx.send(std::mem::take(&mut line)).is_err() {
                break;
            }
        }
    });
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tokio");
    runtime.block_on(async {
        while let Some(line) = rx.recv().await {
            server.receive(&line);
        }
    });
    exit(0)
}

fn send(message: Value) {
    let mut out = std::io::stdout().lock();
    if writeln!(out, "{message}").and_then(|()| out.flush()).is_err() {
        exit(0);
    }
}

impl Server {
    fn receive(self: &Arc<Self>, line: &[u8]) {
        match serde_json::from_slice(line) {
            Ok(Value::Array(all)) => all.into_iter().for_each(|m| self.message(m)),
            Ok(message) => self.message(message),
            Err(_) if line.iter().all(u8::is_ascii_whitespace) => {}
            Err(e) => send(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("Parse error: {e}")}})),
        }
    }

    fn message(self: &Arc<Self>, mut m: Value) {
        let Some(method) = m["method"].as_str().map(str::to_string) else { return };
        let params = m["params"].take();
        let Some(id) = m.get("id").filter(|id| !id.is_null()).cloned() else {
            if method == "notifications/cancelled" {
                // Al soltar la conexión con la app, la app abandona lo que estaba haciendo.
                if let Some(task) = self.running.lock().unwrap().remove(&params["requestId"].to_string()) {
                    task.abort();
                }
            }
            return;
        };
        let modern = match self.era(&method, &params) {
            Ok(modern) => modern,
            Err(e) => return reply(id, Err(e)),
        };
        if method != "tools/call" {
            return reply(id, self.answer(&method, &params).map(|r| finish(modern, r)));
        }
        let Some(name) = params["name"].as_str().filter(|n| self.tools.as_array().is_some_and(|t| t.iter().any(|t| t["name"] == *n))) else {
            return reply(id, Err(failure(-32602, format!("Unknown tool: {}", params["name"]))));
        };
        let (server, name, key) = (self.clone(), name.to_string(), id.to_string());
        let task = tokio::spawn(async move {
            let result = server.call(&name, &params).await.unwrap_or_else(|e| json!({"content": [{"type": "text", "text": e}], "isError": true}));
            server.running.lock().unwrap().remove(&id.to_string());
            reply(id, Ok(finish(modern, result)));
        });
        self.running.lock().unwrap().insert(key, task.abort_handle());
    }

    /// Si la petición usa la versión sin saludo.
    fn era(&self, method: &str, params: &Value) -> std::result::Result<bool, Failure> {
        let meta = &params["_meta"];
        if let Some(name) = meta[format!("{META}/clientInfo")]["name"].as_str().or(params["clientInfo"]["name"].as_str()) {
            *self.client.lock().unwrap() = name.into();
        }
        match meta[format!("{META}/protocolVersion")].as_str() {
            Some(MODERN) if meta[format!("{META}/clientCapabilities")].is_object() => Ok(true),
            Some(MODERN) => Err(failure(-32602, format!("Missing _meta[\"{META}/clientCapabilities\"]"))),
            Some(other) => Err((-32022, "Unsupported protocol version".into(), json!({"supported": [MODERN], "requested": other}))),
            None if method == "server/discover" => Err(failure(-32602, format!("Missing _meta[\"{META}/protocolVersion\"]"))),
            None => Ok(false),
        }
    }

    fn abilities(&self) -> Value {
        let mut all = json!({"tools": {}});
        if self.offer {
            all["prompts"] = json!({});
            all["resources"] = json!({});
            all["extensions"] = json!({SKILLS: {}});
        }
        all
    }

    fn answer(&self, method: &str, params: &Value) -> std::result::Result<Value, Failure> {
        // Nada de esto cambia mientras el programa sea el mismo.
        let lasting = |mut v: Value| {
            v["ttlMs"] = 3_600_000.into();
            v["cacheScope"] = "public".into();
            v
        };
        let guide = |uri: &Value| {
            let found = self.guides.iter().find(|g| self.offer && *uri == g.uri());
            found.ok_or_else(|| failure(-32602, format!("Unknown resource: {uri}")))
        };
        let offered = || self.guides.iter().filter(|_| self.offer);
        Ok(match method {
            "initialize" => {
                let asked = params["protocolVersion"].as_str().unwrap_or_default();
                let version = GREETED.iter().find(|v| **v == asked).unwrap_or(&GREETED[0]);
                json!({"protocolVersion": version, "capabilities": self.abilities(), "serverInfo": identity(), "instructions": INSTRUCTIONS})
            }
            "ping" => json!({}),
            "server/discover" => lasting(json!({"supportedVersions": [MODERN], "capabilities": self.abilities(), "instructions": INSTRUCTIONS})),
            "tools/list" => lasting(json!({"tools": self.tools})),
            "resources/list" => lasting(json!({"resources": []})),
            "resources/templates/list" => lasting(json!({"resourceTemplates": []})),
            "resources/read" => {
                let g = guide(&params["uri"])?;
                lasting(json!({"contents": [{"uri": g.uri(), "mimeType": "text/markdown", "text": g.text}]}))
            }
            "skills/list" => lasting(json!({"skills": offered().map(Guide::listing).collect::<Vec<_>>()})),
            "skills/get" => lasting(json!({"skill": guide(&params["uri"])?.listing()})),
            "prompts/list" => {
                // Quien entiende las guías ya las muestra como comandos: no se repiten aquí.
                let knows = params["_meta"][format!("{META}/clientCapabilities")]["extensions"][SKILLS].is_object();
                let prompt = |g: &Guide| {
                    json!({"name": g.name, "title": g.front.get("title"), "description": g.front.get("description"),
                           "arguments": [{"name": "request", "description": "Address or instructions", "required": false}]})
                };
                lasting(json!({"prompts": offered().filter(|_| !knows).map(prompt).collect::<Vec<_>>()}))
            }
            "prompts/get" => {
                let g = offered().find(|g| params["name"] == g.name).ok_or_else(|| failure(-32602, format!("Unknown prompt: {}", params["name"])))?;
                let text = g.body().replace("$ARGUMENTS", params["arguments"]["request"].as_str().unwrap_or("(nothing specific)"));
                json!({"description": g.front.get("description"), "messages": [{"role": "user", "content": {"type": "text", "text": text}}]})
            }
            _ => return Err(failure(-32601, format!("Method not found: {method}"))),
        })
    }

    /// Pasa la llamada a la app y espera su respuesta, reenviando el progreso.
    async fn call(&self, tool: &str, params: &Value) -> Result<Value> {
        let folder = std::env::var_os("CLAUDE_PROJECT_DIR").map(PathBuf::from).or_else(|| std::env::current_dir().ok()).filter(|f| usable(f)).unwrap_or_default();
        let args = params.get("arguments").filter(|a| !a.is_null()).cloned().unwrap_or(json!({}));
        let client = self.client.lock().unwrap().clone();
        let distro = self.distro.clone().or_else(|| wsl::owner(&folder));
        let request = json!({"tool": tool, "args": args, "folder": folder, "client": client, "distro": distro});
        let token = &params["_meta"]["progressToken"];
        let lost = |e: std::io::Error| format!("The connection with MWAT was lost ({e}). It may have been closed; call the tool again to reopen it.");
        let mut pipe = self.connect().await?;
        pipe.write_all(format!("{request}\n").as_bytes()).await.map_err(lost)?;
        let mut lines = BufReader::new(pipe).lines();
        while let Some(line) = lines.next_line().await.map_err(lost)? {
            let mut m: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
            if m.get("content").is_some() {
                return Ok(m);
            }
            if !token.is_null() {
                m["progressToken"] = token.clone();
                send(json!({"jsonrpc": "2.0", "method": "notifications/progress", "params": m}));
            }
        }
        Err("MWAT was closed before answering. Call the tool again to reopen it.".into())
    }

    async fn connect(&self) -> Result<NamedPipeClient> {
        if let Ok(pipe) = pipe::connect(&self.home).await {
            return Ok(pipe);
        }
        // Si llegan varias llamadas a la vez, la app se abre una sola vez.
        let _turn = self.opening.lock().await;
        if let Ok(pipe) = pipe::connect(&self.home).await {
            return Ok(pipe);
        }
        // Mientras exista esta señal, la app se abre sin quitar el foco a lo que se esté haciendo.
        let _quiet = single::Quiet::new();
        launch().map_err(|e| format!("MWAT could not be started: {e}"))?;
        for _ in 0..200 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            if let Ok(pipe) = pipe::connect(&self.home).await {
                return Ok(pipe);
            }
        }
        Err("MWAT did not answer. If its window is open, it is probably an older version: ask the user to close it (or to update it from https://github.com/Minnemann-dev/mwat) and try again.".into())
    }
}

/// Abre la app a través del Explorador. Así no muere con el programa de IA ni usa la copia privada
/// de los datos que Windows da a las apps de la Store, como Claude Desktop.
fn launch() -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    let mut command = if std::env::var_os("MWAT_HOME").is_some() {
        // El Explorador no pasaría la variable.
        Command::new(exe)
    } else {
        let mut explorer = connect::explorer();
        explorer.arg(exe);
        explorer
    };
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(drop)
}

/// Si una carpeta de trabajo sirve para guardar cosas. Las apps de escritorio arrancan sus servidores
/// en su propia carpeta o en las de Windows, donde nadie las buscaría.
fn usable(folder: &Path) -> bool {
    let under = |name: &str, rest: &str| std::env::var_os(name).is_some_and(|base| {
        let base = Path::new(&base).join(rest).to_string_lossy().to_lowercase();
        folder.to_string_lossy().to_lowercase().starts_with(base.trim_end_matches('\\'))
    });
    let own = under("SystemRoot", "") || under("ProgramFiles", "") || under("ProgramFiles(x86)", "");
    folder.parent().is_some() && !own && !under("LOCALAPPDATA", "AnthropicClaude") && !under("LOCALAPPDATA", "Packages")
}

fn identity() -> Value {
    json!({"name": "mwat", "title": "MWAT · Mobile Web App Tester", "version": env!("CARGO_PKG_VERSION"), "websiteUrl": env!("CARGO_PKG_REPOSITORY")})
}

fn finish(modern: bool, mut result: Value) -> Value {
    if modern {
        result["resultType"] = "complete".into();
        result["_meta"][format!("{META}/serverInfo")] = identity();
    }
    result
}

fn reply(id: Value, result: std::result::Result<Value, Failure>) {
    send(match result {
        Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
        Err((code, message, data)) => {
            let mut error = json!({"code": code, "message": message});
            if !data.is_null() {
                error["data"] = data;
            }
            json!({"jsonrpc": "2.0", "id": id, "error": error})
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carpetas_de_trabajo() {
        let local = std::env::var("LOCALAPPDATA").unwrap();
        for bad in [r"C:\Windows\System32".to_string(), r"c:\program files\WindowsApps\Claude_1.0_x64\app".into(), format!(r"{local}\AnthropicClaude\app-1.0"), format!(r"{local}\Packages\Claude_x\LocalCache"), r"C:\".into(), String::new()] {
            assert!(!usable(Path::new(&bad)), "{bad}");
        }
        for good in [r"C:\Users\ana\tienda".to_string(), r"D:\web".into(), format!(r"{local}\Temp\prueba")] {
            assert!(usable(Path::new(&good)), "{good}");
        }
    }
}
