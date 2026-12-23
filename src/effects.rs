//! A graphics effect the compositor can run: Direct2D's alpha mask, which keeps a picture only
//! where (and as much as) a mask picture is opaque. The glass uses it to cut its blur to a
//! smooth rounded shape: Windows' own clips draw rounded corners jagged, and its mask brush
//! won't take the blur as its picture, but an effect will.

use std::sync::Mutex;
use windows::Foundation::IPropertyValue;
use windows::Graphics::Effects::{IGraphicsEffect, IGraphicsEffect_Impl, IGraphicsEffectSource, IGraphicsEffectSource_Impl};
use windows::UI::Composition::{CompositionBrush, CompositionEffectBrush, CompositionEffectFactory, CompositionEffectSourceParameter, Compositor};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLORMATRIX_ALPHA_MODE_PREMULTIPLIED, D2D1_COMPOSITE_MODE_PLUS};
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::System::WinRT::Graphics::Direct2D::{GRAPHICS_EFFECT_PROPERTY_MAPPING, IGraphicsEffectD2D1Interop, IGraphicsEffectD2D1Interop_Impl};
use windows::core::*;

/// Direct2D's alpha mask effect (CLSID_D2D1AlphaMask).
const ALPHA_MASK: GUID = GUID::from_u128(0xc80ecff0_3fd5_4f05_8328_c5d1724b4f0a);

#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct AlphaMask {
    name: Mutex<HSTRING>,
    sources: [IGraphicsEffectSource; 2],
}

impl IGraphicsEffect_Impl for AlphaMask_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(self.name.lock().map(|n| n.clone()).unwrap_or_default())
    }
    fn SetName(&self, name: &HSTRING) -> Result<()> {
        if let Ok(mut n) = self.name.lock() {
            *n = name.clone();
        }
        Ok(())
    }
}

impl IGraphicsEffectSource_Impl for AlphaMask_Impl {}

impl IGraphicsEffectD2D1Interop_Impl for AlphaMask_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(ALPHA_MASK)
    }
    fn GetNamedPropertyMapping(&self, _name: &PCWSTR, _index: *mut u32, _mapping: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING) -> Result<()> {
        Err(E_INVALIDARG.into())
    }
    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(0)
    }
    fn GetProperty(&self, _index: u32) -> Result<IPropertyValue> {
        Err(E_INVALIDARG.into())
    }
    fn GetSource(&self, index: u32) -> Result<IGraphicsEffectSource> {
        self.sources.get(index as usize).cloned().ok_or_else(|| E_INVALIDARG.into())
    }
    fn GetSourceCount(&self) -> Result<u32> {
        Ok(2)
    }
}

/// A brush showing `picture` only where `mask` is opaque, with soft (anti-aliased) edges.
pub fn masked(c: &Compositor, picture: &CompositionBrush, mask: &CompositionBrush) -> Result<CompositionEffectBrush> {
    let source = |name: &str| -> Result<IGraphicsEffectSource> { CompositionEffectSourceParameter::Create(&HSTRING::from(name))?.cast() };
    let effect: IGraphicsEffect = AlphaMask { name: Mutex::new(HSTRING::from("mask")), sources: [source("picture")?, source("mask")?] }.into();
    let brush = c.CreateEffectFactory(&effect)?.CreateBrush()?;
    brush.SetSourceParameter(&HSTRING::from("picture"), picture)?;
    brush.SetSourceParameter(&HSTRING::from("mask"), mask)?;
    Ok(brush)
}

/// Direct2D's saturation effect (CLSID_D2D1Saturation): property 0 is the saturation.
const SATURATION: GUID = GUID::from_u128(0x5cb2d9cf_327d_459f_a0ce_40c0b2086bf7);

/// One Direct2D effect with one source and float properties (by index).
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Simple {
    name: Mutex<HSTRING>,
    id: GUID,
    source: IGraphicsEffectSource,
    props: Vec<f32>,
}

impl IGraphicsEffect_Impl for Simple_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(self.name.lock().map(|n| n.clone()).unwrap_or_default())
    }
    fn SetName(&self, name: &HSTRING) -> Result<()> {
        if let Ok(mut n) = self.name.lock() {
            *n = name.clone();
        }
        Ok(())
    }
}

impl IGraphicsEffectSource_Impl for Simple_Impl {}

