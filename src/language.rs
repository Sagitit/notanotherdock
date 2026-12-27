//! The keyboard languages Windows has set up: which one the app in front types in, and switching
//! it. The dock's status area and the bar along the top show it once there are two or more.

use crate::gfx::{Upright as _, Formats as _};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Input::Ime::ImmGetDefaultIMEWnd;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::SHLoadIndirectString;
use windows::Win32::UI::TextServices::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// One of the keyboards set up in Windows' settings.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Layout {
    hkl: isize,
    /// The letters Windows' taskbar shows for it: "ENG", "ع".
    pub code: String,
    /// The second line there, only when another keyboard has the same letters: "US", "INTL".
    pub variant: String,
    /// One or two letters, for the badge in the bar along the top: "US", "ع".
    pub badge: String,
    /// "English (United States)"
    pub language: String,
    /// "US", "Arabic (101)"
    pub keyboard: String,
    /// "U.S.", "Arabic"
    pub name: String,
}

/// The keyboards there are, and which one is in use.
#[derive(Clone, Debug)]
pub struct Keyboards {
    pub all: Rc<Vec<Layout>>,
    pub at: usize,
}

impl PartialEq for Keyboards {
    fn eq(&self, o: &Keyboards) -> bool {
        self.at == o.at && (Rc::ptr_eq(&self.all, &o.all) || self.all == o.all)
    }
}

impl Keyboards {
    pub fn now(&self) -> &Layout {
        &self.all[self.at]
    }

    /// Words for its label.
    pub fn tip(&self) -> String {
        let now = self.now();
        if now.keyboard.is_empty() || now.language.starts_with(&now.keyboard) { now.language.clone() } else { format!("{}  \u{B7}  {}", now.language, now.keyboard) }
    }
}

thread_local! {
    /// The window last in front that isn't one of the dock's own menus or panels.
    static FRONT: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    /// The keyboards as last looked up, and Windows' handles for them (asked for each time).
    static KNOWN: RefCell<(Vec<isize>, Rc<Vec<Layout>>)> = RefCell::default();
}

/// The keyboards, if there's more than one to choose from.
pub fn read() -> Option<Keyboards> {
    let handles = handles();
    if handles.len() < 2 {
        return None;
    }
    let all = KNOWN.with(|k| {
        let mut k = k.borrow_mut();
        if k.0 != handles {
            k.1 = Rc::new(describe(&handles));
            k.0 = handles;
        }
        k.1.clone()
    });
    let now = in_use(front());
    // (Unknown for a moment while an app starts, say: the first one, as Windows starts apps with.)
    let at = all.iter().position(|l| l.hkl == now).or_else(|| all.iter().position(|l| l.hkl & 0xFFFF == now & 0xFFFF)).unwrap_or(0);
    Some(Keyboards { all, at })
}

fn handles() -> Vec<isize> {
    unsafe {
        let n = GetKeyboardLayoutList(None).max(0) as usize;
        let mut list = vec![HKL::default(); n];
        let n = GetKeyboardLayoutList(Some(&mut list)).max(0) as usize;
        list.truncate(n);
        list.into_iter().map(|h| h.0 as isize).collect()
    }
}

/// The window being typed in (or that was, before a menu of the dock's opened over it).
fn front() -> HWND {
    let now = unsafe { GetForegroundWindow() };
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(now, Some(&mut pid)) };
    let own = pid == std::process::id();
    FRONT.with(|f| {
        if !now.is_invalid() && (!own || crate::apps::is_dock_settings(now)) || !unsafe { IsWindow(f.get()) }.as_bool() {
            f.set(now);
        }
        f.get()
    })
}

/// The control with the caret in `window`: it may belong to another thread than the window (a
/// Store app's does), and each thread has a keyboard of its own.
fn caret(window: HWND) -> HWND {
    unsafe {
        let mut info = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        let thread = GetWindowThreadProcessId(window, None);
        if thread != 0 && GetGUIThreadInfo(thread, &mut info).is_ok() && !info.hwndFocus.is_invalid() {
            return info.hwndFocus;
        }
        if crate::apps::class_name(window) == "ApplicationFrameWindow" {
            if let Ok(inner) = FindWindowExW(window, None, w!("Windows.UI.Core.CoreWindow"), None) {
                return inner;
            }
        }
        window
    }
}

