//! Una sola copia del programa por carpeta de datos.
//!
//! La copia nueva pide a la que ya está abierta que muestre el teléfono principal. Si esa otra se
//! está cerrando no contesta, y la nueva ocupa su lugar en cuanto termina.
use windows::{
    core::{Result, HSTRING},
    Win32::{
        Foundation::{CloseHandle, ERROR_TIMEOUT, HANDLE, WAIT_EVENT, WAIT_OBJECT_0, WAIT_TIMEOUT},
        System::Threading::{
            CreateEventW, CreateMutexW, OpenEventW, ResetEvent, SetEvent, WaitForMultipleObjects, WaitForSingleObject, INFINITE,
            SYNCHRONIZATION_SYNCHRONIZE,
        },
        UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY},
    },
};

fn name(what: &str) -> HSTRING {
    let folder = std::env::var("MWAT_HOME").unwrap_or_default().replace('\\', "/");
    format!("Local\\dev.mwat.app {what} {folder}").into()
}

/// Avisos entre copias: «muestra el principal» y «hecho».
fn signals() -> Result<(HANDLE, HANDLE)> {
    unsafe {
        Ok((CreateEventW(None, false, false, &name("mostrar"))?, CreateEventW(None, false, false, &name("hecho"))?))
    }
}

/// Si esta copia debe seguir adelante, porque no hay otra o porque la que había terminó.
pub fn first() -> crate::Result<bool> {
    wait().map_err(|e| format!("MWAT ya está abierto, pero no responde. Ciérralo desde el Administrador de tareas.\n\n{e}"))
}

fn wait() -> Result<bool> {
    let (show, done) = signals()?;
    unsafe {
        let lock = CreateMutexW(None, false, &name("abierto"))?;
        for _ in 0..40 {
            // Solo puede ponerse al frente el programa que el usuario acaba de abrir: cede ese permiso.
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            ResetEvent(done)?;
            SetEvent(show)?;
            match WaitForMultipleObjects(&[lock, done], false, 250) {
                WAIT_TIMEOUT => {}
                WAIT_EVENT(1) => return Ok(false),
                _ => return ResetEvent(show).map(|()| true),
            }
        }
    }
    Err(ERROR_TIMEOUT.to_hresult().into())
}

/// Mientras exista, la app se abre sin quitar el foco: la pidió una IA y no el usuario.
pub struct Quiet(HANDLE);

// Un identificador de Windows sirve desde cualquier hilo.
unsafe impl Send for Quiet {}

impl Quiet {
    pub fn new() -> Option<Self> {
        unsafe { CreateEventW(None, true, false, &name("discreto")) }.ok().map(Self)
    }

    pub fn asked() -> bool {
        unsafe { OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, &name("discreto")) }.map(Self).is_ok()
    }
}

impl Drop for Quiet {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Atiende a las copias que se abran después. `open` no debe volver si el programa está terminando.
pub fn listen(open: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        let Ok((show, done)) = signals() else { return };
        while unsafe { WaitForSingleObject(show, INFINITE) } == WAIT_OBJECT_0 {
            open();
            let _ = unsafe { SetEvent(done) };
        }
    });
}
