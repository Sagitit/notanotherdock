//! What the submenus list, and what choosing something in them does. Everything is read on a
//! helper thread when a submenu opens (and after a choice), never while drawing.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Security::Authorization::AppCapabilityAccess::{AppCapability, AppCapabilityAccessStatus};
use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Devices::WiFi::{WiFiAccessStatus, WiFiAdapter, WiFiAvailableNetwork, WiFiConnectionStatus, WiFiReconnectionKind};
use windows::Networking::Connectivity::{NetworkAuthenticationType, NetworkEncryptionType, NetworkInformation, NetworkSecuritySettings};
use windows::Security::Credentials::PasswordCredential;
use windows::Win32::Devices::Display::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::*;
use windows::Win32::System::Com::*;
use windows::core::*;

use crate::audio::Device;

/// What it takes to get on a Wi-Fi network.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Guard {
    /// Anyone can.
    Open,
    Password,
    /// A name and password of one's own, as at work.
    Account,
}

/// A Wi-Fi network nearby. Its name alone doesn't say which one it is: anyone can use any name, so
/// its guard counts too.
#[derive(Clone, Debug, PartialEq)]
pub struct Net {
    pub name: String,
    pub guard: Guard,
    /// The access point heard best.
    pub point: String,
    pub bars: u8,
    /// Windows has it saved.
    pub known: bool,
    pub connected: bool,
}

/// One network: its name and its guard.
pub type Which = (String, Guard);

impl Net {
    pub fn is(&self, which: &Option<Which>) -> bool {
        which.as_ref().is_some_and(|(name, guard)| *name == self.name && *guard == self.guard)
    }

    pub fn which(&self) -> Which {
        (self.name.clone(), self.guard)
    }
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
    pub phone: bool,
}

/// A program making sound, and how loud it's set.
#[derive(Clone, Debug, PartialEq)]
pub struct AppVolume {
    pub pid: u32,
    pub name: String,
    pub level: f32,
    /// Its own icon.
    pub icon: Option<Icon>,
}

/// An icon's pixels, its width and its height.
pub type Icon = std::sync::Arc<(Vec<u8>, u32, u32)>;