fn in_use(window: HWND) -> isize {
    unsafe {
        let window = caret(window);
        // A console's window claims to belong to the program running in it. Its input window
        // tells the thread that really takes the keys.
        let input = ImmGetDefaultIMEWnd(window);
        let thread = GetWindowThreadProcessId(if input.is_invalid() { window } else { input }, None);
        GetKeyboardLayout(thread).0 as isize
    }
}

/// Gives the app that was in front the focus back, and does `then` with its window once it has it
/// (the menu this was picked from is still going). Windows gives an app that comes to the front
/// the language of the one before it, so changing it any sooner would be undone. `then` is also
/// told whether the app came to the front at all: a slow one may not have after half a second.
fn once_back(then: impl FnOnce(HWND, bool) + Send + 'static) {
    let window = front();
    let _ = unsafe { SetForegroundWindow(window) };
    let window = window.0 as isize;
    std::thread::spawn(move || {
        let window = HWND(window as *mut _);
        for _ in 0..25 {
            std::thread::sleep(std::time::Duration::from_millis(20));
            if unsafe { GetForegroundWindow() } == window {
                break;
            }
        }
        // It has it, but may not have been told yet.
        std::thread::sleep(std::time::Duration::from_millis(40));
        then(window, unsafe { GetForegroundWindow() } == window);
    });
}

/// Has the app in front type in keyboard `at` of `all`.
pub fn switch(all: &[Layout], at: usize) {
    let Some(hkl) = all.get(at).map(|l| l.hkl) else { return };
    if crate::apps::is_dock_settings(front()) {
        let _ = unsafe { ActivateKeyboardLayout(HKL(hkl as *mut _), KLF_SETFORPROCESS) };
        crate::keyboard_changed();
        return;
    }
    once_back(move |window, back| {
        // (Meant for this window alone, so it's sent either way; one that's late may miss it.)
        if !back {
            crate::health::log("changing the keyboard language: the app hasn't come back to the front yet");
        }
        if unsafe { PostMessageW(caret(window), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), LPARAM(hkl)) }.is_err() {
            // An app run as administrator takes no messages from the dock.
            crate::health::log("the keyboard language couldn't be changed: the app in front doesn't take it");
        }
        crate::keyboard_changed();
    });
}

/// Windows' own panel for emoji and symbols, for the app in front.
pub fn emoji() {
    once_back(|_, back| {
        // The keys go to whatever is in front.
        if !back {
            return;
        }
        let key = |vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: flags, ..Default::default() } } };
        let keys = [key(VK_LWIN, KEYEVENTF_EXTENDEDKEY), key(VK_OEM_PERIOD, KEYBD_EVENT_FLAGS(0)), key(VK_OEM_PERIOD, KEYEVENTF_KEYUP), key(VK_LWIN, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP)];
        unsafe { SendInput(&keys, std::mem::size_of::<INPUT>() as i32) };
    });
}

/// Windows' keyboard on the screen.
pub fn on_screen_keyboard() {
    crate::apps::launch("osk.exe", "");
}

pub fn open_settings() {
    crate::tiles::open_page("ms-settings:regionlanguage");
}

/// What Windows knows about locale `lang`.
fn locale(lang: u16, what: u32) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetLocaleInfoW(lang as u32, what, Some(&mut buf)) };
    String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize])
}

/// A keyboard's number among Windows' keyboards ("00020409"), from its handle.
fn number(hkl: isize) -> u32 {
    let (lang, device) = (hkl as u32 & 0xFFFF, (hkl as u32) >> 16);
    match device >> 12 {
        // A variant: its number is found by the id it carries.
        0xF => variant_number(device & 0xFFF).unwrap_or(lang),
        // An older input method: the whole handle is the number.
        0xE => hkl as u32,
        _ => device,
    }
}

const LAYOUTS: &str = "SYSTEM\\CurrentControlSet\\Control\\Keyboard Layouts";

fn text_value(key: &str, name: PCWSTR) -> Option<String> {
    let mut buf = [0u16; 260];
    let mut len = std::mem::size_of_val(&buf) as u32;
    unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, &HSTRING::from(key), name, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut len)).ok().ok()? };
    Some(String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]))
}

