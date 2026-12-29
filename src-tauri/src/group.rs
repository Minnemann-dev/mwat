//! Los teléfonos abiertos como un conjunto: alinearlos, cambiarles el tamaño, y minimizarlos o
//! traerlos de vuelta a la vez. Si el usuario los agrupa, moverlos también es cosa de todos.
use crate::{
    instance::{App, Phone},
    place::Point,
    shape::Area,
    Result,
};
use std::{collections::HashSet, sync::Arc};
use tauri::{AppHandle, Manager};

// Aire alrededor de cada teléfono, en píxeles CSS: arriba va su cápsula.
const TOP: f64 = 62.0;
const BOTTOM: f64 = 16.0;
const SIDE: f64 = 16.0;
const GAP: f64 = 28.0;
/// Más pequeños no servirían para nada.
const LEAST: f64 = 0.3;

/// Teléfonos minimizados a la vez: al volver uno, vuelven todos.
#[derive(Default)]
pub struct Hidden {
    phones: HashSet<String>,
    /// Se están minimizando o restaurando: los avisos de Windows de ahora no cuentan.
    busy: bool,
}

/// Reparte unos teléfonos, por su ancho y alto, en filas centradas. Devuelve cuánto hay que
/// encogerlos para que quepan, y sus centros.
fn rows(sizes: &[(f64, f64)], work: Area, k: f64) -> (f64, Vec<Point>) {
    let (w, h) = (work.w as f64, work.h as f64);
    let split = |rows: usize| sizes.chunks(sizes.len().div_ceil(rows)).collect::<Vec<_>>();
    let tall = |row: &[(f64, f64)]| row.iter().map(|s| s.1).fold(0.0, f64::max);
    let wide = |row: &[(f64, f64)]| row.iter().map(|s| s.0).sum::<f64>();
    let shrink = |rows: &[&[(f64, f64)]]| {
        let across = rows.iter().map(|r| (w - (2.0 * SIDE + GAP * (r.len() - 1) as f64) * k) / wide(r)).fold(1.0, f64::min);
        across.min((h - (TOP + BOTTOM) * k * rows.len() as f64) / rows.iter().map(|r| tall(r)).sum::<f64>())
    };
    // Más filas, solo si así se ven más grandes.
    let mut best = split(1);
    for n in 2..=sizes.len() {
        let next = split(n);
        if shrink(&next) > shrink(&best) * 1.02 {
            best = next;
        }
    }
    let f = shrink(&best).max(0.05);
    let high = |row: &[(f64, f64)]| tall(row) * f + (TOP + BOTTOM) * k;
    let mut y = work.y as f64 + (h - best.iter().map(|r| high(r)).sum::<f64>()) / 2.0;
    let mut centers = vec![];
    for row in &best {
        let mut x = work.x as f64 + (w - wide(row) * f - GAP * k * (row.len() - 1) as f64) / 2.0;
        for (width, _) in *row {
            centers.push(((x + width * f / 2.0).round() as i32, (y + TOP * k + tall(row) * f / 2.0).round() as i32));
            x += width * f + GAP * k;
        }
        y += high(row);
    }
    (f, centers)
}

/// Un teléfono abierto, con lo que mide al 100 %, su tamaño actual y los píxeles por píxel CSS.
struct Member {
    phone: Arc<Phone>,
    home: Point,
    size: (f64, f64),
    scale: f64,
    ratio: f64,
}

/// Los abiertos, de izquierda a derecha.
async fn members(app: &AppHandle) -> Vec<Member> {
    let mut all = vec![];
    for phone in app.state::<App>().open_phones() {
        let Ok(m) = phone.ui("globalThis.mwat?.extent()").await else { continue };
        let n = |name: &str| m[name].as_f64().unwrap_or(1.0);
        if let (Some(home), true) = (phone.place.home(), m.is_object()) {
            all.push(Member { home, size: (n("w"), n("h")), scale: n("scale"), ratio: n("ratio"), phone });
        }
    }
    all.sort_by_key(|m| m.home);
    all
}

/// Lleva cada teléfono a su nuevo sitio y tamaño.
async fn settle(moves: Vec<(Arc<Phone>, Point, f64)>, close: bool) -> Result<()> {
    for (phone, home, _) in &moves {
        phone.place.settle(*home);
        phone.edit(|r| r.center = Some(*home));
    }
    let work = moves.into_iter().map(|(phone, _, zoom)| {
        tauri::async_runtime::spawn(async move { phone.ui(&format!("mwat.resize({zoom:.3}, {close})")).await })
    });
    for job in work.collect::<Vec<_>>() {
        job.await.map_err(|e| e.to_string())??;
    }
    Ok(())
}

/// Los pone en fila en la pantalla de `by`. Con `fit`, todos al mismo tamaño y tan grandes como
/// quepan; sin él conservan el suyo, salvo que no quepan.
pub async fn align(by: &Phone, fit: bool) -> Result<usize> {
    restore(&by.app, None);
    let all = members(&by.app).await;
    let Some(first) = all.first() else { return Ok(0) };
    let sizes: Vec<_> = all.iter().map(|m| if fit { m.size } else { (m.size.0 * m.scale, m.size.1 * m.scale) }).collect();
    let (f, centers) = rows(&sizes, by.place.work(), first.ratio);
    let count = all.len();
    let zoom = |m: &Member| (if fit { f } else { m.scale * f }).max(LEAST);
    settle(all.into_iter().zip(centers).map(|(m, c)| { let z = zoom(&m); (m.phone, c, z) }).collect(), true).await?;
    Ok(count)
}

