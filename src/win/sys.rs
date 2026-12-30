//! Kleine Windows-Helfer: Bildschirme, Fensterlage, Systemeinstellungen, Meldungen.
use super::run;
use crate::core::PixelRect;
use crate::core::text::{from_wide, wide};
use crate::infra::log;
use windows::Win32::Foundation::{ERROR_SUCCESS, HWND, LPARAM, POINT, RECT, SetLastError, WIN32_ERROR};
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{GR_GDIOBJECTS, GR_USEROBJECTS, GetCurrentProcess, GetGuiResources};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::{KNOWN_FOLDER_FLAG, SHGetKnownFolderPath};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, GUID, PCWSTR, w};

pub fn bounds(h: HWND) -> PixelRect {
    let r = rect(h);
    PixelRect::new(r.left as f64, r.top as f64, (r.right - r.left) as f64, (r.bottom - r.top) as f64)
}
pub fn rect(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(h, &mut r);
    }
    r
}
pub fn scale(h: HWND) -> f64 {
    let dpi = unsafe { GetDpiForWindow(h) };
    if dpi == 0 { 1. } else { dpi as f64 / 96. }
}
thread_local!(static PRETEND: std::cell::Cell<Option<(i32, i32)>> = const { std::cell::Cell::new(None) });
/// Prüfläufe tun so, als stünde der Zeiger woanders; die echte Maus bleibt, wo sie ist.
pub fn pretend_cursor(at: Option<(i32, i32)>) {
    PRETEND.with(|p| p.set(at));
}
thread_local!(static FRONT: std::cell::Cell<Option<HWND>> = const { std::cell::Cell::new(None) });
/// Für Prüfläufe: als stünde dieses Fenster im Vordergrund
pub fn pretend_foreground(h: Option<HWND>) {
    FRONT.with(|f| f.set(h));
}
pub fn foreground() -> HWND {
    FRONT.with(|f| f.get()).unwrap_or_else(|| unsafe { GetForegroundWindow() })
}
thread_local!(static CONTRAST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
/// Für Prüfläufe: hoher Kontrast, ohne die Windows-Einstellung anzufassen
pub fn pretend_contrast(on: bool) {
    CONTRAST.with(|c| c.set(on));
}
pub fn cursor() -> (i32, i32) {
    if let Some(p) = PRETEND.with(|p| p.get()) {
        return p;
    }
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}
pub fn place(h: HWND, x: f64, y: f64) {
    unsafe {
        let _ = SetWindowPos(h, None, x.round_ties_even() as i32, y.round_ties_even() as i32, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER);
    }
}
#[derive(Clone, Debug)]
pub struct Monitor {
    pub handle: HMONITOR,
    pub work: PixelRect,
    pub full: PixelRect,
    pub name: String,
}
fn monitor(handle: HMONITOR) -> Monitor {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    unsafe {
        let _ = GetMonitorInfoW(handle, &mut info.monitorInfo);
    }
    let px = |r: RECT| PixelRect::new(r.left as f64, r.top as f64, (r.right - r.left) as f64, (r.bottom - r.top) as f64);
    Monitor { handle, work: px(info.monitorInfo.rcWork), full: px(info.monitorInfo.rcMonitor), name: from_wide(&info.szDevice) }
}
pub fn monitor_at(x: f64, y: f64) -> Monitor {
    monitor(unsafe { MonitorFromPoint(POINT { x: x as i32, y: y as i32 }, MONITOR_DEFAULTTONEAREST) })
}
pub fn primary() -> Monitor {
    monitor(unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) })
}
pub fn monitor_scale(m: &Monitor) -> f64 {
    let (mut x, mut y) = (96, 96);
    unsafe {
        let _ = windows::Win32::UI::HiDpi::GetDpiForMonitor(m.handle, windows::Win32::UI::HiDpi::MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    x as f64 / 96.
}
/// Gesamter Bildschirmbereich über alle Monitore
pub fn virtual_screen() -> RECT {
    unsafe {
        let (x, y) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
        RECT { left: x, top: y, right: x + GetSystemMetrics(SM_CXVIRTUALSCREEN), bottom: y + GetSystemMetrics(SM_CYVIRTUALSCREEN) }
    }
}
fn personalize(name: PCWSTR) -> Option<u32> {
    let (mut value, mut size) = (0u32, 4u32);
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), name, RRF_RT_REG_DWORD, None, Some((&raw mut value).cast()), Some(&mut size)) };
    (r == ERROR_SUCCESS).then_some(value)
}
pub fn apps_dark() -> bool {
    personalize(w!("AppsUseLightTheme")) == Some(0)
}
pub fn transparency() -> bool {
    personalize(w!("EnableTransparency")) != Some(0)
}
pub fn high_contrast() -> bool {
    if CONTRAST.with(|c| c.get()) {
        return true;
    }
    let mut hc = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cbSize, Some((&raw mut hc).cast()), Default::default()).is_ok() && hc.dwFlags.contains(HCF_HIGHCONTRASTON) }
}
pub fn system_animations() -> bool {
    let mut on = BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), Default::default());
    }
    on.as_bool()
}
pub fn system_color(index: SYS_COLOR_INDEX) -> super::gfx::Rgba {
    let c = unsafe { GetSysColor(index) };
    super::gfx::Rgba { a: 255, r: c as u8, g: (c >> 8) as u8, b: (c >> 16) as u8 }
}
pub fn folder(id: &GUID) -> String {
    unsafe {
        let Ok(p) = SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None) else { return String::new() };
        let text = p.to_string().unwrap_or_default();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0.cast()));
        text
    }
}
pub fn attribute(h: HWND, attribute: i32, value: i32) -> bool {
    unsafe { DwmSetWindowAttribute(h, DWMWINDOWATTRIBUTE(attribute), (&raw const value).cast(), 4).is_ok() }
}
pub fn class_name(h: HWND) -> String {
    let mut b = [0u16; 128];
    unsafe {
        GetClassNameW(h, &mut b);
    }
    from_wide(&b)
}
/// Aufnahmen sehen das Fenster nicht mehr, der Bildschirm schon.
pub fn exclude_from_capture(h: HWND, value: bool) -> bool {
    unsafe { SetWindowDisplayAffinity(h, if value { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }).is_ok() }
}
pub fn flush_composition() {
    unsafe {
        let _ = DwmFlush();
    }
}
pub fn gui_resources() -> (u32, u32) {
    unsafe {
        let p = GetCurrentProcess();
        (GetGuiResources(p, GR_GDIOBJECTS), GetGuiResources(p, GR_USEROBJECTS))
    }
}

