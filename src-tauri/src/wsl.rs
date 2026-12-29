//! Linux dentro de Windows (WSL). Claude Code suele vivir ahí: puede abrir esta app como cualquier
//! otro programa, pero nombra los archivos a su manera y guarda su propia configuración.
use crate::Result;
use std::{
    env,
    ffi::OsString,
    io::{Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use windows::{
    core::w,
    Win32::{
        Foundation::ERROR_SUCCESS,
        System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ},
    },
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// La ruta de Windows de un archivo que Linux nombra desde su raíz.
pub fn to_windows(path: &str, distro: &str) -> Option<PathBuf> {
    let rest = path.strip_prefix('/')?;
    let mut parts = rest.splitn(3, '/');
    if let (Some("mnt"), Some(drive)) = (parts.next(), parts.next()) {
        if let [d @ b'a'..=b'z'] = drive.as_bytes() {
            return Some(format!("{}:\\{}", (*d as char).to_ascii_uppercase(), parts.next().unwrap_or_default().replace('/', "\\")).into());
        }
    }
    Some(format!("\\\\wsl.localhost\\{distro}\\{}", rest.replace('/', "\\")).into())
}

/// La distribución y la ruta en ella, si es un archivo de Linux visto desde Windows.
fn split(path: &str) -> Option<(&str, &str)> {
    let start = ["\\\\wsl.localhost\\", "\\\\wsl$\\"].into_iter().find(|s| path.get(..s.len()).is_some_and(|p| p.eq_ignore_ascii_case(s)))?;
    let rest = &path[start.len()..];
    Some(rest.split_once('\\').unwrap_or((rest, "")))
}

/// Cómo nombra Linux un archivo de Windows.
pub fn to_linux(path: &Path) -> String {
    let path = path.to_string_lossy();
    if let Some((_, inside)) = split(&path) {
        return format!("/{}", inside.replace('\\', "/"));
    }
    match path.as_bytes() {
        [d, b':', b'\\', ..] if d.is_ascii_alphabetic() => format!("/mnt/{}/{}", (*d as char).to_ascii_lowercase(), path[3..].replace('\\', "/")),
        _ => path.into_owned(),
    }
}

/// La distribución a la que pertenece una carpeta.
pub fn owner(folder: &Path) -> Option<String> {
    split(&folder.to_string_lossy()).map(|(distro, _)| distro.to_string()).filter(|d| !d.is_empty())
}

/// Si hay alguna instalada. Sin ninguna, `wsl.exe` podría ofrecer instalarla y quedarse esperando.
fn installed() -> bool {
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Lxss");
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, w!("DefaultDistribution"), RRF_RT_REG_SZ, None, None, None) == ERROR_SUCCESS }
}

/// Ejecuta `wsl.exe`, con lo que lee por la entrada, sin esperarlo para siempre.
fn wsl(args: &[&str], input: &str, most: u64) -> Result<String> {
    let program = Path::new(&env::var_os("SystemRoot").unwrap_or(OsString::from("C:\\Windows"))).join("System32\\wsl.exe");
    let mut command = Command::new(program);
    command.args(args).env("WSL_UTF8", "1").creation_flags(CREATE_NO_WINDOW);
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| format!("No se pudo abrir WSL: {e}"))?;
    if let Some(mut pipe) = child.stdin.take() {
        let _ = pipe.write_all(input.as_bytes());
    }
    let mut pipe = child.stdout.take().ok_or("WSL no contestó")?;
    let reader = std::thread::spawn(move || {
        let mut all = vec![];
        let _ = pipe.read_to_end(&mut all);
        String::from_utf8_lossy(&all).trim().to_string()
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => break status,
            None if start.elapsed() > Duration::from_secs(most) => {
                let _ = child.kill();
                return Err("WSL tardó demasiado en contestar".into());
            }
            None => std::thread::sleep(Duration::from_millis(30)),
        }
    };
    let said = reader.join().unwrap_or_default();
    if status.success() { Ok(said) } else { Err(if said.is_empty() { "WSL respondió con un error sin explicación".into() } else { said }) }
}

