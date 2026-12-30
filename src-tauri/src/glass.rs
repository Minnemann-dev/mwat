//! Cristal real: Windows desenfoca en vivo lo que hay detrás de la ventana, dentro de las zonas
//! que se le indican y `tone.rs` lo adapta al tema. La interfaz, transparente, dibuja encima el tinte
//! y el contenido.
//!
//! Los objetos de composición pertenecen al hilo que los crea: todo se llama en el principal.
use crate::{shape::Area, tone};
use serde::Deserialize;
use std::{
    cell::RefCell,
    collections::HashMap,
    sync::atomic::{AtomicBool, Ordering::SeqCst},
};
use windows::{
    core::{h, Interface, Result, BOOL},
    Foundation::{TimeSpan, TypedEventHandler},
    System::DispatcherQueueController,
    Win32::{
        Foundation::HWND,
        Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH},
        System::WinRT::{
            Composition::ICompositorDesktopInterop, CreateDispatcherQueueController,
            DispatcherQueueOptions, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
        },
    },
    UI::{
        Composition::{CompositionBrush, CompositionEffectFactory, Compositor, ContainerVisual, Desktop::DesktopWindowTarget, SpriteVisual},
        ViewManagement::UISettings,
    },
};
use windows_numerics::{Vector2, Vector3};

/// Zona de cristal. El nombre permite moverla o cambiarla de tamaño sin que parpadee.
#[derive(Deserialize, Clone)]
pub struct Zone {
    id: String,
    area: Area,
}

struct Pane {
    zone: Zone,
    visual: SpriteVisual,
    leaving: bool,
}

struct Host {
    root: ContainerVisual,
    panes: Vec<Pane>,
    /// Tema para el que se adapta.
    dark: bool,
    _target: DesktopWindowTarget,
}

struct Scene {
    compositor: Compositor,
    /// Material para el tema claro y para el oscuro.
    material: [CompositionEffectFactory; 2],
    hosts: HashMap<isize, Host>,
    /// Windows.UI.Composition exige una cola de despacho viva en el hilo.
    _queue: DispatcherQueueController,
}

/// Este equipo no puede con el material: mejor opaco que ilegible.
static BROKEN: AtomicBool = AtomicBool::new(false);

thread_local! {
    static SCENE: RefCell<Option<Scene>> = const { RefCell::new(None) };
    static SETTINGS: RefCell<Option<UISettings>> = const { RefCell::new(None) };
}

/// Si conviene usar cristal: Windows permite desactivar los efectos de transparencia.
/// `MWAT_SOLID` fuerza la versión opaca para probarla sin tocar los ajustes.
pub fn enabled() -> bool {
    !BROKEN.load(SeqCst)
        && std::env::var_os("MWAT_SOLID").is_none()
        && UISettings::new().and_then(|s| s.AdvancedEffectsEnabled()).unwrap_or(false)
}

/// Avisa cuando el usuario activa o desactiva los efectos de transparencia.
pub fn on_change(notify: impl Fn() + Send + 'static) -> Result<()> {
    let settings = UISettings::new()?;
    settings.AdvancedEffectsEnabledChanged(&TypedEventHandler::new(move |_, _| {
        notify();
        Ok(())
    }))?;
    SETTINGS.set(Some(settings));
    Ok(())
}

