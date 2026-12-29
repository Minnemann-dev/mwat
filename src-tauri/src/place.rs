//! Dónde está la ventana: la mueve al arrastrar el teléfono y la corre lo justo cuando algo
//! no cabe en la pantalla. La posición que cuenta es el centro del teléfono, porque la ventana
//! es más grande que lo que se ve.
use crate::shape::Area;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering::SeqCst},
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
            GetCursorPos, GetSystemMetrics, GetWindowRect, IsIconic, SetWindowPos, SM_SWAPBUTTON,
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
    /// Se quiso recolocar estando minimizada: queda para cuando vuelva. Va aparte de `state` porque
    /// se consulta desde los avisos de tamaño, que Windows envía en medio de `arrange`.
    late: AtomicBool,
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
        Arc::new(Self { state: Mutex::new(state), ..Default::default() })
    }

    pub fn home(&self) -> Option<Point> {
        self.state.lock().unwrap().home
    }

    /// Área útil de la pantalla donde está.
    pub fn work(&self) -> Area {
        work_area(self.home().unwrap_or_default())
    }

    /// Cambia su sitio. Se mueve la próxima vez que la interfaz se recoloque.
    pub fn settle(&self, home: Point) {
        let mut s = self.state.lock().unwrap();
        s.home = Some(home);
        s.home_bounds = Area::default();
    }

    /// Si al volver de estar minimizada hay que recolocarla.
    pub fn late(&self) -> bool {
        self.late.swap(false, SeqCst)
    }

    fn begin(&self) -> u64 {
        self.turn.fetch_add(1, SeqCst) + 1
    }

    /// Aplica el tamaño de la ventana sin mover el teléfono y, si `bounds` no cabe en la
    /// pantalla, lo corre. Al volver a verse solo lo que se veía, regresa a su sitio.
    pub fn arrange(self: &Arc<Self>, hwnd: HWND, size: Point, center: Point, bounds: Area, slide: bool) {
        if unsafe { IsIconic(hwnd) }.as_bool() {
            self.late.store(true, SeqCst);
            return;
        }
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

    /// Sigue al mouse hasta que se suelta el botón, junto con `others`, y avisa de la posición final
    /// de cada uno, en el mismo orden. No se usa el
    /// arrastre de Windows porque devuelve hacia abajo las ventanas que asoman por arriba, y
    /// aquí la parte de arriba es invisible.
    pub fn drag(self: &Arc<Self>, hwnd: HWND, others: Vec<(HWND, Arc<Self>)>, done: impl FnOnce(Vec<Point>) + Send + 'static) {
        let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        let button = if swapped { VK_RBUTTON } else { VK_LBUTTON };
        self.follow(hwnd, others, move || (unsafe { GetAsyncKeyState(button.0.into()) } < 0).then(cursor), done);
    }

    /// `mouse` dice dónde está el puntero mientras siga presionado.
    fn follow(self: &Arc<Self>, hwnd: HWND, others: Vec<(HWND, Arc<Self>)>, mut mouse: impl FnMut() -> Option<Point> + Send + 'static, done: impl FnOnce(Vec<Point>) + Send + 'static) {
        let from = cursor();
        let turn = self.begin();
        let all = || std::iter::once((hwnd, self.clone())).chain(others.iter().cloned());
        let group: Vec<_> = all().map(|(hwnd, place)| {
            if !Arc::ptr_eq(&place, self) {
                place.begin();
            }
            place.state.lock().unwrap().dragging = true;
            let r = rect(hwnd);
            (hwnd.0 as isize, place, (r.left, r.top))
        }).collect();
        let place = self.clone();
        std::thread::spawn(move || {
            let mut last = (0, 0);
            while let (Some(now), true) = (mouse(), place.turn.load(SeqCst) == turn) {
                let by = (now.0 - from.0, now.1 - from.1);
                if by != last {
                    last = by;
                    for (hwnd, _, start) in &group {
                        shift(HWND(*hwnd as _), (start.0 + by.0, start.1 + by.1));
                    }
                }
                frame();
            }
            let homes = group.iter().map(|(_, place, start)| {
                let mut s = place.state.lock().unwrap();
                s.dragging = false;
                let home = (start.0 + last.0 + s.center.0, start.1 + last.1 + s.center.1);
                if last != (0, 0) {
                    s.home = Some(home);
                    s.home_bounds = s.bounds;
                }
                home
            }).collect();
            if last != (0, 0) {
                done(homes);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrastrar_uno_lleva_a_los_demas() {
        use windows::{core::w, Win32::UI::WindowsAndMessaging::*};
        let window = |x| unsafe { CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, x, 40, 200, 300, None, None, None, None) }.unwrap();
        let (a, b) = (window(100), window(500));
        let (one, two) = (Place::new(None), Place::new(None));
        for place in [&one, &two] {
            place.state.lock().unwrap().center = (100, 150);
        }
        let from = cursor();
        let mut steps = 0;
        let mouse = move || { steps += 1; (steps < 20).then_some((from.0 + steps * 3, from.1 - steps)) };
        let (tx, rx) = std::sync::mpsc::channel();
        one.follow(a, vec![(b, two.clone())], mouse, move |homes| tx.send(homes).unwrap());
        let start = std::time::Instant::now();
        let homes = loop {
            let mut msg = MSG::default();
            while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe { DispatchMessageW(&msg) };
            }
            if let Ok(homes) = rx.try_recv() {
                break homes;
            }
            assert!(start.elapsed().as_secs() < 5, "no terminó");
        };
        let mut msg = MSG::default();
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {}
        // El mouse real pudo moverse un poco entre que se leyó y que empezó.
        let near = |p: Point, q: Point| (p.0 - q.0).abs() < 60 && (p.1 - q.1).abs() < 60;
        assert!(near(homes[0], (257, 171)) && homes[1] == (homes[0].0 + 400, homes[0].1), "{homes:?}");
        assert_eq!((one.home(), two.home()), (Some(homes[0]), Some(homes[1])));
        assert_eq!((rect(a).left + 100, rect(b).left + 100), (homes[0].0, homes[1].0), "las ventanas están donde se dice");
    }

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
