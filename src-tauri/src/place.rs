//! Dónde está la ventana: la mueve al arrastrar el teléfono y la corre lo justo cuando algo
//! no cabe en la pantalla. La posición que cuenta es el centro del teléfono, porque la ventana
//! es más grande que lo que se ve.
use crate::shape::Area;
use std::sync::{
    atomic::{AtomicU64, Ordering::SeqCst},
    Arc, Mutex,
};
use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::{
        Dwm::DwmFlush,
        Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST},
    },
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON},
        WindowsAndMessaging::{
            GetCursorPos, GetSystemMetrics, GetWindowRect, SetWindowPos, SM_SWAPBUTTON,
            SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
        },
    },
};

pub type Point = (i32, i32);
const SLIDE_MS: f64 = 200.0;

#[derive(Default, Clone, Copy)]
struct State {
    /// Centro del teléfono dentro de la ventana.
    center: Point,
    /// Dónde dejó el usuario ese centro, en la pantalla.
    home: Option<Point>,
    /// Zona que se ve, relativa a la ventana; y la que se veía cuando la dejó ahí.
    bounds: Area,
    home_bounds: Area,
    dragging: bool,
}

#[derive(Default)]
pub struct Place {
    state: Mutex<State>,
    /// Cada movimiento nuevo cancela el anterior.
    turn: AtomicU64,
}

fn rect(hwnd: HWND) -> RECT {
    let mut r = RECT::default();
    let _ = unsafe { GetWindowRect(hwnd, &mut r) };
    r
}

fn cursor() -> Point {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

fn shift(hwnd: HWND, (x, y): Point) {
    let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
    let _ = unsafe { SetWindowPos(hwnd, None, x, y, 0, 0, flags) };
}

/// Espera al siguiente fotograma.
fn frame() {
    if unsafe { DwmFlush() }.is_err() {
        std::thread::sleep(std::time::Duration::from_millis(8));
    }
}

/// Área útil, sin la barra de tareas, del monitor que contiene el punto o el más cercano.
pub fn work_area((x, y): Point) -> Area {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let _ = GetMonitorInfoW(monitor, &mut info);
    }
    let r = info.rcWork;
    Area { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top, r: 0 }
}

/// Mueve `pos` lo mínimo para que `bounds` quepa en `work`. Si no cabe, manda la esquina
/// superior izquierda.
fn fit(pos: Point, bounds: Area, work: Area) -> Point {
    let axis = |pos: i32, start: i32, len: i32, from: i32, size: i32| {
        let pos = pos - (pos + start + len - from - size).max(0);
        pos + (from - pos - start).max(0)
    };
    (axis(pos.0, bounds.x, bounds.w, work.x, work.w), axis(pos.1, bounds.y, bounds.h, work.y, work.h))
}

impl Place {
    pub fn new(home: Option<Point>) -> Arc<Self> {
        let state = State { home, ..Default::default() };
        Arc::new(Self { state: Mutex::new(state), turn: AtomicU64::new(0) })
    }

    pub fn home(&self) -> Option<Point> {
        self.state.lock().unwrap().home
    }

    /// Ancho de lo que se ve, para abrir un clon al lado.
    pub fn work(&self) -> Area {
        work_area(self.home().unwrap_or_default())
    }

    fn begin(&self) -> u64 {
        self.turn.fetch_add(1, SeqCst) + 1
    }

    /// Aplica el tamaño de la ventana sin mover el teléfono y, si `bounds` no cabe en la
    /// pantalla, lo corre. Al volver a verse solo lo que se veía, regresa a su sitio.
    pub fn arrange(self: &Arc<Self>, hwnd: HWND, size: Point, center: Point, bounds: Area, slide: bool) {
        let mut s = self.state.lock().unwrap();
        let first = s.bounds == Area::default();
        let r = rect(hwnd);
        let home = *s.home.get_or_insert_with(|| {
            let work = work_area((0, 0));
            (work.x + work.w / 2, work.y + work.h / 2)
        });
        let now = if first { home } else { (r.left + s.center.0, r.top + s.center.1) };
        s.center = center;
        s.bounds = bounds;
        let from = (now.0 - center.0, now.1 - center.1);
        if (r.left, r.top) != from || (r.right - r.left, r.bottom - r.top) != size {
            let flags = SWP_NOZORDER | SWP_NOACTIVATE;
            let _ = unsafe { SetWindowPos(hwnd, None, from.0, from.1, size.0, size.1, flags) };
        }
        if s.dragging {
            return;
        }
        let rest = (home.0 - center.0, home.1 - center.1);
        let to = if bounds == s.home_bounds { rest } else { fit(rest, bounds, work_area(home)) };
        drop(s);
        let turn = self.begin();
        if to == from {
        } else if first || !slide {
            shift(hwnd, to);
        } else {
            let (place, hwnd) = (self.clone(), hwnd.0 as isize);
            std::thread::spawn(move || {
                let start = std::time::Instant::now();
                loop {
                    let t = (start.elapsed().as_secs_f64() * 1000.0 / SLIDE_MS).min(1.0);
                    let eased = 1.0 - (1.0 - t).powi(3);
                    let step = |a: i32, b: i32| a + ((b - a) as f64 * eased).round() as i32;
                    if place.turn.load(SeqCst) != turn {
                        return;
                    }
                    shift(HWND(hwnd as _), (step(from.0, to.0), step(from.1, to.1)));
                    if t >= 1.0 {
                        return;
                    }
                    frame();
                }
            });
        }
    }

    /// Sigue al mouse hasta que se suelta el botón y avisa de la posición final. No se usa el
    /// arrastre de Windows porque devuelve hacia abajo las ventanas que asoman por arriba, y
    /// aquí la parte de arriba es invisible.
    pub fn drag(self: &Arc<Self>, hwnd: HWND, done: impl FnOnce(Point) + Send + 'static) {
        let turn = self.begin();
        self.state.lock().unwrap().dragging = true;
        let (place, hwnd) = (self.clone(), hwnd.0 as isize);
        std::thread::spawn(move || {
            let hwnd = HWND(hwnd as _);
            let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
            let button = if swapped { VK_RBUTTON } else { VK_LBUTTON };
            let (from, r) = (cursor(), rect(hwnd));
            let mut last = (r.left, r.top);
            while unsafe { GetAsyncKeyState(button.0.into()) } < 0 && place.turn.load(SeqCst) == turn {
                let now = cursor();
                let pos = (r.left + now.0 - from.0, r.top + now.1 - from.1);
                if pos != last {
                    last = pos;
                    shift(hwnd, pos);
                }
                frame();
            }
            let mut s = place.state.lock().unwrap();
            s.dragging = false;
            if last != (r.left, r.top) {
                let home = (last.0 + s.center.0, last.1 + s.center.1);
                s.home = Some(home);
                s.home_bounds = s.bounds;
                drop(s);
                done(home);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corre_lo_justo() {
        let work = Area { x: 0, y: 0, w: 1000, h: 800, r: 0 };
        let bounds = Area { x: 100, y: 50, w: 400, h: 600, r: 0 };
        assert_eq!(fit((200, 20), bounds, work), (200, 20), "si cabe no se mueve");
        assert_eq!(fit((700, 20), bounds, work), (500, 20), "borde derecho");
        assert_eq!(fit((-300, -90), bounds, work), (-100, -50), "arriba a la izquierda");
        let tall = Area { h: 900, ..bounds };
        assert_eq!(fit((0, 300), tall, work), (0, -50), "lo que no cabe se alinea arriba");
    }
}
