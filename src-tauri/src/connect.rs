//! Conectar con esta app los programas de IA del equipo. Cambia su configuración solo cuando el
//! usuario lo pide, y con sus propios medios: el comando de Claude Code o una extensión.
use crate::{mcp, Result};
use serde_json::{json, Value};
use std::{
    env,
    ffi::OsStr,
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn folder(name: &str, rest: &str) -> Option<PathBuf> {
    env::var_os(name).map(|base| Path::new(&base).join(rest))
}

pub fn explorer() -> Command {
    Command::new(folder("SystemRoot", "explorer.exe").unwrap_or("C:\\Windows\\explorer.exe".into()))
}

/// Abre la carpeta de un archivo con él seleccionado.
pub fn show(file: &Path) {
    // En las pruebas no se abre nada en el escritorio de quien las corre.
    if env::var_os("MWAT_HOME").is_none() {
        let _ = explorer().raw_arg(format!("/select,\"{}\"", file.display())).spawn();
    }
}

/// Dónde está Claude Code, si está.
fn claude() -> Option<PathBuf> {
    let path = env::var_os("PATH").map(|p| env::split_paths(&p).collect::<Vec<_>>()).unwrap_or_default();
    let usual = [folder("USERPROFILE", ".local\\bin"), folder("APPDATA", "npm")];
    path.into_iter().chain(usual.into_iter().flatten()).flat_map(|f| [f.join("claude.exe"), f.join("claude.cmd")]).find(|f| f.is_file())
}

/// Un archivo de la configuración de Claude Code.
fn settings(own: &str, usual: &str) -> Option<Value> {
    let file = folder("CLAUDE_CONFIG_DIR", own).or_else(|| folder("USERPROFILE", usual))?;
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

/// El programa que Claude Code usa ya con nuestro nombre.
fn known() -> Option<PathBuf> {
    settings(".claude.json", ".claude.json")?["mcpServers"]["mwat"]["command"].as_str().map(PathBuf::from)
}

fn has_plugin() -> bool {
    let list = settings("plugins\\installed_plugins.json", ".claude\\plugins\\installed_plugins.json");
    list.is_some_and(|l| l["plugins"].as_object().is_some_and(|all| all.keys().any(|k| k.starts_with("mwat@"))))
}

/// Si están Claude Code y Claude Desktop, si el primero ya está conectado, y cómo hacerlo a mano.
pub fn status() -> Result<Value> {
    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let same = |p: PathBuf| p.to_string_lossy().eq_ignore_ascii_case(&exe.to_string_lossy());
    let code = if has_plugin() {
        "plugin"
    } else if known().is_some_and(same) {
        "connected"
    } else if claude().is_some() {
        "ready"
    } else {
        "missing"
    };
    let store = || fs::read_dir(folder("LOCALAPPDATA", "Packages")?).ok().map(|mut all| all.any(|e| e.is_ok_and(|e| e.file_name().to_string_lossy().contains("Claude_"))));
    let desktop = folder("LOCALAPPDATA", "AnthropicClaude").is_some_and(|f| f.is_dir()) || store() == Some(true);
    let config = json!({"mcpServers": {"mwat": {"command": exe, "args": ["mcp"]}}});
    Ok(json!({
        "code": code, "desktop": desktop, "config": serde_json::to_string_pretty(&config).unwrap_or_default(),
        "command": format!("claude mcp add --scope user mwat -- \"{}\" mcp", exe.display()),
    }))
}

/// Conecta o desconecta Claude Code, para todos los proyectos del usuario.
pub fn claude_code(on: bool) -> Result<()> {
    let program = claude().ok_or("No encuentro Claude Code en este equipo")?;
    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let run = |args: &[&OsStr]| {
        let mut command = Command::new(&program);
        command.arg("mcp").args(args).stdin(Stdio::null()).creation_flags(CREATE_NO_WINDOW);
        let out = command.output().map_err(|e| format!("No se pudo abrir Claude Code: {e}"))?;
        if out.status.success() {
            return Ok(());
        }
        let said = [out.stderr, out.stdout].map(|t| String::from_utf8_lossy(&t).trim().to_string()).into_iter().find(|t| !t.is_empty());
        Err(format!("Claude Code respondió: {}", said.unwrap_or("un error sin explicación".into())))
    };
    if known().is_some() {
        run(&["remove", "--scope", "user", "mwat"].map(OsStr::new))?;
    }
    if on {
        run(&["add".as_ref(), "--scope".as_ref(), "user".as_ref(), "mwat".as_ref(), "--".as_ref(), exe.as_os_str(), "mcp".as_ref()])?;
    }
    Ok(())
}

/// Crea la extensión de Claude Desktop: solo dice dónde está esta app y qué sabe hacer.
pub fn extension(to: &Path) -> Result<PathBuf> {
    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let tools: Vec<Value> = serde_json::from_str(mcp::TOOLS).map_err(|e| e.to_string())?;
    let first = |text: &str| text.split_once(". ").map_or(text, |(first, _)| first).to_string();
    let tools: Vec<_> = tools.iter().map(|t| json!({"name": t["name"], "description": first(t["description"].as_str().unwrap_or_default())})).collect();
    let manifest = json!({
        "manifest_version": "0.3", "name": "mwat", "display_name": "MWAT · Mobile Web App Tester", "version": env!("CARGO_PKG_VERSION"),
        "description": "Use websites on a simulated phone: test them, take screenshots and record demo videos.",
        "author": {"name": "Minnemann-dev", "url": "https://github.com/Minnemann-dev"},
        "homepage": env!("CARGO_PKG_REPOSITORY"), "license": "MIT", "icon": "icon.png",
        "server": {"type": "binary", "entry_point": "server/mwat.txt", "mcp_config": {"command": exe, "args": ["mcp"], "env": {}}},
        "tools": tools, "tools_generated": true, "prompts_generated": true, "compatibility": {"platforms": ["win32"]},
    });
    let manifest = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
    let note = format!("MWAT runs from where it is installed: {}\n", exe.display());
    let file = to.join("MWAT.mcpb");
    let data = zip(&[("manifest.json", &manifest), ("icon.png", include_bytes!("../icons/128x128@2x.png")), ("server/mwat.txt", note.as_bytes())]);
    fs::write(&file, data).map_err(|e| format!("No se pudo guardar {}: {e}", file.display()))?;
    Ok(file)
}

/// Un ZIP sin comprimir, que es todo lo que necesita una extensión tan pequeña.
fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut out, mut index) = (vec![], vec![]);
    let short = |to: &mut Vec<u8>, all: &[u16]| all.iter().for_each(|n| to.extend(n.to_le_bytes()));
    let long = |to: &mut Vec<u8>, all: &[u32]| all.iter().for_each(|n| to.extend(n.to_le_bytes()));
    for (name, data) in files {
        let (at, size) = (out.len() as u32, data.len() as u32);
        // Versión, nombres en UTF-8, sin comprimir, y una hora y fecha cualquiera.
        let mut about = vec![];
        short(&mut about, &[20, 0x800, 0, 0, 0x5c21]);
        long(&mut about, &[crc32fast::hash(data), size, size]);
        short(&mut about, &[name.len() as u16, 0]);
        out.extend([b"PK\x03\x04", about.as_slice(), name.as_bytes(), data].concat());
        index.extend(b"PK\x01\x02\x14\0");
        index.extend(about);
        short(&mut index, &[0, 0, 0]);
        long(&mut index, &[0, at]);
        index.extend(name.as_bytes());
    }
    let (start, count) = (out.len() as u32, files.len() as u16);
    let size = index.len() as u32;
    out.extend(index);
    out.extend(b"PK\x05\x06");
    short(&mut out, &[0, 0, count, count]);
    long(&mut out, &[size, start]);
    short(&mut out, &[0]);
    out
}
