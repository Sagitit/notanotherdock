//! A `Vector3` in the wrapper Windows' own spring animations take their end value in. (The
//! `windows` crate only wraps plain numbers and strings.)

use windows::Foundation::Numerics::Vector3;
use windows::Foundation::{DateTime, IPropertyValue, IPropertyValue_Impl, IReference, IReference_Impl, Point, PropertyType, Rect, Size, TimeSpan};
use windows::Win32::Foundation::E_NOTIMPL;
use windows::core::*;

#[implement(IReference<Vector3>, IPropertyValue)]
struct Boxed(Vector3);

pub fn vector3(v: Vector3) -> IReference<Vector3> {
    Boxed(v).into()
}

impl IReference_Impl<Vector3> for Boxed_Impl {
    fn Value(&self) -> Result<Vector3> {
        Ok(self.0)
    }
}

macro_rules! none {
    ($($name:ident: $t:ty),*; $($array:ident: $of:ty),*) => {
        $(fn $name(&self) -> Result<$t> { Err(E_NOTIMPL.into()) })*
        $(fn $array(&self, _: &mut Array<$of>) -> Result<()> { Err(E_NOTIMPL.into()) })*
    };
}

impl IPropertyValue_Impl for Boxed_Impl {
    fn Type(&self) -> Result<PropertyType> {
        Ok(PropertyType::OtherType)
    }
    fn IsNumericScalar(&self) -> Result<bool> {
        Ok(false)
    }
    none!(GetUInt8: u8, GetInt16: i16, GetUInt16: u16, GetInt32: i32, GetUInt32: u32, GetInt64: i64, GetUInt64: u64, GetSingle: f32, GetDouble: f64,
        GetChar16: u16, GetBoolean: bool, GetString: HSTRING, GetGuid: GUID, GetDateTime: DateTime, GetTimeSpan: TimeSpan, GetPoint: Point, GetSize: Size, GetRect: Rect;
        GetUInt8Array: u8, GetInt16Array: i16, GetUInt16Array: u16, GetInt32Array: i32, GetUInt32Array: u32, GetInt64Array: i64, GetUInt64Array: u64,
        GetSingleArray: f32, GetDoubleArray: f64, GetChar16Array: u16, GetBooleanArray: bool, GetStringArray: HSTRING, GetInspectableArray: IInspectable,
        GetGuidArray: GUID, GetDateTimeArray: DateTime, GetTimeSpanArray: TimeSpan, GetPointArray: Point, GetSizeArray: Size, GetRectArray: Rect);
}

#[test]
fn it_gives_back_what_it_holds() {
    let v = vector3(Vector3 { X: 1.0, Y: -2.0, Z: 0.5 });
    assert_eq!(v.Value().unwrap(), Vector3 { X: 1.0, Y: -2.0, Z: 0.5 });
    assert!(v.cast::<IPropertyValue>().is_ok());
}
