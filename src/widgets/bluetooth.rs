//! The connected Bluetooth devices and the battery levels Windows knows for them, so the Batteries
//! widget has something to show without BatteryHub. Only read what Windows already holds: nothing
//! here talks to a device.

use super::battery::Kind;
use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Properties::{DEVPROPKEY, DEVPROPTYPE};
use windows::core::*;

/// A connected device.
pub struct Found {
    pub address: u64,
    pub name: String,
    pub kind: Kind,
    /// None: it shares no battery level with Windows.
    pub percent: Option<u32>,
}

/// The battery level Windows keeps on a Bluetooth device's nodes (the one its Settings show).
const BATTERY: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5), pid: 2 };

/// Every level Windows holds, with the id (upper case) of the node holding it.
pub(crate) fn levels() -> Vec<(String, u32)> {
    let mut out = Vec::new();
    for bus in [w!("BTHENUM"), w!("BTHLE"), w!("BTHLEDEVICE"), w!("BTHHFENUM")] {
        unsafe {
            let Ok(set) = SetupDiGetClassDevsW(None, bus, None, DIGCF_PRESENT | DIGCF_ALLCLASSES) else { continue };
            let mut data = SP_DEVINFO_DATA { cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
            let mut i = 0;
            while SetupDiEnumDeviceInfo(set, i, &mut data).is_ok() {
                i += 1;
                let mut kind = DEVPROPTYPE::default();
                let mut value = [0u8; 1];
                if SetupDiGetDevicePropertyW(set, &data, &BATTERY, &mut kind, Some(&mut value), None, 0).is_err() {
                    continue;
                }
                let mut id = [0u16; 512];
                if SetupDiGetDeviceInstanceIdW(set, &data, Some(&mut id), None).is_ok() {
                    let end = id.iter().position(|&c| c == 0).unwrap_or(id.len());
                    out.push((String::from_utf16_lossy(&id[..end]).to_uppercase(), u32::from(value[0]).min(100)));
                }
            }
            let _ = SetupDiDestroyDeviceInfoList(set);
        }
    }
    out
}

/// The level of the device at `address`: its nodes' ids carry it.
pub(crate) fn level(levels: &[(String, u32)], address: u64) -> Option<u32> {
    let hex = format!("{address:012X}");
    levels.iter().find(|(id, _)| id.contains(&hex)).map(|l| l.1)
}

/// A classic device's kind from its class. None: a computer, phone or the like, listed only when
/// it has a level.
fn classic_kind(class: u32, name: &str) -> Option<Kind> {
    let (major, minor) = ((class >> 8) & 0x1f, (class >> 2) & 0x3f);
    match major {
        1..=3 => None,
        4 => Some(Kind::Headset),
        5 if matches!(minor & 0xf, 1 | 2) => Some(Kind::Controller),
        5 if minor >> 4 == 1 => Some(Kind::Keyboard),
        5 if minor >> 4 >= 2 => Some(Kind::Mouse),
        _ => Some(super::battery::kind(name)),
    }
}

/// A low-energy device's kind from its appearance (category 15 is input devices).
fn le_kind(appearance: u16, name: &str) -> Kind {
    match (appearance >> 6, appearance & 0x3f) {
        (15, 1) => Kind::Keyboard,
        (15, 2) => Kind::Mouse,
        (15, 3 | 4) => Kind::Controller,
        _ => super::battery::kind(name),
    }
}

fn classic(levels: &[(String, u32)], out: &mut Vec<Found>) -> Result<()> {
    let selector = BluetoothDevice::GetDeviceSelectorFromConnectionStatus(BluetoothConnectionStatus::Connected)?;
    for info in DeviceInformation::FindAllAsyncAqsFilter(&selector)?.get()? {
        let Ok(d) = BluetoothDevice::FromIdAsync(&info.Id()?).and_then(|a| a.get()) else { continue };
        let (name, address) = (d.Name()?.to_string(), d.BluetoothAddress()?);
        let percent = level(levels, address);
        let kind = classic_kind(d.ClassOfDevice()?.RawValue()?, &name).or_else(|| percent.map(|_| super::battery::kind(&name)));
        if let Some(kind) = kind {
            out.push(Found { address, name, kind, percent });
        }
    }
    Ok(())
}

fn low_energy(levels: &[(String, u32)], out: &mut Vec<Found>) -> Result<()> {
    let selector = BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(BluetoothConnectionStatus::Connected)?;
    for info in DeviceInformation::FindAllAsyncAqsFilter(&selector)?.get()? {
        let Ok(d) = BluetoothLEDevice::FromIdAsync(&info.Id()?).and_then(|a| a.get()) else { continue };
        let (name, address) = (d.Name()?.to_string(), d.BluetoothAddress()?);
        // (One that does both kinds of Bluetooth is listed once.)
        if out.iter().any(|f| f.address == address || f.name == name) {
            continue;
        }
        let kind = le_kind(d.Appearance().and_then(|a| a.RawValue()).unwrap_or(0), &name);
        out.push(Found { address, name, kind, percent: level(levels, address) });
    }
    Ok(())
}

/// The devices connected now. (A PC without Bluetooth has none.)
pub fn connected() -> Vec<Found> {
    let levels = levels();
    let mut out = Vec::new();
    let _ = classic(&levels, &mut out);
    let _ = low_energy(&levels, &mut out);
    out.retain(|f| !f.name.trim().is_empty());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_is_found_by_the_address_in_its_node() {
        let levels = [("BTHLE\\DEV_D0C1B2A39485\\7&1".to_string(), 80)];
        assert_eq!(level(&levels, 0xD0C1_B2A3_9485), Some(80));
        assert_eq!(level(&levels, 0x1122_3344_5566), None);
    }

    #[test]
    fn what_a_device_is_comes_from_its_class_or_appearance() {
        assert_eq!(classic_kind(0x240404, "x"), Some(Kind::Headset));
        assert_eq!(classic_kind(0x002580, "x"), Some(Kind::Mouse));
        assert_eq!(classic_kind(0x002540, "x"), Some(Kind::Keyboard));
        assert_eq!(classic_kind(0x002508, "x"), Some(Kind::Controller));
        assert_eq!(classic_kind(0x5A020C, "My phone"), None);
        assert_eq!(le_kind(962, "x"), Kind::Mouse);
        assert_eq!(le_kind(961, "x"), Kind::Keyboard);
    }
}