#[derive(Clone, Debug, Default)]
pub struct Lists {
    /// None: not looked yet.
    pub nets: Option<Vec<Net>>,
    /// Windows won't say which networks are near (location is off).
    pub nets_denied: bool,
    /// Windows would ask about location first: only a click on "Allow location" brings that up.
    pub nets_ask: bool,
    /// The network being joined, and the one whose password wasn't accepted or is needed.
    pub joining: Option<Which>,
    pub refused: Option<Which>,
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

/// Brings up Windows' location question, and lists the networks once it's answered with yes (where
/// the panel stays open under it). `connected`: the one in use.
pub fn ask_for_location(connected: String) {
    apart(move || {
        if WiFiAdapter::RequestAccessAsync().and_then(|a| a.get()).is_ok_and(|a| a == WiFiAccessStatus::Allowed) {
            look_for_networks(connected);
        }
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

/// What `how` of signing in and `cipher` make of a network. None: Windows doesn't say.
fn guard(how: NetworkAuthenticationType, cipher: NetworkEncryptionType) -> Option<Guard> {
    use NetworkAuthenticationType as How;
    Some(match how {
        How::None | How::Unknown => return None,
        // (The oldest kind of password, WEP, calls itself open too.)
        How::Open80211 if cipher != NetworkEncryptionType::None => Guard::Password,
        How::Open80211 | How::Owe => Guard::Open,
        How::Wpa | How::Rsna | How::Wpa3Enterprise192Bits | How::Wpa3Enterprise => Guard::Account,
        _ => Guard::Password,
    })
}

fn guard_of(s: Result<NetworkSecuritySettings>) -> Option<Guard> {
    let s = s.ok()?;
    guard(s.NetworkAuthenticationType().ok()?, s.NetworkEncryptionType().ok()?)
}

/// The networks Windows has saved, and their guards where it says.
fn saved() -> Vec<(String, Option<Guard>)> {
    if let Some(all) = super::profiles::saved() {
        return all;
    }
    let Ok(profiles) = NetworkInformation::GetConnectionProfiles() else { return Vec::new() };
    profiles.into_iter().filter(|p| p.IsWlanConnectionProfile().unwrap_or(false)).filter_map(|p| Some((p.ProfileName().ok()?.to_string(), guard_of(p.NetworkSecuritySettings())))).collect()
}

/// Whether a network is one of the `saved`: the same name with another guard isn't. Where Windows
/// doesn't say how the saved one is guarded, an open one is never taken for it.
fn is_saved(saved: &[(String, Option<Guard>)], name: &str, guard: Guard) -> bool {
    saved.iter().any(|(n, g)| n == name && g.map_or(guard != Guard::Open, |g| g == guard))
}

fn available(a: &WiFiAdapter) -> Result<Vec<WiFiAvailableNetwork>> {
    Ok(a.NetworkReport()?.AvailableNetworks()?.into_iter().collect())
}

/// One entry for each network (the strongest), the connected one first, then saved ones, then the
/// strongest.
fn tidy(mut nets: Vec<Net>) -> Vec<Net> {
    nets.retain(|n| !n.name.is_empty());
    nets.sort_by(|a, b| (b.connected, b.known, b.bars, &a.name).cmp(&(a.connected, a.known, a.bars, &b.name)));
    let mut seen = std::collections::HashSet::new();
    nets.retain(|n| seen.insert(n.which()));
    nets
}

/// How a network nearby is guarded (where Windows doesn't say, as if it had a password).
fn guard_near(n: &WiFiAvailableNetwork) -> Guard {
    guard_of(n.SecuritySettings()).unwrap_or(Guard::Password)
}

fn read_nets(a: &WiFiAdapter, connected: &str) -> Result<Vec<Net>> {
    let saved = saved();
    let in_use = a.NetworkAdapter().and_then(|n| n.GetConnectedProfileAsync()).and_then(|p| p.get()).ok().and_then(|p| guard_of(p.NetworkSecuritySettings()));
    Ok(tidy(available(a)?.iter().filter_map(|n| {
        let name = n.Ssid().ok()?.to_string();
        let guard = guard_near(n);
        Some(Net {
            bars: n.SignalBars().unwrap_or(0),
            known: is_saved(&saved, &name, guard),
            connected: name == connected && in_use.is_none_or(|g| g == guard),
            point: n.Bssid().map(|b| b.to_string()).unwrap_or_default(),
            guard,
            name,
        })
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
                let mut found = false;
                for scan in [false, true] {
                    if scan {
                        let _ = a.ScanAsync().and_then(|s| s.get());
                    }
                    match read_nets(&a, &connected) {
                        Ok(nets) if scan || !nets.is_empty() => {
                            found = true;
                            change(|l| (l.nets, l.nets_denied) = (Some(nets), false));
                        }
                        Ok(_) => {}
                        // (What was found a moment ago still stands.)
                        Err(_) if found => {}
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

/// Joins `net` itself, never another one that only has its name, with its password if it was typed.
pub fn join(net: Net, password: Option<String>) {
    let which = net.which();
    change(|l| (l.joining, l.refused) = (Some(net.which()), None));
    apart(move || {
        let joined = (|| -> Result<bool> {
            let Some(a) = adapter()? else { return Ok(false) };
            let mut same: Vec<_> = available(&a)?.into_iter().filter(|n| guard_near(n) == net.guard && n.Ssid().is_ok_and(|s| s.to_string() == net.name)).collect();
            // (The access point that was listed, or else the strongest.)
            same.sort_by_key(|n| (n.Bssid().is_ok_and(|b| b.to_string() == net.point), n.SignalBars().unwrap_or(0)));
            let Some(near) = same.pop() else { return Ok(false) };
            // (Windows never goes back to an open one by itself.)
            let again = if net.guard == Guard::Open { WiFiReconnectionKind::Manual } else { WiFiReconnectionKind::Automatic };
            let result = match &password {
                Some(p) => {
                    let key = PasswordCredential::new()?;
                    key.SetPassword(&HSTRING::from(p))?;
                    a.ConnectWithPasswordCredentialAsync(&near, again, &key)?.get()?
                }
                None => a.ConnectAsync(&near, again)?.get()?,
            };
            Ok(result.ConnectionStatus()? == WiFiConnectionStatus::Success)
        })()
        .unwrap_or(false);
        change(|l| {
            l.joining = None;
            if joined {
                if let Some(nets) = &mut l.nets {
                    for n in nets.iter_mut() {
                        n.connected = n.which() == which;
                        n.known |= n.connected;
                    }
                }
            } else {
                l.refused = Some(which);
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
        // (Major class 2: phones, 4: audio and video.)
        let class = (d.ClassOfDevice()?.RawValue()? >> 8) & 0x1f;
        let (phone, audio) = (class == 2, class == 4);
        out.push(Paired { address, name: d.Name()?.to_string(), connected: d.ConnectionStatus()? == BluetoothConnectionStatus::Connected, percent: crate::widgets::bluetooth::level(&levels, address), audio, phone });
    }
    for info in DeviceInformation::FindAllAsyncAqsFilter(&BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)?)?.get()? {
        let Ok(d) = BluetoothLEDevice::FromIdAsync(&info.Id()?).and_then(|a| a.get()) else { continue };
        let address = d.BluetoothAddress()?;
        if out.iter().any(|p| p.address == address) {
            continue;
        }
        // (Kind 1 of how it says it looks: a phone.)
        let phone = d.Appearance().and_then(|a| a.Category()).is_ok_and(|kind| kind == 1);
        out.push(Paired { address, name: d.Name()?.to_string(), connected: d.ConnectionStatus()? == BluetoothConnectionStatus::Connected, percent: crate::widgets::bluetooth::level(&levels, address), audio: false, phone });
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

/// A program's icon, read again only when its file changed: each look at the sound is on a thread of
/// its own, which forgets.
fn icon_of(exe: &str) -> Option<Icon> {
    static ICONS: Mutex<Vec<(String, crate::apps::IconStamp, Icon)>> = Mutex::new(Vec::new());
    let stamp = crate::apps::icon_stamp(exe);
    // (Held while it's read: two looks at once don't both read it.)
    let mut all = ICONS.lock().ok()?;
    if let Some(had) = all.iter().find(|i| i.0 == exe && i.1 == stamp) {
        return Some(had.2.clone());
    }
    let icon = std::sync::Arc::new(crate::apps::load_icon(exe, 32)?);
    all.retain(|i| i.0 != exe);
    if all.len() >= 32 {
        all.remove(0);
    }
    all.push((exe.to_string(), stamp, icon.clone()));
    Some(icon)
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
        let icon = icon_of(&exe);
        out.push(AppVolume { pid, name, level, icon });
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
    let net = |name: &str, bars, known, connected| Net { name: name.into(), guard: Guard::Password, point: String::new(), bars, known, connected };
    let got = tidy(vec![net("Cafe", 4, false, false), net("Home", 2, true, true), net("Office", 1, true, false), net("Cafe", 2, false, false), net("", 4, false, false)]);
    assert_eq!(got.iter().map(|n| (n.name.as_str(), n.bars)).collect::<Vec<_>>(), [("Home", 2), ("Office", 1), ("Cafe", 4)]);
}

#[test]
fn a_name_with_another_guard_is_another_network() {
    let saved = [("Home".to_string(), Some(Guard::Password)), ("Airport".to_string(), Some(Guard::Open)), ("Old".to_string(), None)];
    assert!(is_saved(&saved, "Home", Guard::Password));
    assert!(!is_saved(&saved, "Home", Guard::Open));
    assert!(!is_saved(&saved, "Home", Guard::Account));
    assert!(is_saved(&saved, "Airport", Guard::Open));
    assert!(!is_saved(&saved, "Airport", Guard::Password));
    assert!(is_saved(&saved, "Old", Guard::Password));
    assert!(!is_saved(&saved, "Old", Guard::Open));

    let net = |guard, bars| Net { name: "Home".into(), guard, point: String::new(), bars, known: is_saved(&saved, "Home", guard), connected: false };
    let got = tidy(vec![net(Guard::Open, 4), net(Guard::Password, 1), net(Guard::Open, 2)]);
    assert_eq!(got.iter().map(|n| (n.guard, n.bars, n.known)).collect::<Vec<_>>(), [(Guard::Password, 1, true), (Guard::Open, 4, false)]);
    assert!(got[0].is(&Some(("Home".into(), Guard::Password))) && !got[1].is(&Some(("Home".into(), Guard::Password))));
}

#[test]
fn what_windows_says_of_a_network_tells_its_guard() {
    use {NetworkAuthenticationType as How, NetworkEncryptionType as Cipher};
    assert_eq!(guard(How::Open80211, Cipher::None), Some(Guard::Open));
    assert_eq!(guard(How::Open80211, Cipher::Wep), Some(Guard::Password));
    assert_eq!(guard(How::Owe, Cipher::Ccmp), Some(Guard::Open));
    assert_eq!(guard(How::RsnaPsk, Cipher::Ccmp), Some(Guard::Password));
    assert_eq!(guard(How::Wpa3Sae, Cipher::Ccmp), Some(Guard::Password));
    assert_eq!(guard(How::Rsna, Cipher::Ccmp), Some(Guard::Account));
    assert_eq!(guard(How::Unknown, Cipher::Unknown), None);
}
