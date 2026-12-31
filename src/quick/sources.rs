//! What the submenus list, and what choosing something in them does. Everything is read on a
//! helper thread when a submenu opens (and after a choice), never while drawing.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Security::Authorization::AppCapabilityAccess::{AppCapability, AppCapabilityAccessStatus};
use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Devices::WiFi::{WiFiAccessStatus, WiFiAdapter, WiFiAvailableNetwork, WiFiConnectionStatus, WiFiReconnectionKind};
use windows::Networking::Connectivity::{NetworkAuthenticationType, NetworkInformation};
use windows::Security::Credentials::PasswordCredential;
use windows::Win32::Devices::Display::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::*;
use windows::Win32::System::Com::*;
use windows::core::*;

use crate::audio::Device;

/// A Wi-Fi network nearby.
#[derive(Clone, Debug, PartialEq)]
pub struct Net {
    pub name: String,
    pub bars: u8,
    pub locked: bool,
    /// Windows has it saved.
    pub known: bool,
    pub connected: bool,
}

/// A paired Bluetooth device.
#[derive(Clone, Debug, PartialEq)]
pub struct Paired {
    pub address: u64,
    pub name: String,
    pub connected: bool,
    pub percent: Option<u32>,
    /// A speaker or headset: the only kind an app can connect and disconnect.
    pub audio: bool,
}

/// A program making sound, and how loud it's set.
#[derive(Clone, Debug, PartialEq)]
pub struct AppVolume {
    pub pid: u32,
    pub name: String,
    pub level: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Lists {
    /// None: not looked yet.
    pub nets: Option<Vec<Net>>,
    /// Windows won't say which networks are near (location is off).
    pub nets_denied: bool,
    /// Windows would ask about location first: only a click on "Allow location" brings that up.
    pub nets_ask: bool,
    /// The network being joined, and the one whose password wasn't accepted or is needed.
    pub joining: Option<String>,
    pub refused: Option<String>,
    pub devices: Option<Vec<Paired>>,
    /// The device being connected or disconnected.
    pub changing: Option<u64>,
    pub speakers: Vec<Device>,
    pub speaker: Option<String>,
    pub mics: Vec<Device>,
    pub mic: Option<String>,
    pub apps: Vec<AppVolume>,
    /// How the screens are used: 0 this one only, 1 the same, 2 extended, 3 the other only.
    pub projection: Option<usize>,
}

static LISTS: Mutex<Option<Lists>> = Mutex::new(None);
static WIFI_BUSY: AtomicBool = AtomicBool::new(false);
static BLUETOOTH_BUSY: AtomicBool = AtomicBool::new(false);
/// Told when something has arrived.
static TELL: Mutex<Option<fn()>> = Mutex::new(None);

pub fn lists() -> Lists {
    LISTS.lock().ok().and_then(|l| l.clone()).unwrap_or_default()
}

pub fn listen(tell: fn()) {
    if let Ok(mut t) = TELL.lock() {
        *t = Some(tell);
    }
}

fn change(f: impl FnOnce(&mut Lists)) {
    if let Ok(mut l) = LISTS.lock() {
        f(l.get_or_insert_with(Lists::default));
    }
    if let Some(tell) = TELL.lock().ok().and_then(|t| *t) {
        tell();
    }
}

/// As `change`, for what's told along with the next change.
fn change_quietly(f: impl FnOnce(&mut Lists)) {
    if let Ok(mut l) = LISTS.lock() {
        f(l.get_or_insert_with(Lists::default));
    }
}

/// Runs `work` on a thread of its own, ready for Windows' calls.
fn apart(work: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        let ready = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        work();
        if ready {
            unsafe { CoUninitialize() };
        }
    });
}

/// Whether asking for the networks would put Windows' location question on the screen.
fn would_ask() -> bool {
    AppCapability::Create(&HSTRING::from("location")).and_then(|c| c.CheckAccess()).is_ok_and(|s| s == AppCapabilityAccessStatus::UserPromptRequired)
}

/// Brings up Windows' location question (the panel closes under it, as it was asked for).
pub fn ask_for_location() {
    apart(|| {
        let _ = WiFiAdapter::RequestAccessAsync().and_then(|a| a.get());
    });
}

