//! Recorta una ventana a lo que debe verse. Fuera del recorte no se dibuja nada y los clics
//! llegan a lo que haya detrás.
use serde::{Deserialize, Serialize};
use windows::Win32::{
    Foundation::HWND,
    Graphics::Gdi::{
        CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, HRGN,
        RGN_COMBINE_MODE, RGN_DIFF, RGN_OR,
    },
};

/// Rectángulo en píxeles físicos, con radio de esquina.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub r: i32,
}

fn combine(region: HRGN, areas: &[Area], mode: RGN_COMBINE_MODE) {
    for a in areas {
        unsafe {
            // Las regiones excluyen el borde inferior derecho, de ahí el +1.
            let other =
                CreateRoundRectRgn(a.x, a.y, a.x + a.w + 1, a.y + a.h + 1, a.r * 2, a.r * 2);
            CombineRgn(Some(region), Some(region), Some(other), mode);
            let _ = DeleteObject(other.into());
        }
    }
}

/// Deja visible la unión de `show` menos `cut`. Sin áreas, la ventana desaparece sin ocultarse,
/// de modo que la página no recibe avisos de visibilidad.
pub fn clip(hwnd: HWND, show: &[Area], cut: &[Area]) {
    unsafe {
        let region = CreateRectRgn(0, 0, 0, 0);
        combine(region, show, RGN_OR);
        combine(region, cut, RGN_DIFF);
        // Windows pasa a ser dueño de la región: no se libera aquí.
        SetWindowRgn(hwnd, Some(region), true);
    }
}
