fn main() {
    // Declarar los comandos los somete a los permisos de capabilities/:
    // sin esto, cualquier webview de la app podría invocarlos.
    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(&[
            "devices",
            "place_site",
            "apply_view",
            "navigate",
            "history_go",
            "reload",
            "show_site",
            "set_network",
            "capture",
            "save_png",
            "watch_pick",
            "watch_stop",
            "open_inspector",
            "open_devtools",
            "inspector_snapshot",
            "inspector_clear",
            "inspector_options",
            "response_body",
            "request_body",
            "as_curl",
            "evaluate",
            "storage",
        ])),
    )
    .expect("fallo al preparar la compilación de Tauri");
}
