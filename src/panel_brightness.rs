//! Built-in panel fallback for monitors that don't implement DDC/CI.
//! Only used on Quick Settings worker threads, never on the window thread.
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::{Com::*, Rpc::*, Wmi::*};
use windows::core::*;

fn monitor_key(h: isize) -> Option<String> {
    unsafe {
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if !GetMonitorInfoW(HMONITOR(h as _), &mut mi.monitorInfo).as_bool() { return None; }
        let mut dev = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        if !EnumDisplayDevicesW(PCWSTR(mi.szDevice.as_ptr()), 0, &mut dev, 1).as_bool() { return None; }
        let raw = PCWSTR(dev.DeviceID.as_ptr()).to_string().ok()?;
        let path = raw.strip_prefix(r"\\?\")?.split("#{").next()?.replace('#', "\\");
        Some(path.to_ascii_uppercase())
    }
}

fn matches_monitor(key: &str, instance: &str) -> bool {
    let name = instance.to_ascii_uppercase();
    name == key || name.strip_prefix(key).and_then(|v| v.strip_prefix('_'))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
}

fn get(obj: &IWbemClassObject, name: PCWSTR) -> Option<VARIANT> {
    let mut v = VARIANT::default();
    unsafe { obj.Get(name, 0, &mut v, None, None).ok()?; }
    Some(v)
}

/// The call itself succeeded; this is what the display's driver gave back. Most give nothing
/// (the method returns no value there), which is not a failure.
fn accepted(return_value: Option<i32>) -> bool {
    return_value.is_none_or(|code| code == 0)
}

pub fn access(h: isize, set: Option<f32>) -> Option<f32> {
    let key = monitor_key(h);
    let single = unsafe { windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
        windows::Win32::UI::WindowsAndMessaging::SM_CMONITORS) == 1 };
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
        let blank = BSTR::new();
        let svc = locator.ConnectServer(&BSTR::from(r"ROOT\WMI"), &blank, &blank, &blank, 0, &blank, None).ok()?;
        CoSetProxyBlanket(&svc, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, None, RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE).ok()?;
        let class = if set.is_some() { "WmiMonitorBrightnessMethods" } else { "WmiMonitorBrightness" };
        let query = BSTR::from(format!("SELECT * FROM {class} WHERE Active = TRUE"));
        let rows = svc.ExecQuery(&BSTR::from("WQL"), &query, WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None).ok()?;
        let mut selected = None;
        for _ in 0..16 {
            let mut out = [None];
            let mut count = 0;
            let hr = rows.Next(1500, &mut out, &mut count);
            if hr.is_err() || hr.0 == WBEM_S_TIMEDOUT.0 { return None; }
            if count == 0 { break; }
            let row = out[0].take()?;
            let instance = get(&row, w!("InstanceName"))?.to_string();
            if !single && !key.as_deref().is_some_and(|k| matches_monitor(k, &instance)) { continue; }
            if selected.is_some() { return None; }
            selected = Some(row);
        }
        let obj = selected?;
        if let Some(value) = set {
            let path = BSTR::from(get(&obj, w!("__RELPATH"))?.to_string());
            let mut def = None;
            svc.GetObject(&BSTR::from(class), WBEM_FLAG_RETURN_WBEM_COMPLETE, None, Some(&mut def), None).ok()?;
            let mut signature = None;
            def?.GetMethod(w!("WmiSetBrightness"), 0, &mut signature, std::ptr::null_mut()).ok()?;
            let params = signature?.SpawnInstance(0).ok()?;
            params.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0).ok()?;
            let level = (value.clamp(0., 1.) * 100.).round() as u8;
            params.Put(w!("Brightness"), 0, &VARIANT::from(level), 0).ok()?;
            let mut result = None;
            svc.ExecMethod(&path, &BSTR::from("WmiSetBrightness"), WBEM_FLAG_RETURN_WBEM_COMPLETE, None,
                &params, Some(&mut result), None).ok()?;
            let code = result.and_then(|r| get(&r, w!("ReturnValue"))).and_then(|v| i32::try_from(&v).ok());
            accepted(code).then_some(value)
        } else {
            let level = i32::try_from(&get(&obj, w!("CurrentBrightness"))?).ok()?;
            (0..=100).contains(&level).then_some(level as f32 / 100.)
        }
    }
}

#[test]
fn brightness_matches_the_exact_display() {
    assert!(matches_monitor(r"DISPLAY\BOE\ABC", r"display\boe\abc_0"));
    assert!(!matches_monitor(r"DISPLAY\BOE\ABC", r"DISPLAY\BOE\ABCD_0"));
    assert!(!matches_monitor(r"DISPLAY\BOE\ABC", r"DISPLAY\BOE\ABC_"));
}

#[test]
fn a_driver_without_a_return_value_has_not_failed() {
    assert!(accepted(None));
    assert!(accepted(Some(0)));
    assert!(!accepted(Some(5)));
}
