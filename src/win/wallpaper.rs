//! Hintergrundbild des Desktops für die Bühne der Verwaltung, ohne Symbole und Fenster darauf.
use super::gfx::Pixels;
use super::{backdrop, run, shell, sys};
use crate::core::PixelRect;
use crate::infra::log;
use windows::Win32::Foundation::RECT;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::{DESKTOP_WALLPAPER_POSITION, DWPOS_SPAN, DesktopWallpaper, IDesktopWallpaper};
use windows::core::{HSTRING, PCWSTR, PWSTR};

/// Breiter wird das Bild nicht aufgehoben; die Bühne ist kleiner.
const WIDEST: f64 = 1600.;

/// Was Windows gerade zeigt: Datei oder einfarbige Fläche
struct Shown {
    path: String,
    place: DESKTOP_WALLPAPER_POSITION,
    ground: u32,
}
fn take(p: windows::core::Result<PWSTR>) -> Option<String> {
    let p = p.ok()?;
    let text = unsafe { p.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(p.0.cast())) };
    text
}
fn shown(at: RECT) -> windows::core::Result<Shown> {
    unsafe {
        let d: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
        let monitor = (0..d.GetMonitorDevicePathCount()?).filter_map(|i| take(d.GetMonitorDevicePathAt(i))).find(|id| d.GetMonitorRECT(&HSTRING::from(id.as_str())).is_ok_and(|r| r == at));
        // Eine Diashow nennt je Bildschirm das Bild, das gerade zu sehen ist.
        let own = monitor.and_then(|id| take(d.GetWallpaper(&HSTRING::from(id))));
        let path = own.or_else(|| take(d.GetWallpaper(PCWSTR::null()))).unwrap_or_default();
        Ok(Shown { path, place: d.GetPosition()?, ground: d.GetBackgroundColor()?.0 })
    }
}
/// Schneidet den Teil heraus, der `to` ganz füllt, und verkleinert ihn.
pub fn cover(p: &Pixels, to: (f64, f64), size: (usize, usize)) -> Pixels {
    let k = (p.width as f64 / to.0).min(p.height as f64 / to.1);
    let (w, h) = ((to.0 * k).round() as i32, (to.1 * k).round() as i32);
    backdrop::crop(p, (p.width as i32 - w) / 2, (p.height as i32 - h) / 2, w, h).resized(size.0, size.1)
}
fn picture(at: RECT, s: &Shown, size: (usize, usize)) -> Option<Pixels> {
    if s.path.is_empty() {
        let mut p = Pixels::new(size.0, size.1);
        let c = [(s.ground >> 16) as u8, (s.ground >> 8) as u8, s.ground as u8, 255];
        p.data.chunks_exact_mut(4).for_each(|v| v.copy_from_slice(&c));
        return Some(p);
    }
    let image = shell::load_image(&s.path, None).ok().filter(|p| p.width > 0 && p.height > 0)?;
    let own = ((at.right - at.left) as f64, (at.bottom - at.top) as f64);
    if s.place != DWPOS_SPAN {
        return Some(cover(&image, own, size));
    }
    // Ein Bild über alle Bildschirme: nur den Teil dieses Bildschirms
    let all = sys::virtual_screen();
    let (w, h) = ((all.right - all.left) as f64, (all.bottom - all.top) as f64);
    let k = (image.width as f64 / w).min(image.height as f64 / h);
    let (x, y) = ((image.width as f64 - w * k) / 2., (image.height as f64 - h * k) / 2.);
    let part = |v: f64| (v * k).round() as i32;
    Some(backdrop::crop(&image, x as i32 + part((at.left - all.left) as f64), y as i32 + part((at.top - all.top) as f64), part(own.0), part(own.1)).resized(size.0, size.1))
}
fn find(at: RECT, known: &str) -> Option<(String, Pixels)> {
    let (w, h) = ((at.right - at.left) as f64, (at.bottom - at.top) as f64);
    if w <= 0. || h <= 0. {
        return None;
    }
    let k = (WIDEST / w).min(1.);
    let size = ((w * k).round() as usize, (h * k).round() as usize);
    // Prüfläufe geben ihr eigenes Bild vor.
    if !backdrop::pretending() {
        let now = shown(at);
        if let Ok(s) = &now {
            let age = std::fs::metadata(&s.path).and_then(|m| m.modified()).ok();
            let key = format!("{}|{}|{:06X}|{age:?}|{at:?}", s.path, s.place.0, s.ground);
            if key == known {
                return None;
            }
            if let Some(p) = picture(at, s, size) {
                return Some((key, p));
            }
        }
        // Kein lesbares Bild: der Desktop, wie Explorer ihn zeichnet
        log::write(&format!("Wallpaper unavailable; using the desktop picture. {:?}", now.err()));
    }
    backdrop::desktop_in(at).map(|p| (String::new(), p.resized(size.0, size.1)))
}
/// Holt das Bild des Bildschirms im Hintergrund. `ready` läuft auf dem Oberflächenfaden, und nur, wenn sich seit
/// `known` etwas geändert hat.
pub fn fetch(screen: PixelRect, known: String, ready: fn(String, Pixels)) {
    let at = RECT { left: screen.x as i32, top: screen.y as i32, right: screen.right() as i32, bottom: screen.bottom() as i32 };
    let started = std::thread::Builder::new().name("Hintergrundbild".into()).stack_size(512 * 1024).spawn(move || {
        let ready_com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
        let found = find(at, &known);
        if ready_com {
            unsafe { CoUninitialize() };
        }
        if let Some((key, p)) = found {
            run::remote(move || ready(key, p));
        }
    });
    if let Err(e) = started {
        log::write(&format!("Wallpaper thread failed: {e}"));
    }
}