/// Un texto entre comillas para `sh`.
fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// Deja en `$claude` dónde está Claude Code y en `$app` cómo llega Linux a esta app. El de Windows, que
/// también está en el PATH, no cuenta. Las extensiones de VS Code y Cursor traen el suyo.
fn opening() -> Result<String> {
    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let find = r#"claude=
usual=$(bash -lc 'command -v claude' </dev/null 2>/dev/null | tail -n 1)
for c in "$usual" "$HOME/.local/bin/claude" "$HOME/.claude/local/claude" "$HOME/.npm-global/bin/claude" /usr/local/bin/claude \
  $(ls -t "$HOME"/.nvm/versions/node/*/bin/claude "$HOME"/.vscode-server*/extensions/anthropic.claude-code-*/resources/native-binary/claude "$HOME"/.cursor-server/extensions/anthropic.claude-code-*/resources/native-binary/claude 2>/dev/null); do
  case "$c" in /mnt/*|'') continue;; esac
  if [ -x "$c" ]; then claude=$c; break; fi
done
"#;
    Ok(format!("{find}app=$(wslpath -u {} 2>/dev/null)\n", quote(&exe.to_string_lossy())))
}

/// Las distribuciones en marcha que tienen Claude Code, y si ya usa esta app. Las apagadas no se
/// arrancan solo para mirar.
pub fn found() -> Vec<(String, bool)> {
    if !installed() {
        return vec![];
    }
    let Ok(script) = opening() else { return vec![] };
    let script = script + "[ -n \"$claude\" ] || exit 3\necho \"$app\"\ncat \"${CLAUDE_CONFIG_DIR:-$HOME}/.claude.json\" 2>/dev/null\nexit 0\n";
    let running = wsl(&["--list", "--running", "--quiet"], "", 8).unwrap_or_default();
    let look = |name: &str| {
        let said = wsl(&["-d", name, "--exec", "sh"], &script, 12).ok()?;
        let (app, settings) = said.split_once('\n').unwrap_or((&said, ""));
        let settings: serde_json::Value = serde_json::from_str(settings).unwrap_or_default();
        Some((name.to_string(), !app.is_empty() && settings["mcpServers"]["mwat"]["command"] == app))
    };
    running.lines().map(str::trim).filter(|n| !n.is_empty() && !n.starts_with("docker-desktop")).filter_map(look).collect()
}

/// Conecta o desconecta el Claude Code de una distribución, con su propio comando.
pub fn connect(name: &str, on: bool) -> Result<()> {
    let mut script = opening()? + "[ -n \"$claude\" ] || { echo 'No encuentro Claude Code ahí'; exit 1; }\nPATH=\"$(dirname \"$claude\"):$PATH\"\n";
    if on {
        // Se comprueba antes de tocar nada: hay quien tiene apagado el paso de Linux a Windows.
        script += "\"$app\" mcp </dev/null >/dev/null 2>&1 || { echo 'Este Linux no puede abrir programas de Windows. Revisa la opción interop de /etc/wsl.conf.'; exit 1; }\n";
    }
    script += "\"$claude\" mcp remove --scope user mwat </dev/null >/dev/null 2>&1\n";
    if on {
        script += &format!("\"$claude\" mcp add --scope user mwat -- \"$app\" mcp --wsl {} </dev/null 2>&1\n", quote(name));
    } else {
        script += "exit 0\n";
    }
    wsl(&["-d", name, "--exec", "sh"], &script, 60).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rutas_de_linux() {
        let there = |p| to_windows(p, "Ubuntu").map(|p| p.to_string_lossy().into_owned());
        assert_eq!(there("/home/ana/web/demo.mp4").unwrap(), r"\\wsl.localhost\Ubuntu\home\ana\web\demo.mp4");
        assert_eq!(there("/mnt/c/Users/ana/demo.mp4").unwrap(), r"C:\Users\ana\demo.mp4");
        assert_eq!(there("/mnt/d").unwrap(), r"D:\");
        assert_eq!(there("/mnt/datos/x").unwrap(), r"\\wsl.localhost\Ubuntu\mnt\datos\x");
        for other in ["demo.mp4", r"C:\x", "./a/b"] {
            assert!(there(other).is_none(), "{other}");
        }
        for path in ["/home/ana/web/demo.mp4", "/mnt/c/Users/ana/demo.mp4", "/tmp/ñandú 2.png"] {
            assert_eq!(to_linux(&to_windows(path, "Ubuntu").unwrap()), path);
        }
        assert_eq!(to_linux(Path::new(r"\\wsl$\Debian\tmp\a.png")), "/tmp/a.png");
        assert_eq!(owner(Path::new(r"\\wsl.localhost\Ubuntu-24.04\home\ana")).as_deref(), Some("Ubuntu-24.04"));
        assert_eq!(owner(Path::new(r"C:\Users\ana")), None);
    }

    #[test]
    fn comillas() {
        assert_eq!(quote(r"C:\Users\O'Hara\mwat.exe"), r"'C:\Users\O'\''Hara\mwat.exe'");
    }
}
