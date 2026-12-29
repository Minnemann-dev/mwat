//! Atajos de teclado. WebView2 los ofrece antes de que los vea la página, así funcionan igual
//! con el foco en el sitio o en la interfaz.
use tauri::{Runtime, Webview};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, Microsoft::Web::WebView2::Win32::COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};

/// Acción de un atajo, y si se repite al mantenerlo pulsado.
fn action(key: u32, ctrl: bool, shift: bool) -> Option<(&'static str, bool)> {
    let letter = char::from_u32(key).filter(|c| c.is_ascii_alphanumeric());
    Some(match (ctrl, shift, letter, key) {
        (true, false, Some('L'), _) => ("address", false),
        (true, false, Some('D'), _) => ("clone", false),
        (true, false, Some('W'), _) => ("close", false),
        (true, true, Some('I'), _) => ("devtools", false),
        (true, false, Some('R'), _) | (false, false, _, 0x74) => ("reload", false),
        (true, true, Some('R'), _) | (true, _, _, 0x74) | (_, true, _, 0x74) => ("reload-hard", false),
        (true, _, _, 0xBB | 0x6B) => ("bigger", true),
        (true, _, _, 0xBD | 0x6D) => ("smaller", true),
        (true, false, Some('0'), _) | (true, false, _, 0x60) => ("fit", false),
        (false, false, _, 0x77) => ("rotate", false),    // F8
        (false, false, _, 0x78) => ("cards", false),     // F9
        (false, false, _, 0x7A) => ("full", false),      // F11
        (false, false, _, 0x7B) => ("inspector", false), // F12
        _ => return None,
    })
}

pub fn listen<R: Runtime>(webview: &Webview<R>, run: impl Fn(&'static str) + Send + 'static) -> tauri::Result<()> {
    webview.with_webview(move |wv| {
        let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| unsafe {
            let Some(args) = args else { return Ok(()) };
            let (mut kind, mut key, mut status) = Default::default();
            args.KeyEventKind(&mut kind)?;
            args.VirtualKey(&mut key)?;
            args.PhysicalKeyStatus(&mut status)?;
            let down = |k: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY| GetKeyState(k.0.into()) < 0;
            // Con Alt pulsado es AltGr, que escribe símbolos como @ o €.
            if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN || down(VK_MENU) {
                return Ok(());
            }
            if let Some((name, repeats)) = action(key, down(VK_CONTROL), down(VK_SHIFT)) {
                args.SetHandled(true)?;
                if repeats || !status.WasKeyDown.as_bool() {
                    run(name);
                }
            }
            Ok(())
        }));
        let mut token = 0;
        if let Err(e) = unsafe { wv.controller().add_AcceleratorKeyPressed(&handler, &mut token) } {
            eprintln!("atajos: {e}");
        }
    })
}

#[cfg(test)]
mod tests {
    use super::action;

    #[test]
    fn atajos() {
        let name = |key: u32, ctrl, shift| action(key, ctrl, shift).map(|a| a.0);
        assert_eq!(name('L' as u32, true, false), Some("address"));
        assert_eq!(name('L' as u32, false, false), None, "sin Ctrl se escribe una letra");
        assert_eq!(name(0x74, false, false), Some("reload"));
        assert_eq!(name(0x74, true, false), Some("reload-hard"));
        assert_eq!(name('R' as u32, true, true), Some("reload-hard"));
        assert_eq!(name('I' as u32, true, true), Some("devtools"));
        assert_eq!(name(0x6B, true, false), Some("bigger"));
        assert_eq!(name(0x78, false, false), Some("cards"));
        assert_eq!(name('C' as u32, true, false), None, "copiar sigue funcionando");
    }
}