fn variant_number(id: u32) -> Option<u32> {
    unsafe {
        let mut key = HKEY::default();
        RegOpenKeyExW(HKEY_LOCAL_MACHINE, &HSTRING::from(LAYOUTS), 0, KEY_READ, &mut key).ok().ok()?;
        let mut found = None;
        for i in 0.. {
            let mut name = [0u16; 32];
            let mut len = name.len() as u32;
            if RegEnumKeyExW(key, i, PWSTR(name.as_mut_ptr()), &mut len, None, PWSTR::null(), None, None).is_err() {
                break;
            }
            let name = String::from_utf16_lossy(&name[..len as usize]);
            let its = text_value(&format!("{LAYOUTS}\\{name}"), w!("Layout Id")).and_then(|v| u32::from_str_radix(&v, 16).ok());
            if its == Some(id) {
                found = u32::from_str_radix(&name, 16).ok();
                break;
            }
        }
        let _ = RegCloseKey(key);
        found
    }
}

/// A keyboard's name in Windows' settings: "US", "Arabic (101)".
fn keyboard_name(number: u32) -> String {
    let key = format!("{LAYOUTS}\\{number:08x}");
    let shown = text_value(&key, w!("Layout Display Name")).and_then(|source| {
        let mut out = [0u16; 200];
        unsafe { SHLoadIndirectString(&HSTRING::from(source), &mut out, None) }.ok()?;
        Some(String::from_utf16_lossy(&out[..out.iter().position(|c| *c == 0)?]))
    });
    shown.filter(|s| !s.is_empty()).or_else(|| text_value(&key, w!("Layout Text"))).unwrap_or_default()
}

/// The name of the input method language `lang` types with ("Microsoft Pinyin"), if it does.
fn method_name(lang: u16) -> Option<String> {
    unsafe {
        let profiles: ITfInputProcessorProfiles = CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER).ok()?;
        let (mut class, mut profile) = (GUID::zeroed(), GUID::zeroed());
        profiles.GetDefaultLanguageProfile(lang, &GUID_TFCAT_TIP_KEYBOARD, &mut class, &mut profile).ok()?;
        if class == GUID::zeroed() {
            return None;
        }
        let name = profiles.GetLanguageProfileDescription(&class, lang, &profile).ok()?;
        Some(name.to_string()).filter(|n| !n.is_empty())
    }
}

/// Languages of several countries: the country is part of the name, as in Windows' settings.
const SEVERAL: [&str; 20] = ["en", "fr", "es", "ar", "de", "pt", "zh", "nl", "it", "sv", "bn", "ta", "ur", "pa", "sr", "az", "uz", "ms", "ro", "hr"];

fn describe(handles: &[isize]) -> Vec<Layout> {
    let mut all: Vec<Layout> = handles
        .iter()
        .map(|&hkl| {
            let lang = hkl as u32 as u16;
            let number = number(hkl);
            let short = locale(lang, LOCALE_SISO639LANGNAME);
            let full = locale(lang, LOCALE_SENGLISHDISPLAYNAME);
            let language = if SEVERAL.contains(&short.as_str()) || full.is_empty() { full } else { full.split(" (").next().unwrap_or_default().to_string() };
            let method = matches!(short.as_str(), "ja" | "ko" | "zh") || number >> 28 == 0xE;
            let keyboard = method.then(|| method_name(lang)).flatten().unwrap_or_else(|| keyboard_name(number));
            let cyrillic = locale(lang, LOCALE_SSCRIPTS).contains("Cyrl");
            Layout {
                hkl,
                code: code(&short, cyrillic, lang).map(str::to_string).unwrap_or_else(|| locale(lang, LOCALE_SISO639LANGNAME2).to_uppercase()),
                variant: variant(number).map(str::to_string).unwrap_or_else(|| locale(number as u16, LOCALE_SISO3166CTRYNAME)),
                badge: badge(&short, cyrillic, lang).map(str::to_string).unwrap_or_else(|| locale(if method { lang } else { number as u16 }, LOCALE_SISO3166CTRYNAME)),
                name: plain_name(if method { &language } else { &keyboard }).to_string(),
                keyboard,
                language,
            }
        })
        .collect();
    tell_apart(&mut all);
    all
}

/// Leaves only what's needed to tell the keyboards apart.
fn tell_apart(all: &mut [Layout]) {
    let old = all.to_vec();
    let twice = |f: &dyn Fn(&Layout) -> bool| old.iter().filter(|l| f(l)).count() > 1;
    for l in all.iter_mut() {
        if !twice(&|o| o.code == l.code) {
            l.variant.clear();
        }
        if l.name.is_empty() {
            l.name = l.language.clone();
        } else if twice(&|o| o.name == l.name) {
            // The same keyboard for two languages, or two keyboards called the same but for
            // what's in brackets.
            let same = twice(&|o| o.name == l.name && o.keyboard == l.keyboard);
            l.name = if same { format!("{} \u{2013} {}", l.name, l.language) } else { l.keyboard.clone() };
        }
    }
}

