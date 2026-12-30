#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod address;
mod agent;
mod cdp;
mod commands;
mod connect;
mod devices;
mod dialogs;
mod glass;
mod group;
mod inspector;
mod instance;
mod keys;
mod mcp;
mod perf;
mod permissions;
mod pipe;
mod place;
mod session;
mod shape;
mod single;
mod store;
mod tone;
mod vault;
mod watcher;
mod wsl;

use instance::App;
use tauri::{AppHandle, Emitter, Manager, RunEvent};

type Result<T> = std::result::Result<T, String>;

/// Abre el teléfono principal o lo trae al frente.
async fn launch(app: AppHandle) {
    if let Err(e) = instance::open(&app, store::MAIN, None, single::Quiet::asked()).await {
        instance::complain(e).await;
        if app.windows().is_empty() {
            app.exit(1);
        }
    }
}

fn setup(app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle().clone();
    app.manage(App::new(&handle));
    agent::serve(handle.clone(), handle.state::<App>().home.clone());
    tauri::async_runtime::spawn(launch(handle.clone()));
    let other = handle.clone();
    single::listen(move || {
        instance::come_forward(&other);
        tauri::async_runtime::block_on(launch(other.clone()));
    });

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
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "mcp") {
        mcp::run(&args[1..]);
    }
    match single::first() {
        Ok(true) => {}
        Ok(false) => return,
        Err(e) => return tauri::async_runtime::block_on(instance::complain(e)),
    }
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::boot,
            commands::screen,
            commands::arrange,
            commands::dissolve,
            commands::drag,
            commands::group_align,
            commands::group_zoom,
            commands::group_minimize,
            commands::share,
            commands::focus,
            commands::density,
            commands::scrolled,
            commands::live,
            commands::finger,
            commands::wheel,
            commands::film_note,
            commands::film_script,
            commands::film_frame,
            commands::film_write,
            commands::film_progress,
            commands::film_export,
            commands::film_reveal,
            commands::record,
            commands::agent_stop,
            commands::connect_status,
            commands::connect_code,
            commands::connect_wsl,
            commands::connect_desktop,
            commands::answer_dialog,
            commands::permissions,
            commands::set_permission,
            commands::set_location,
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
            commands::inspector_glass,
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
        .expect("no se pudo iniciar MWAT")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                if let Err(e) = app.state::<App>().flush() {
                    eprintln!("{e}");
                }
            }
        });
}