fn adapter() -> Result<Option<WiFiAdapter>> {
    // (Opening the submenu never brings up a question by itself.)
    let ask = would_ask();
    change_quietly(|l| l.nets_ask = ask);
    if ask {
        return Err(Error::from_hresult(windows::Win32::Foundation::E_ACCESSDENIED));
    }
    if WiFiAdapter::RequestAccessAsync()?.get()? != WiFiAccessStatus::Allowed {
        return Err(Error::from_hresult(windows::Win32::Foundation::E_ACCESSDENIED));
    }
    Ok(WiFiAdapter::FindAllAdaptersAsync()?.get()?.into_iter().next())
}

/// The names of the networks Windows has saved.
fn saved() -> Vec<String> {
    let Ok(profiles) = NetworkInformation::GetConnectionProfiles() else { return Vec::new() };
    profiles.into_iter().filter(|p| p.IsWlanConnectionProfile().unwrap_or(false)).filter_map(|p| p.ProfileName().ok()).map(|n| n.to_string()).collect()
}

fn available(a: &WiFiAdapter) -> Result<Vec<WiFiAvailableNetwork>> {
    Ok(a.NetworkReport()?.AvailableNetworks()?.into_iter().collect())
}

/// One entry for each name (the strongest), the connected one first, then saved ones, then the
/// strongest.
fn tidy(mut nets: Vec<Net>) -> Vec<Net> {
    nets.retain(|n| !n.name.is_empty());
    nets.sort_by(|a, b| (b.connected, b.known, b.bars, &a.name).cmp(&(a.connected, a.known, a.bars, &b.name)));
    let mut seen = std::collections::HashSet::new();
    nets.retain(|n| seen.insert(n.name.clone()));
    nets
}

fn read_nets(a: &WiFiAdapter, connected: &str) -> Result<Vec<Net>> {
    let saved = saved();
    Ok(tidy(available(a)?.iter().filter_map(|n| {
        let name = n.Ssid().ok()?.to_string();
        let open = n.SecuritySettings().and_then(|s| s.NetworkAuthenticationType()).is_ok_and(|t| t == NetworkAuthenticationType::Open80211);
        Some(Net { bars: n.SignalBars().unwrap_or(0), locked: !open, known: saved.contains(&name), connected: name == connected, name })
    }).collect()))
}

/// Looks for Wi-Fi networks. `connected`: the one in use.
pub fn look_for_networks(connected: String) {
    if WIFI_BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    apart(move || {
        match adapter() {
            Ok(Some(a)) => {
                // What Windows already knows at once, then what a fresh look finds.
                for scan in [false, true] {
                    if scan {
                        let _ = a.ScanAsync().and_then(|s| s.get());
                    }
                    match read_nets(&a, &connected) {
                        Ok(nets) if scan || !nets.is_empty() => change(|l| (l.nets, l.nets_denied) = (Some(nets), false)),
                        Ok(_) => {}
                        Err(_) => change(|l| (l.nets, l.nets_denied) = (Some(Vec::new()), true)),
                    }
                }
            }
            Ok(None) => change(|l| (l.nets, l.nets_denied) = (Some(Vec::new()), false)),
            Err(_) => change(|l| (l.nets, l.nets_denied) = (Some(Vec::new()), true)),
        }
        WIFI_BUSY.store(false, Ordering::Release);
    });
}

/// Joins the network `name`, with its password if it was typed.
pub fn join(name: String, password: Option<String>) {
    change(|l| (l.joining, l.refused) = (Some(name.clone()), None));
    apart(move || {
        let joined = (|| -> Result<bool> {
            let Some(a) = adapter()? else { return Ok(false) };
            let Some(net) = available(&a)?.into_iter().find(|n| n.Ssid().is_ok_and(|s| s.to_string() == name)) else { return Ok(false) };
            let result = match &password {
                Some(p) => {
                    let key = PasswordCredential::new()?;
                    key.SetPassword(&HSTRING::from(p))?;
                    a.ConnectWithPasswordCredentialAsync(&net, WiFiReconnectionKind::Automatic, &key)?.get()?
                }
                None => a.ConnectAsync(&net, WiFiReconnectionKind::Automatic)?.get()?,
            };
            Ok(result.ConnectionStatus()? == WiFiConnectionStatus::Success)
        })()
        .unwrap_or(false);
        change(|l| {
            l.joining = None;
            if joined {
                if let Some(nets) = &mut l.nets {
                    for n in nets.iter_mut() {
                        n.connected = n.name == name;
                        n.known |= n.connected;
                    }
                }
            } else {
                l.refused = Some(name);
            }
        });
    });
}