impl IGraphicsEffectD2D1Interop_Impl for Simple_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(self.id)
    }
    fn GetNamedPropertyMapping(&self, _name: &PCWSTR, _index: *mut u32, _mapping: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING) -> Result<()> {
        Err(E_INVALIDARG.into())
    }
    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(self.props.len() as u32)
    }
    fn GetProperty(&self, index: u32) -> Result<IPropertyValue> {
        let v = *self.props.get(index as usize).ok_or_else(|| Error::from(E_INVALIDARG))?;
        windows::Foundation::PropertyValue::CreateSingle(v)?.cast()
    }
    fn GetSource(&self, index: u32) -> Result<IGraphicsEffectSource> {
        if index == 0 { Ok(self.source.clone()) } else { Err(E_INVALIDARG.into()) }
    }
    fn GetSourceCount(&self) -> Result<u32> {
        Ok(1)
    }
}

/// Like `masked`, but the picture's colours are made more vivid first (`saturation` 1 = as is):
/// liquid glass lets what's behind it glow through.
pub fn vivid_masked(c: &Compositor, picture: &CompositionBrush, mask: &CompositionBrush, saturation: f32) -> Result<CompositionEffectBrush> {
    let source = |name: &str| -> Result<IGraphicsEffectSource> { CompositionEffectSourceParameter::Create(&HSTRING::from(name))?.cast() };
    let vivid: IGraphicsEffect = Simple { name: Mutex::new(HSTRING::from("vivid")), id: SATURATION, source: source("picture")?, props: vec![saturation] }.into();
    let effect: IGraphicsEffect = AlphaMask { name: Mutex::new(HSTRING::from("mask")), sources: [vivid.cast()?, source("mask")?] }.into();
    let brush = c.CreateEffectFactory(&effect)?.CreateBrush()?;
    brush.SetSourceParameter(&HSTRING::from("picture"), picture)?;
    brush.SetSourceParameter(&HSTRING::from("mask"), mask)?;
    Ok(brush)
}

/// Direct2D's colour matrix effect (CLSID_D2D1ColorMatrix).
const COLOR_MATRIX: GUID = GUID::from_u128(0x921f03d6_641c_47df_852d_b4bb6153ae11);
/// Direct2D's composite effect (CLSID_D2D1Composite): property 0 is how pictures are put together.
const COMPOSITE: GUID = GUID::from_u128(0x48fc9f51_f6ac_48f1_8b58_3b28ac46f76d);

/// A setting of an [`Effect`], in the type Windows expects for it.
enum Prop {
    Number(u32),
    Switch(bool),
    Floats(Vec<f32>),
}

/// One Direct2D effect with any number of sources and settings (by index).
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Effect {
    name: Mutex<HSTRING>,
    id: GUID,
    sources: Vec<IGraphicsEffectSource>,
    props: Vec<Prop>,
}

impl IGraphicsEffect_Impl for Effect_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(self.name.lock().map(|n| n.clone()).unwrap_or_default())
    }
    fn SetName(&self, name: &HSTRING) -> Result<()> {
        if let Ok(mut n) = self.name.lock() {
            *n = name.clone();
        }
        Ok(())
    }
}

impl IGraphicsEffectSource_Impl for Effect_Impl {}

impl IGraphicsEffectD2D1Interop_Impl for Effect_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(self.id)
    }
    fn GetNamedPropertyMapping(&self, _name: &PCWSTR, _index: *mut u32, _mapping: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING) -> Result<()> {
        Err(E_INVALIDARG.into())
    }
    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(self.props.len() as u32)
    }
    fn GetProperty(&self, index: u32) -> Result<IPropertyValue> {
        use windows::Foundation::PropertyValue;
        match self.props.get(index as usize).ok_or_else(|| Error::from(E_INVALIDARG))? {
            Prop::Number(v) => PropertyValue::CreateUInt32(*v)?.cast(),
            Prop::Switch(v) => PropertyValue::CreateBoolean(*v)?.cast(),
            Prop::Floats(v) => PropertyValue::CreateSingleArray(v)?.cast(),
        }
    }
    fn GetSource(&self, index: u32) -> Result<IGraphicsEffectSource> {
        self.sources.get(index as usize).cloned().ok_or_else(|| E_INVALIDARG.into())
    }
    fn GetSourceCount(&self) -> Result<u32> {
        Ok(self.sources.len() as u32)
    }
}

