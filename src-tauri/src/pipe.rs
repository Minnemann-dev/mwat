//! Canal entre la app y quien la maneja desde fuera, como `mwat mcp`. Es una tubería con nombre: a
//! diferencia de un puerto local, ninguna página web puede conectarse a ella.
use crate::store;
use serde_json::{json, Value};
use std::{
    ffi::c_void,
    future::Future,
    io::{Error, ErrorKind, Result},
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions};
use windows::{
    core::w,
    Win32::{
        Foundation::ERROR_PIPE_BUSY,
        Security::{
            Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1},
            PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES,
        },
    },
};

const PREFIX: &str = r"\\.\pipe\mwat-";

/// Archivo donde la app anota cómo encontrar el canal.
pub fn note(home: &Path) -> PathBuf {
    home.join("control.json")
}

fn create(name: &str, first: bool) -> Result<NamedPipeServer> {
    let mut security = PSECURITY_DESCRIPTOR::default();
    // Solo el usuario que abrió la app. El descriptor se libera al terminar el programa.
    unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(w!("D:P(A;;GA;;;OW)"), SDDL_REVISION_1, &mut security, None)? };
    let mut attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: security.0,
        bInheritHandle: false.into(),
    };
    let mut options = ServerOptions::new();
    options.first_pipe_instance(first).reject_remote_clients(true);
    unsafe { options.create_with_security_attributes_raw(name, &mut attributes as *mut _ as *mut c_void) }
}

/// Atiende conexiones mientras viva la app.
pub async fn serve<F>(home: &Path, attend: impl Fn(NamedPipeServer) -> F) -> Result<()>
where
    F: Future<Output = ()> + Send + 'static,
{
    let name = format!("{PREFIX}{}", uuid::Uuid::new_v4().simple());
    let mut next = create(&name, true)?;
    let note = json!({"pipe": name, "version": env!("CARGO_PKG_VERSION")});
    store::write(self::note(home), note.to_string().as_bytes())?;
    loop {
        // Quien se conecta y se va enseguida deja la tubería inservible: se cambia por otra.
        let arrived = next.connect().await.is_ok();
        let ready = std::mem::replace(&mut next, create(&name, false)?);
        if arrived {
            tauri::async_runtime::spawn(attend(ready));
        }
    }
}

/// Se conecta a la app abierta con esa carpeta de datos.
pub async fn connect(home: &Path) -> Result<NamedPipeClient> {
    let note: Value = serde_json::from_slice(&std::fs::read(note(home))?)?;
    let name = note["pipe"].as_str().filter(|n| n.starts_with(PREFIX)).ok_or(ErrorKind::InvalidData)?;
    for _ in 0..100 {
        match ClientOptions::new().open(name) {
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) => tokio::time::sleep(Duration::from_millis(20)).await,
            result => return result,
        }
    }
    Err(Error::from(ErrorKind::TimedOut))
}