/// A keyboard's everyday name: "US" is "U.S.", "Arabic (101)" is "Arabic".
fn plain_name(keyboard: &str) -> &str {
    match keyboard {
        "US" => "U.S.",
        "United States-International" => "U.S. International",
        "United Kingdom" => "British",
        _ => keyboard.split(" (").next().unwrap_or(keyboard),
    }
}

/// The letters Windows' taskbar has for a language, where they aren't its three-letter code.
fn code(short: &str, cyrillic: bool, lang: u16) -> Option<&'static str> {
    Some(match short {
        "ar" => "\u{639}",
        "fa" => "\u{641}\u{627}",
        "ur" => "\u{627}\u{64F}\u{631}",
        "he" => "\u{5E2}\u{5D1}\u{5E8}",
        "el" => "\u{395}\u{39B}",
        "ru" => "РУС",
        "uk" => "УКР",
        "bg" => "БГР",
        "be" => "БЛР",
        "kk" => "ҚАЗ",
        "mk" => "МКД",
        "mn" => "МОН",
        "ky" => "КЫР",
        "tg" => "ТОҶ",
        "sr" if cyrillic => "СРП",
        "ka" => "ქარ",
        "hy" => "ՀԱՅ",
        "hi" => "हिं",
        "th" => "ไทย",
        "bn" => "বাং",
        "ta" => "த",
        "te" => "తె",
        "mr" => "म",
        "gu" => "ગુજ",
        "pa" => "ਪੰ",
        "ml" => "മല",
        "kn" => "ಕ",
        "am" => "አ",
        "ko" => "한",
        "ja" => "あ",
        "zh" if traditional(lang) => "ㄅ",
        "zh" => "拼",
        "es" => "ESP",
        _ => return None,
    })
}

/// Taiwan, Hong Kong and Macao.
fn traditional(lang: u16) -> bool {
    matches!(lang, 0x0404 | 0x0C04 | 0x1404)
}

/// The second line Windows' taskbar has for a keyboard, where it isn't its country.
fn variant(number: u32) -> Option<&'static str> {
    Some(match number {
        0x0002_0409 => "INTL",
        0x0001_0409 => "DV",
        0x0000_0809 => "UK",
        0x0000_080A => "LAA",
        0x0000_1009 => "CAFR",
        0x0000_080C => "BEFR",
        0x0000_100C => "SF",
        0x0000_0813 => "BEP",
        _ => return None,
    })
}

/// The letter on the badge of a language that isn't written in Latin letters.
fn badge(short: &str, cyrillic: bool, lang: u16) -> Option<&'static str> {
    Some(match short {
        "he" => "\u{5D0}",
        "el" => "\u{3BB}",
        "th" => "ก",
        "ru" => "РУ",
        "uk" => "УК",
        "bg" => "БГ",
        "be" => "БЕ",
        "kk" => "ҚА",
        "mk" => "МК",
        "mn" => "МО",
        "ky" => "КЫ",
        "tg" => "ТО",
        "sr" if cyrillic => "СР",
        "ka" => "ქ",
        "hy" => "Հ",
        "hi" => "अ",
        "bn" => "ব",
        "zh" if traditional(lang) => "注",
        "ar" | "fa" | "ur" | "ta" | "te" | "mr" | "gu" | "pa" | "ml" | "kn" | "am" | "ko" | "ja" | "zh" => return code(short, cyrillic, lang),
        _ => return None,
    })
}