/// Bindet ein Fenster an den Desktop: Besitzer ist das Explorer-Fenster, die Lage ganz unten.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Host {
    #[default]
    Unconnected,
    Desktop,
    Unavailable,
    Off,
}
impl Host {
    pub fn status(self) -> String {
        match self {
            Host::Desktop => crate::tr!("Desktop-Modus · eigenes Bubble-Fenster", "Desktop mode · own bubble window"),
            Host::Unavailable => crate::tr!("Fenstermodus · Desktop-Zuordnung nicht verfügbar", "Window mode · desktop attachment unavailable"),
            Host::Off => crate::tr!("Fenstermodus · Desktop-Zuordnung ausgeschaltet", "Window mode · desktop attachment off"),
            Host::Unconnected => crate::tr!("Noch nicht verbunden", "Not connected yet"),
        }
    }
    pub fn attach(h: HWND, enabled: bool) -> Host {
        unsafe {
            let bottom = || {
                let _ = SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            };
            let owner = if enabled { GetShellWindow() } else { HWND::default() };
            if !owner.is_invalid() {
                SetLastError(WIN32_ERROR(0));
                SetWindowLongPtrW(h, GWLP_HWNDPARENT, owner.0 as isize);
                let error = windows::Win32::Foundation::GetLastError().0;
                if GetWindow(h, GW_OWNER).unwrap_or_default() == owner {
                    bottom();
                    log::write(&format!("Desktop owner=0x{:X}; independent top-level DWM surface.", owner.0 as usize));
                    return Host::Desktop;
                }
                log::write(&format!("Desktop owner assignment failed: Win32={error}"));
            }
            bottom();
            if enabled { Host::Unavailable } else { Host::Off }
        }
    }
}

pub const INFO: MESSAGEBOX_STYLE = MB_OK;
fn message(owner: Option<HWND>, text: &str, title: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let owner = owner.or_else(|| {
        // Wie WPF: das gerade aktive eigene Fenster
        let active = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow() };
        (!active.is_invalid()).then_some(active)
    });
    run::native(|| unsafe { MessageBoxW(owner, PCWSTR(wide(text).as_ptr()), PCWSTR(wide(title).as_ptr()), style) })
}
pub fn inform(text: &str, title: &str) {
    message(None, text, title, MB_OK);
}
pub fn warn(text: &str) {
    message(None, text, "DesktopBubbles", MB_OK | MB_ICONWARNING);
}
pub fn ask(text: &str, title: &str, warning: bool) -> bool {
    message(None, text, title, MB_YESNO | if warning { MB_ICONWARNING } else { MB_ICONQUESTION }) == IDYES
}
pub fn error(e: &crate::core::Fault) {
    log::write(&format!("{:?}: {}", e.kind, e.message));
    warn(&e.message);
}
pub fn signed_point(lp: LPARAM) -> (f64, f64) {
    ((lp.0 & 0xFFFF) as i16 as f64, ((lp.0 >> 16) & 0xFFFF) as i16 as f64)
}
pub fn key(vk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY) -> bool {
    unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(vk.0 as i32) < 0 }
}
/// Windows-Version wie „10.0.26300“
pub fn version() -> String {
    let read = |name: PCWSTR| {
        let (mut b, mut size) = ([0u16; 32], 64u32);
        let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"), name, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut size)) };
        if r == ERROR_SUCCESS { from_wide(&b) } else { String::new() }
    };
    format!("10.0.{}", read(w!("CurrentBuildNumber")))
}
/// Zahlen in der Schreibweise des Benutzerkontos: Dezimalzeichen und Prozentangabe
pub fn decimal(v: f64, places: usize) -> String {
    use windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_SDECIMAL};
    let mut b = [0u16; 8];
    unsafe {
        GetLocaleInfoEx(PCWSTR::null(), LOCALE_SDECIMAL, Some(&mut b));
    }
    let point = from_wide(&b);
    format!("{v:.places$}").replace('.', if point.is_empty() { "." } else { &point })
}
pub fn percent(share: f64) -> String {
    use windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_IPOSITIVEPERCENT};
    let mut b = [0u16; 8];
    unsafe {
        GetLocaleInfoEx(PCWSTR::null(), LOCALE_IPOSITIVEPERCENT, Some(&mut b));
    }
    format!("{:.0}{}", (share * 100.).round(), if from_wide(&b) == "0" { "\u{A0}%" } else { "%" })
}