/// The red of the first picture, the green of the second and the blue of the third put
/// together, shown only where `mask` is opaque: glass bends each colour a little differently.
pub fn split_masked(c: &Compositor, colors: &[CompositionBrush; 3], mask: &CompositionBrush) -> Result<CompositionEffectBrush> {
    thread_local! {
        /// Windows builds the effect once; every piece of glass then shares it.
        static MADE: std::cell::RefCell<Option<(Compositor, CompositionEffectFactory)>> = const { std::cell::RefCell::new(None) };
    }
    const NAMES: [&str; 3] = ["red", "green", "blue"];
    let made = MADE.with(|m| m.borrow().as_ref().filter(|(of, _)| of == c).map(|(_, f)| f.clone()));
    let factory = match made {
        Some(f) => f,
        None => {
            let source = |name: &str| -> Result<IGraphicsEffectSource> { CompositionEffectSourceParameter::Create(&HSTRING::from(name))?.cast() };
            let mut only = Vec::new();
            for (i, name) in NAMES.into_iter().enumerate() {
                // Rows are what comes in (red, green, blue, opacity, always), columns what goes out.
                let mut m = vec![0.0; 20];
                m[i * 5] = 1.0;
                m[15] = 1.0;
                let one: IGraphicsEffect = Effect {
                    name: Mutex::new(HSTRING::from(format!("only {name}"))),
                    id: COLOR_MATRIX,
                    sources: vec![source(name)?],
                    props: vec![Prop::Floats(m), Prop::Number(D2D1_COLORMATRIX_ALPHA_MODE_PREMULTIPLIED.0 as u32), Prop::Switch(false)],
                }
                .into();
                only.push(one.cast()?);
            }
            let whole: IGraphicsEffect = Effect { name: Mutex::new(HSTRING::from("whole")), id: COMPOSITE, sources: only, props: vec![Prop::Number(D2D1_COMPOSITE_MODE_PLUS.0 as u32)] }.into();
            let effect: IGraphicsEffect = AlphaMask { name: Mutex::new(HSTRING::from("mask")), sources: [whole.cast()?, source("mask")?] }.into();
            let f = c.CreateEffectFactory(&effect)?;
            MADE.with(|m| *m.borrow_mut() = Some((c.clone(), f.clone())));
            f
        }
    };
    let brush = factory.CreateBrush()?;
    for (name, picture) in NAMES.into_iter().zip(colors) {
        brush.SetSourceParameter(&HSTRING::from(name), picture)?;
    }
    brush.SetSourceParameter(&HSTRING::from("mask"), mask)?;
    Ok(brush)
}

#[cfg(test)]
pub fn probe(c: &Compositor, _mask: &CompositionBrush) -> Vec<(String, Result<()>)> {
    let src = |n: &str| -> IGraphicsEffectSource { CompositionEffectSourceParameter::Create(&HSTRING::from(n)).unwrap().cast().unwrap() };
    let mut out = Vec::new();
    let mut go = |n: &str, id: GUID, k: usize, props: Vec<Prop>| {
        let e: IGraphicsEffect = Effect { name: Mutex::new(HSTRING::from("x")), id, sources: ["a", "b", "c"][..k].iter().map(|n| src(n)).collect(), props }.into();
        out.push((n.to_string(), c.CreateEffectFactory(&e).map(|_| ())));
    };
    let m = || { let mut m = vec![0.0; 20]; m[0] = 1.0; m[15] = 1.0; m };
    let id = || { let mut m = vec![0.0; 20]; for i in 0..4 { m[i * 5] = 1.0; } m };
    go("matrix my row 15", COLOR_MATRIX, 1, vec![Prop::Floats(m()), Prop::Number(1), Prop::Switch(false)]);
    go("matrix identity", COLOR_MATRIX, 1, vec![Prop::Floats(id()), Prop::Number(1), Prop::Switch(false)]);
    go("matrix straight", COLOR_MATRIX, 1, vec![Prop::Floats(id()), Prop::Number(2), Prop::Switch(false)]);
    go("matrix clamp", COLOR_MATRIX, 1, vec![Prop::Floats(id()), Prop::Number(1), Prop::Switch(true)]);
    for mode in [0, 9] { for k in [2, 3] { go(&format!("composite {mode} of {k}"), COMPOSITE, k, vec![Prop::Number(mode)]); } }
    go("arithmetic", GUID::from_u128(0xfc151437_049a_4784_a24a_f1c4daf20987), 2, vec![Prop::Floats(vec![0.0, 1.0, 1.0, 0.0]), Prop::Switch(false)]);
    out
}