/// Draws `letters` cut out of a rounded badge filled with `ink`, in the middle of `r`. `s` pixels
/// to the DIP; the badge is `BADGE` DIPs.
pub fn draw_badge(ctx: &ID2D1DeviceContext, dwrite: &IDWriteFactory, letters: &str, r: D2D_RECT_F, s: f32, ink: D2D1_COLOR_F) -> Result<()> {
    let (w, h) = ((BADGE.0 * s).round(), (BADGE.1 * s).round());
    let size = D2D_SIZE_F { width: w, height: h };
    unsafe {
        let layer = || -> Result<ID2D1BitmapRenderTarget> {
            let t = ctx.CreateCompatibleRenderTarget(Some(&size), None, None, D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE)?;
            t.BeginDraw();
            t.Clear(Some(&D2D1_COLOR_F::default()));
            Ok(t)
        };
        let wide: Vec<u16> = letters.encode_utf16().collect();
        // A letter on its own (ع, あ) can fill the badge.
        let size = if letters.chars().count() == 1 { 15.0 } else { 11.0 };
        let format = dwrite.text_format(w!("Segoe UI Variable Text"), None, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size * s, w!("en-us"))?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        let text = dwrite.CreateTextLayout(&wide, &format, w, h)?;
        // By the ink, not the line: a letter such as ع hangs below it and would sit too low.
        let over = text.GetOverhangMetrics()?;
        let (inked_w, inked_h) = (w + over.left + over.right, h + over.top + over.bottom);
        let k = ((w - 5.0 * s) / inked_w.max(1.0)).min((h - 4.0 * s) / inked_h.max(1.0)).min(1.0);
        let cut = layer()?;
        let solid = cut.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)?;
        cut.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        cut.SetTransform(&windows::Foundation::Numerics::Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: (w - inked_w * k) * 0.5 + over.left * k, M32: (h - inked_h * k) * 0.5 + over.top * k });
        cut.DrawTextLayout(D2D_POINT_2F::default(), &text, &solid, D2D1_DRAW_TEXT_OPTIONS_NONE);
        cut.EndDraw(None, None)?;

        let plate = layer()?;
        let fill = plate.CreateSolidColorBrush(&ink, None)?;
        plate.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: 0.0, top: 0.0, right: w, bottom: h }, radiusX: 4.0 * s, radiusY: 4.0 * s }, &fill);
        plate.cast::<ID2D1DeviceContext>()?.DrawImage(&cut.GetBitmap()?, None, None, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_COMPOSITE_MODE_DESTINATION_OUT);
        plate.EndDraw(None, None)?;

        let (x, y) = (((r.left + r.right - w) * 0.5).round(), ((r.top + r.bottom - h) * 0.5).round());
        ctx.show_bitmap(&plate.GetBitmap()?, Some(&D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }), 1.0, D2D1_INTERPOLATION_MODE_LINEAR, None);
    }
    Ok(())
}

/// How big the badge is, in DIPs.
pub const BADGE: (f32, f32) = (21.0, 15.0);

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(code: &str, name: &str, keyboard: &str, language: &str) -> Layout {
        Layout { code: code.into(), variant: "X".into(), name: name.into(), keyboard: keyboard.into(), language: language.into(), ..Default::default() }
    }

    #[test]
    fn a_keyboards_number_comes_from_its_handle() {
        assert_eq!(number(0x0409_0409), 0x0409);
        // A US keyboard for German.
        assert_eq!(number(0x0409_0407), 0x0409);
        assert_eq!(number(0xE001_0411_u32 as i32 as isize), 0xE001_0411);
    }

    #[test]
    fn the_second_line_is_only_for_keyboards_with_the_same_letters() {
        let mut all = [layout("ENG", "U.S.", "US", "English (United States)"), layout("ENG", "British", "United Kingdom", "English (United Kingdom)"), layout("ع", "Arabic", "Arabic (101)", "Arabic (Saudi Arabia)")];
        tell_apart(&mut all);
        assert_eq!(all.each_ref().map(|l| l.variant.as_str()), ["X", "X", ""]);
        assert_eq!(all[2].name, "Arabic");
    }

    #[test]
    fn keyboards_with_the_same_name_get_a_longer_one() {
        let mut all = [layout("ع", "Arabic", "Arabic (101)", "Arabic (Egypt)"), layout("ع", "Arabic", "Arabic (102)", "Arabic (Egypt)"), layout("ENG", "U.S.", "US", "English (United States)"), layout("DEU", "U.S.", "US", "German (Germany)")];
        tell_apart(&mut all);
        assert_eq!(all.each_ref().map(|l| l.name.as_str()), ["Arabic (101)", "Arabic (102)", "U.S. \u{2013} English (United States)", "U.S. \u{2013} German (Germany)"]);
    }

    #[test]
    fn everyday_names() {
        assert_eq!(["US", "Arabic (101)", "German"].map(plain_name), ["U.S.", "Arabic", "German"]);
    }
}
