//! Avisa cuando cambian los archivos de una carpeta, agrupando ráfagas.
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::Duration;

const IGNORED: &[&str] = &["node_modules", ".git", "target", "dist", ".next", ".cache"];
const QUIET: Duration = Duration::from_millis(250);

/// Se comparan solo las carpetas bajo `root`, para poder vigilar un `dist` elegido a propósito.
fn relevant(root: &Path, path: &Path) -> bool {
    !path
        .strip_prefix(root)
        .unwrap_or(path)
        .components()
        .any(|c| IGNORED.iter().any(|i| c.as_os_str() == *i))
}

/// Vigila `root` hasta que se suelte el valor devuelto.
pub fn watch(
    root: PathBuf,
    on_change: impl Fn() + Send + 'static,
) -> notify::Result<RecommendedWatcher> {
    let (tx, rx) = channel::<()>();
    let base = root.clone();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
        if let Ok(event) = event {
            if !matches!(event.kind, EventKind::Access(_))
                && event.paths.iter().any(|p| relevant(&base, p))
            {
                let _ = tx.send(());
            }
        }
    })?;
    watcher.watch(&root, RecursiveMode::Recursive)?;
    std::thread::spawn(move || {
        // Al soltar el watcher se cierra el canal y termina el hilo.
        while rx.recv().is_ok() {
            loop {
                match rx.recv_timeout(QUIET) {
                    Ok(()) => continue,
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
            on_change();
        }
    });
    Ok(watcher)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carpetas_ignoradas() {
        let root = Path::new("/p/dist");
        assert!(relevant(root, Path::new("/p/dist/index.html")));
        assert!(!relevant(root, Path::new("/p/dist/node_modules/a.js")));
        assert!(!relevant(root, Path::new("/p/dist/.git/HEAD")));
    }

    #[test]
    fn agrupa_cambios() {
        let dir = std::env::temp_dir().join(format!("movilview-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (tx, rx) = channel();
        let watcher = watch(dir.clone(), move || tx.send(()).unwrap()).unwrap();
        for n in 0..5 {
            std::fs::write(dir.join("a.txt"), n.to_string()).unwrap();
        }
        rx.recv_timeout(Duration::from_secs(5)).expect("sin aviso");
        assert!(rx.recv_timeout(Duration::from_millis(600)).is_err(), "avisos de más");
        drop(watcher);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