impl Scene {
    fn new() -> Result<Self> {
        let queue = unsafe {
            CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_NONE,
            })?
        };
        let compositor = Compositor::new()?;
        let material = [tone::factory(&compositor, false)?, tone::factory(&compositor, true)?];
        Ok(Self { compositor, material, hosts: HashMap::new(), _queue: queue })
    }

    fn brush(&self, dark: bool) -> Result<CompositionBrush> {
        tone::brush(&self.material[usize::from(dark)], &self.compositor.CreateHostBackdropBrush()?.cast()?)
    }

    /// Prepara la ventana y, si cambió el tema, el cristal que ya tenga.
    fn host(&mut self, hwnd: HWND, dark: bool) -> Result<()> {
        let key = hwnd.0 as isize;
        if let Some(host) = self.hosts.get(&key) {
            if host.dark != dark {
                for visual in host.root.Children()? {
                    visual.cast::<SpriteVisual>()?.SetBrush(&self.brush(dark)?)?;
                }
                self.hosts.get_mut(&key).unwrap().dark = dark;
            }
            return Ok(());
        }
        let on = BOOL(1);
        unsafe {
            DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, (&raw const on).cast(), size_of::<BOOL>() as u32)?;
        }
        let interop: ICompositorDesktopInterop = self.compositor.cast()?;
        // `false`: el cristal queda detrás de las ventanas hijas, es decir, de la interfaz.
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false)? };
        let root = self.compositor.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        target.SetRoot(&root)?;
        self.hosts.insert(key, Host { root, panes: vec![], dark, _target: target });
        Ok(())
    }

    fn fade(&self, visual: &SpriteVisual, to: f32, ms: u32) -> Result<()> {
        let fade = self.compositor.CreateScalarKeyFrameAnimation()?;
        fade.InsertKeyFrameWithEasingFunction(1.0, to, &self.compositor.CreateLinearEasingFunction()?)?;
        fade.SetDuration(TimeSpan { Duration: i64::from(ms.max(1)) * 10_000 })?;
        visual.StartAnimation(h!("Opacity"), &fade)
    }

    fn shape(&self, pane: &SpriteVisual, a: Area) -> Result<()> {
        let (w, h, corner) = (a.w as f32, a.h as f32, Vector2 { X: a.r as f32, Y: a.r as f32 });
        pane.SetOffset(Vector3 { X: a.x as f32, Y: a.y as f32, Z: 0.0 })?;
        pane.SetSize(Vector2 { X: w, Y: h })?;
        pane.SetClip(&self.compositor.CreateRectangleClipWithSidesAndRadius(
            0.0, 0.0, w, h, corner, corner, corner, corner,
        )?)
    }

    fn set(&mut self, hwnd: HWND, zones: &[Zone], dark: bool, ms: u32) -> Result<()> {
        self.host(hwnd, dark)?;
        let key = hwnd.0 as isize;
        let mut panes = std::mem::take(&mut self.hosts.get_mut(&key).unwrap().panes);
        let children = self.hosts[&key].root.Children()?;
        panes.retain(|p| zones.iter().any(|z| z.id == p.zone.id) || children.Remove(&p.visual).is_err());
        for zone in zones {
            let Some(pane) = panes.iter_mut().find(|p| p.zone.id == zone.id) else {
                let visual = self.compositor.CreateSpriteVisual()?;
                visual.SetBrush(&self.brush(dark)?)?;
                self.shape(&visual, zone.area)?;
                if ms > 0 {
                    visual.SetOpacity(0.0)?;
                    self.fade(&visual, 1.0, ms)?;
                }
                children.InsertAtTop(&visual)?;
                panes.push(Pane { zone: zone.clone(), visual, leaving: false });
                continue;
            };
            if pane.zone.area != zone.area {
                pane.zone.area = zone.area;
                self.shape(&pane.visual, zone.area)?;
            }
            if pane.leaving {
                pane.leaving = false;
                self.fade(&pane.visual, 1.0, ms)?;
            }
        }
        self.hosts.get_mut(&key).unwrap().panes = panes;
        Ok(())
    }

    fn leave(&mut self, hwnd: HWND, keep: &[String], ms: u32) -> Result<()> {
        let Some(mut host) = self.hosts.remove(&(hwnd.0 as isize)) else {
            return Ok(());
        };
        let result = host.panes.iter_mut().filter(|p| !keep.contains(&p.zone.id)).try_for_each(|p| {
            p.leaving = true;
            self.fade(&p.visual, 0.0, ms)
        });
        self.hosts.insert(hwnd.0 as isize, host);
        result
    }

    fn fill(&mut self, hwnd: HWND, dark: bool) -> Result<()> {
        let known = self.hosts.contains_key(&(hwnd.0 as isize));
        self.host(hwnd, dark)?;
        if known {
            return Ok(());
        }
        let visual = self.compositor.CreateSpriteVisual()?;
        visual.SetBrush(&self.brush(dark)?)?;
        visual.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        self.hosts[&(hwnd.0 as isize)].root.Children()?.InsertAtTop(&visual)
    }
}

fn scene<T: Default>(use_it: impl FnOnce(&mut Scene) -> Result<T>) -> T {
    SCENE.with_borrow_mut(|scene| {
        let ready = match scene {
            Some(s) => Ok(s),
            None => Scene::new().inspect_err(|_| BROKEN.store(true, SeqCst)).map(|s| scene.insert(s)),
        };
        ready.and_then(use_it).unwrap_or_else(|e| {
            eprintln!("cristal: {e}");
            T::default()
        })
    })
}

/// Pone cristal exactamente en `zones`. Lo nuevo aparece en `ms` milisegundos. Devuelve `true` si acaba
/// de descubrirse que este equipo no puede con él.
pub fn set(hwnd: HWND, zones: &[Zone], dark: bool, ms: u32) -> bool {
    let known = BROKEN.load(SeqCst);
    scene(|s| s.set(hwnd, zones, dark, ms));
    !known && BROKEN.load(SeqCst)
}

/// Desvanece todo menos `keep`; después hay que llamar a `set`.
pub fn leave(hwnd: HWND, keep: &[String], ms: u32) {
    scene(|s| s.leave(hwnd, keep, ms));
}

/// Cristal en toda la ventana, también al cambiarla de tamaño o de tema.
pub fn fill(hwnd: HWND, dark: bool) {
    scene(|s| s.fill(hwnd, dark));
}

pub fn forget(hwnd: HWND) {
    scene(|s| {
        s.hosts.remove(&(hwnd.0 as isize));
        Ok(())
    });
}