fn paired() -> Result<Vec<Paired>> {
    let levels = crate::widgets::bluetooth::levels();
    let mut out: Vec<Paired> = Vec::new();
    for info in DeviceInformation::FindAllAsyncAqsFilter(&BluetoothDevice::GetDeviceSelectorFromPairingState(true)?)?.get()? {
        let Ok(d) = BluetoothDevice::FromIdAsync(&info.Id()?).and_then(|a| a.get()) else { continue };
        let address = d.BluetoothAddress()?;
        // (Major class 4: audio and video.)
        let audio = (d.ClassOfDevice()?.RawValue()? >> 8) & 0x1f == 4;
        out.push(Paired { address, name: d.Name()?.to_string(), connected: d.ConnectionStatus()? == BluetoothConnectionStatus::Connected, percent: crate::widgets::bluetooth::level(&levels, address), audio });
    }
    for info in DeviceInformation::FindAllAsyncAqsFilter(&BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)?)?.get()? {
        let Ok(d) = BluetoothLEDevice::FromIdAsync(&info.Id()?).and_then(|a| a.get()) else { continue };
        let address = d.BluetoothAddress()?;
        if out.iter().any(|p| p.address == address) {
            continue;
        }
        out.push(Paired { address, name: d.Name()?.to_string(), connected: d.ConnectionStatus()? == BluetoothConnectionStatus::Connected, percent: crate::widgets::bluetooth::level(&levels, address), audio: false });
    }
    out.retain(|p| !p.name.is_empty());
    out.sort_by(|a, b| (b.connected, &a.name).cmp(&(a.connected, &b.name)));
    Ok(out)
}

pub fn look_for_devices() {
    if BLUETOOTH_BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    apart(|| {
        let found = paired().unwrap_or_default();
        change(|l| l.devices = Some(found));
        BLUETOOTH_BUSY.store(false, Ordering::Release);
    });
}

/// Asks Windows' sound driver to connect (or drop) the headphones or speaker at `address`.
fn reach(address: u64, connect: bool) -> Result<()> {
    let wanted = format!("{address:012X}");
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let list = all.EnumAudioEndpoints(eAll, DEVICE_STATE(DEVICE_STATEMASK_ALL))?;
        let mut done: Vec<String> = Vec::new();
        for i in 0..list.GetCount()? {
            let _ = (|| -> Result<()> {
                let topology: IDeviceTopology = list.Item(i)?.Activate(CLSCTX_ALL, None)?;
                let id = topology.GetConnector(0)?.GetDeviceIdConnectedTo()?;
                let text = id.to_string().unwrap_or_default();
                let behind = all.GetDevice(PCWSTR(id.0));
                CoTaskMemFree(Some(id.0 as _));
                if !text.to_uppercase().contains(&wanted) || done.contains(&text) {
                    return Ok(());
                }
                done.push(text);
                let control: IKsControl = behind?.Activate(CLSCTX_ALL, None)?;
                let property = KSIDENTIFIER {
                    Anonymous: KSIDENTIFIER_0 {
                        Anonymous: KSIDENTIFIER_0_0 {
                            Set: KSPROPSETID_BtAudio,
                            Id: if connect { KSPROPERTY_ONESHOT_RECONNECT.0 } else { KSPROPERTY_ONESHOT_DISCONNECT.0 } as u32,
                            Flags: KSPROPERTY_TYPE_GET,
                        },
                    },
                };
                let mut returned = 0;
                control.KsProperty(&property, std::mem::size_of::<KSIDENTIFIER>() as u32, std::ptr::null_mut(), 0, &mut returned)
            })();
        }
    }
    Ok(())
}

pub fn connect(address: u64, connect: bool) {
    change(|l| l.changing = Some(address));
    apart(move || {
        let _ = reach(address, connect);
        // Windows takes a moment to say what came of it.
        for _ in 0..12 {
            std::thread::sleep(std::time::Duration::from_millis(500));
            let Ok(found) = paired() else { continue };
            let there = found.iter().any(|p| p.address == address && p.connected == connect);
            change(|l| l.devices = Some(found));
            if there {
                break;
            }
        }
        change(|l| l.changing = None);
    });
}

