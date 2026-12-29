#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod address;
mod cdp;
mod commands;
mod devices;
mod glass;
mod inspector;
mod instance;
mod keys;
mod perf;
mod place;
mod session;
mod shape;
mod store;
mod vault;
mod watcher;

use instance::App;
use tauri::{AppHandle, Emitter, Manager, RunEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

type Result<T> = std::result::Result<T, String>;

/// Abre el teléfono principal o lo trae al frente.
fn launch(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = instance::open(&app, store::MAIN, None).await {
            app.dialog().message(e).title("MovilView").kind(MessageDialogKind::Error).blocking_show();
            app.exit(1);
        }
    });
}

fn setup(app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle().clone();
    app.manage(App::new(&handle));
    launch(&handle);

    let notify = handle.clone();
    if let Err(e) = glass::on_change(move || drop(notify.emit("glass", glass::enabled()))) {
        eprintln!("ajustes de transparencia: {e}");
    }
    let cleaner = handle.clone();
    tauri::async_runtime::spawn(async move {
        instance::pause(3000).await;
        instance::empty_trash(&cleaner).await;
    });
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(700));
        if let Err(e) = handle.state::<App>().flush() {
            eprintln!("{e}");
        }
    });
    Ok(())
}

fn main() {
    let mut builder = tauri::Builder::default();
    // Las pruebas usan otra carpeta de datos y deben poder convivir con la app abierta.
    if std::env::var_os("MOVILVIEW_HOME").is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| launch(app)));
    }
    builder
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::boot,
            commands::screen,
            commands::arrange,
            commands::dissolve,
            commands::drag,
            commands::focus,
            commands::apply_view,
            commands::navigate,
            commands::history_go,
            commands::reload,
            commands::set_network,
            commands::freeze,
            commands::capture,
            commands::save_png,
            commands::watch_pick,
            commands::watch_stop,
            commands::perf,
            commands::save,
            commands::save_prefs,
            commands::clone_phone,
            commands::open_phone,
            commands::edit_phone,
            commands::delete_phone,
            commands::open_inspector,
            commands::open_devtools,
            commands::inspector_boot,
            commands::inspector_clear,
            commands::inspector_options,
            commands::response_body,
            commands::request_body,
            commands::as_curl,
            commands::evaluate,
            commands::storage,
        ])
        .setup(setup)
        .build(tauri::generate_context!())
        .expect("no se pudo iniciar MovilView")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                if let Err(e) = app.state::<App>().flush() {
                    eprintln!("{e}");
                }
            }
        });
}
