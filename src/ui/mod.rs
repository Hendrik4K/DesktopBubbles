//! Oberfläche: Miniaturen, Ordner, Verwaltung, Infobereich.
pub mod ask;
pub mod bubble;
pub mod color;
pub mod flyout;
pub mod kit;
pub mod look;
pub mod menu;
pub mod meter;
pub mod motion;
pub mod picker;
pub mod settings;
pub mod stage;
pub mod tray;

use crate::win::gfx::{Icon, Pixels};
use crate::win::shell;
use std::cell::RefCell;
use std::rc::Rc;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

/// Programmsymbol als Bild
pub fn logo() -> Rc<Icon> {
    thread_local!(static LOGO: RefCell<Option<Rc<Icon>>> = const { RefCell::new(None) });
    LOGO.with(|l| {
        l.borrow_mut()
            .get_or_insert_with(|| {
                let p = shell::decode_image(include_bytes!("../../assets/logo.png")).unwrap_or_else(|_| Pixels::new(1, 1));
                Rc::new(Icon::new(p))
            })
            .clone()
    })
}
/// Programmsymbol für Titelleiste und Taskleiste
pub fn brand(h: windows::Win32::Foundation::HWND) {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    // Einmal laden und behalten: Windows gibt gesetzte Symbole nicht selbst frei.
    thread_local!(static ICONS: [HICON; 2] = [app_icon(true), app_icon(false)]);
    for (i, which) in [ICON_SMALL, ICON_BIG].into_iter().enumerate() {
        unsafe {
            SendMessageW(h, WM_SETICON, Some(WPARAM(which as usize)), Some(LPARAM(ICONS.with(|x| x[i]).0 as isize)));
        }
    }
}
pub fn app_icon(small: bool) -> HICON {
    unsafe {
        let (x, y) = if small { (SM_CXSMICON, SM_CYSMICON) } else { (SM_CXICON, SM_CYICON) };
        let own = GetModuleHandleW(None).unwrap_or_default();
        LoadImageW(Some(own.into()), PCWSTR(1 as _), IMAGE_ICON, GetSystemMetrics(x), GetSystemMetrics(y), LR_DEFAULTCOLOR).map(|h| HICON(h.0)).unwrap_or_default()
    }
}