fn sessions() -> Result<Vec<(u32, ISimpleAudioVolume)>> {
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let manager: IAudioSessionManager2 = all.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
        let list = manager.GetSessionEnumerator()?;
        let mut out = Vec::new();
        for i in 0..list.GetCount()? {
            let Ok(session) = list.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            let Ok(pid) = session.GetProcessId() else { continue };
            // (0: Windows' own sounds.)
            if pid == 0 || session.GetState() == Ok(AudioSessionStateExpired) {
                continue;
            }
            if let Ok(volume) = session.cast::<ISimpleAudioVolume>() {
                out.push((pid, volume));
            }
        }
        Ok(out)
    }
}

fn read_apps() -> Vec<AppVolume> {
    let mut out: Vec<AppVolume> = Vec::new();
    for (pid, volume) in sessions().unwrap_or_default() {
        let exe = crate::apps::exe_of(pid);
        if exe.is_empty() {
            continue;
        }
        let name = crate::apps::friendly_name(&exe);
        if out.iter().any(|a| a.name == name) {
            continue;
        }
        let level = unsafe { volume.GetMasterVolume() }.unwrap_or(1.0);
        out.push(AppVolume { pid, name, level });
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

pub fn look_for_sound() {
    apart(|| {
        let (speakers, mics) = (crate::audio::devices(false), crate::audio::devices(true));
        let (speaker, mic) = (crate::audio::current(false), crate::audio::current(true));
        let apps = read_apps();
        change(|l| (l.speakers, l.mics, l.speaker, l.mic, l.apps) = (speakers, mics, speaker, mic, apps));
    });
}

pub fn use_device(id: &str, mic: bool) {
    crate::audio::choose(id);
    if let Ok(mut l) = LISTS.lock() && let Some(l) = l.as_mut() {
        *(if mic { &mut l.mic } else { &mut l.speaker }) = Some(id.to_string());
    }
    look_for_sound();
}

/// Sets every sound of the program that `pid` belongs to.
pub fn set_app_volume(pid: u32, level: f32) {
    let level = level.clamp(0.0, 1.0);
    let exe = crate::apps::exe_of(pid);
    for (other, volume) in sessions().unwrap_or_default() {
        if other == pid || (!exe.is_empty() && crate::apps::runs(other, &exe)) {
            let _ = unsafe { volume.SetMasterVolume(level, std::ptr::null()) };
        }
    }
    if let Ok(mut l) = LISTS.lock() && let Some(l) = l.as_mut() {
        l.apps.iter_mut().filter(|a| a.pid == pid).for_each(|a| a.level = level);
    }
}

/// How the screens are used now.
fn projection() -> Option<usize> {
    unsafe {
        let (mut paths, mut modes) = (0, 0);
        GetDisplayConfigBufferSizes(QDC_DATABASE_CURRENT, &mut paths, &mut modes).ok().ok()?;
        let mut path = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
        let mut mode = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
        let mut topology = DISPLAYCONFIG_TOPOLOGY_ID::default();
        QueryDisplayConfig(QDC_DATABASE_CURRENT, &mut paths, path.as_mut_ptr(), &mut modes, mode.as_mut_ptr(), Some(&mut topology)).ok().ok()?;
        Some(match topology {
            DISPLAYCONFIG_TOPOLOGY_INTERNAL => 0,
            DISPLAYCONFIG_TOPOLOGY_CLONE => 1,
            DISPLAYCONFIG_TOPOLOGY_EXTEND => 2,
            DISPLAYCONFIG_TOPOLOGY_EXTERNAL => 3,
            _ => return None,
        })
    }
}

pub fn look_at_screens() {
    let now = projection();
    change(|l| l.projection = now);
}

/// Uses the screens another way (Windows' own tool does it, as Win+P would).
pub fn project(to: usize) {
    let how = ["/internal", "/clone", "/extend", "/external"][to.min(3)];
    crate::apps::launch(&crate::apps::system_program("DisplaySwitch.exe"), how);
    if let Ok(mut l) = LISTS.lock() && let Some(l) = l.as_mut() {
        l.projection = Some(to.min(3));
    }
}

#[test]
fn each_network_is_listed_once_with_yours_first() {
    let net = |name: &str, bars, known, connected| Net { name: name.into(), bars, locked: true, known, connected };
    let got = tidy(vec![net("Cafe", 4, false, false), net("Home", 2, true, true), net("Office", 1, true, false), net("Cafe", 2, false, false), net("", 4, false, false)]);
    assert_eq!(got.iter().map(|n| (n.name.as_str(), n.bars)).collect::<Vec<_>>(), [("Home", 2), ("Office", 1), ("Cafe", 4)]);
}
