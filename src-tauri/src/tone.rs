//! Material del cristal. El texto no lleva sombras ni halos: es el cristal el que acerca el fondo a lo
//! que hace falta para leerlo. En oscuro baja las zonas claras y casi no toca las oscuras; en claro, al revés.
use windows::{
    core::{implement, Interface, Result, GUID, HSTRING, PCWSTR},
    Foundation::{IPropertyValue, PropertyValue},
    Graphics::Effects::{IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectSource_Impl, IGraphicsEffect_Impl},
    Win32::{
        Foundation::{E_INVALIDARG, E_NOTIMPL},
        Graphics::Direct2D::{
            CLSID_D2D1ArithmeticComposite, CLSID_D2D1Composite, CLSID_D2D1Flood, CLSID_D2D1Saturation,
            Common::D2D1_COMPOSITE_MODE_SOURCE_OVER,
        },
        System::WinRT::Graphics::Direct2D::{IGraphicsEffectD2D1Interop, IGraphicsEffectD2D1Interop_Impl, GRAPHICS_EFFECT_PROPERTY_MAPPING},
    },
    UI::Composition::{CompositionBrush, CompositionEffectFactory, CompositionEffectSourceParameter, Compositor},
};

/// Cuánto se nota el color de lo que hay detrás.
const SATURATION: f32 = 1.35;
/// `a·x² + b·x + c` sobre cada canal del fondo. Nunca invierte tonos. `test/look.html` usa las mismas cifras.
const DARK: [f32; 3] = [-0.43, 0.86, 0.0];
const LIGHT: [f32; 3] = [0.5, 0.0, 0.5];

/// Descripción de un efecto de Direct2D, que es lo que la composición de Windows sabe leer.
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Effect {
    id: GUID,
    values: Vec<IPropertyValue>,
    sources: Vec<IGraphicsEffectSource>,
}

impl IGraphicsEffectSource_Impl for Effect_Impl {}

impl IGraphicsEffect_Impl for Effect_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(HSTRING::new())
    }

    fn SetName(&self, _: &HSTRING) -> Result<()> {
        Ok(())
    }
}

impl IGraphicsEffectD2D1Interop_Impl for Effect_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(self.id)
    }

    // Solo hace falta para animar propiedades.
    fn GetNamedPropertyMapping(&self, _: &PCWSTR, _: *mut u32, _: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(self.values.len() as u32)
    }

    fn GetProperty(&self, index: u32) -> Result<IPropertyValue> {
        self.values.get(index as usize).cloned().ok_or(E_INVALIDARG.into())
    }

    fn GetSource(&self, index: u32) -> Result<IGraphicsEffectSource> {
        self.sources.get(index as usize).cloned().ok_or(E_INVALIDARG.into())
    }

    fn GetSourceCount(&self) -> Result<u32> {
        Ok(self.sources.len() as u32)
    }
}

/// Fábrica del material para un tema.
pub fn factory(compositor: &Compositor, dark: bool) -> Result<CompositionEffectFactory> {
    // Una rama por entrada: Windows no admite que dos efectos compartan el mismo nodo.
    let vivid = || -> Result<IGraphicsEffectSource> {
        Ok(Effect {
            id: CLSID_D2D1Saturation,
            values: vec![PropertyValue::CreateSingle(SATURATION)?.cast()?],
            sources: vec![CompositionEffectSourceParameter::Create(&"fondo".into())?.cast()?],
        }
        .into())
    };
    let [a, b, c] = if dark { DARK } else { LIGHT };
    let curve: IGraphicsEffectSource = Effect {
        id: CLSID_D2D1ArithmeticComposite,
        // `a·x·x + b·x + 0·x + c`, con la misma imagen en las dos entradas, y sin salirse de 0 a 1.
        values: vec![PropertyValue::CreateSingleArray(&[a, b, 0.0, c])?.cast()?, PropertyValue::CreateBoolean(true)?.cast()?],
        sources: vec![vivid()?, vivid()?],
    }
    .into();
    // La curva también adelgaza el canal alfa: sin esta base se vería, además, el fondo sin adaptar.
    let black: IGraphicsEffectSource = Effect {
        id: CLSID_D2D1Flood,
        values: vec![PropertyValue::CreateSingleArray(&[0.0, 0.0, 0.0, 1.0])?.cast()?],
        sources: vec![],
    }
    .into();
    let whole: IGraphicsEffect = Effect {
        id: CLSID_D2D1Composite,
        values: vec![PropertyValue::CreateUInt32(D2D1_COMPOSITE_MODE_SOURCE_OVER.0 as u32)?.cast()?],
        sources: vec![black, curve],
    }
    .into();
    compositor.CreateEffectFactory(&whole)
}

/// Pincel que pinta `backdrop` ya adaptado.
pub fn brush(factory: &CompositionEffectFactory, backdrop: &CompositionBrush) -> Result<CompositionBrush> {
    let brush = factory.CreateBrush()?;
    brush.SetSourceParameter(&"fondo".into(), backdrop)?;
    brush.cast()
}