/// Les da a todos el mismo tamaño, sin descolocar el conjunto.
pub async fn zoom(app: &AppHandle, by: &str, to: impl Fn(f64) -> f64) -> Result<()> {
    let all = members(app).await;
    let Some(was) = all.iter().find(|m| m.phone.id == by).or(all.first()).map(|m| m.scale) else { return Ok(()) };
    let (z, n) = (to(was).clamp(0.4, 1.5), all.len() as f64);
    let middle = all.iter().fold((0.0, 0.0), |c, m| (c.0 + m.home.0 as f64 / n, c.1 + m.home.1 as f64 / n));
    let along = |at: i32, middle: f64| (middle + (at as f64 - middle) * z / was).round() as i32;
    settle(all.into_iter().map(|m| (m.phone, (along(m.home.0, middle.0), along(m.home.1, middle.1)), z)).collect(), false).await
}

pub fn minimize(app: &AppHandle) {
    let state = app.state::<App>();
    let phones = state.open_phones();
    {
        let mut hidden = state.hidden.lock().unwrap();
        if hidden.busy {
            return;
        }
        *hidden = Hidden { phones: phones.iter().map(|p| p.id.clone()).collect(), busy: true };
    }
    phones.iter().filter_map(|p| p.window().ok()).for_each(|w| drop(w.minimize()));
    done(app);
}

/// Devuelve a la pantalla los que se minimizaron a la vez, y deja delante a `by`, que fue el primero
/// en volver. Si no es por ninguno, los devuelve todos.
pub fn restore(app: &AppHandle, by: Option<&str>) {
    let state = app.state::<App>();
    let phones = {
        let mut hidden = state.hidden.lock().unwrap();
        if hidden.busy {
            return;
        }
        hidden.busy = true;
        let together = std::mem::take(&mut hidden.phones);
        if by.is_some() { together } else { state.open_phones().iter().map(|p| p.id.clone()).collect() }
    };
    let windows = |id: &String| state.phone(id).and_then(|p| p.window().ok());
    phones.iter().filter(|id| Some(id.as_str()) != by).filter_map(windows).filter(|w| w.is_minimized().unwrap_or(false)).for_each(|w| drop(w.unminimize()));
    if let Some(window) = by.and_then(|id| windows(&id.to_string())) {
        let _ = window.set_focus();
    }
    done(app);
}

/// Los avisos de Windows llegan por la misma cola: cuando toque esto, ya habrán pasado.
fn done(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || handle.state::<App>().hidden.lock().unwrap().busy = false);
}

/// La ventana de un teléfono cambió de tamaño: quizá se minimizó o volvió.
pub fn noticed(phone: &Phone) {
    let state = phone.state();
    let Ok(minimized) = phone.window().and_then(|w| w.is_minimized().map_err(|e| e.to_string())) else { return };
    if !minimized && phone.place.late() {
        phone.emit("moved", true);
    }
    let (together, busy) = {
        let hidden = state.hidden.lock().unwrap();
        (hidden.phones.contains(&phone.id), hidden.busy)
    };
    if busy || minimized == together {
        return;
    }
    let (app, id) = (phone.app.clone(), phone.id.clone());
    if together {
        tauri::async_runtime::spawn(async move { restore(&app, Some(&id)) });
    } else if state.grouped() {
        tauri::async_runtime::spawn(async move { minimize(&app) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: Area = Area { x: 0, y: 0, w: 1920, h: 1032, r: 0 };

    #[test]
    fn en_fila_y_sin_pisarse() {
        for (count, work) in [(1, WORK), (2, WORK), (3, WORK), (5, WORK), (9, WORK), (3, Area { x: 1920, y: -400, w: 1080, h: 1872, r: 0 })] {
            let sizes = vec![(434.0, 906.0); count];
            let (f, centers) = rows(&sizes, work, 1.0);
            assert!(f > 0.25 && f <= 1.0, "{count}: {f}");
            let (w, h) = (434.0 * f, 906.0 * f);
            for (i, &(x, y)) in centers.iter().enumerate() {
                let (x, y) = (x as f64, y as f64);
                assert!(x - w / 2.0 >= work.x as f64 && x + w / 2.0 <= (work.x + work.w) as f64, "{count}: cabe a lo ancho");
                assert!(y - h / 2.0 - 54.0 >= work.y as f64 - 1.0 && y + h / 2.0 <= (work.y + work.h) as f64, "{count}: cabe a lo alto");
                for &(ox, oy) in &centers[..i] {
                    assert!((x - ox as f64).abs() > w || (y - oy as f64).abs() > h, "{count}: no se pisan");
                }
            }
        }
        assert_eq!(rows(&[(300.0, 600.0); 2], WORK, 1.0).0, 1.0, "si caben, no cambian de tamaño");
        assert!(rows(&vec![(434.0, 906.0); 9], WORK, 1.0).1.iter().map(|c| c.1).collect::<HashSet<_>>().len() > 1, "muchos van en varias filas");
    }
}
