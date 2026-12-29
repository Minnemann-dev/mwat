fn main() {
    // Declarar los comandos los somete a los permisos de capabilities/:
    // sin esto, cualquier webview de la app podría invocarlos.
    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(&[
            "boot",
            "screen",
            "arrange",
            "dissolve",
            "drag",
            "focus", "answer_dialog",
            "apply_view",
            "navigate",
            "history_go",
            "reload",
            "set_network",
            "freeze",
            "capture",
            "save_png",
            "watch_pick",
            "watch_stop",
            "perf",
            "save",
            "save_prefs",
            "clone_phone",
            "open_phone",
            "edit_phone",
            "delete_phone",
            "open_inspector",
            "open_devtools",
            "inspector_boot",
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
