//! Hintergrund für Glas: Bildschirmausschnitt, in dem eigene Fenster durch den reinen Desktop ersetzt sind.
//! Der Desktop kommt als Bild von Explorer. Dauerhaft bleiben nur die Stellen unter den Miniaturen im
//! Speicher; das ganze Bild (gut 20 MB) wird nach kurzer Zeit wieder freigegeben.
use super::gfx::Pixels;
use super::{run, sys};
use crate::core::PixelRect;
use crate::infra::log;
use std::cell::RefCell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::UI::WindowsAndMessaging::GetShellWindow;

struct Picture {
    area: RECT,
    pixels: Pixels,
}
impl Picture {
    fn holds(&self, r: &RECT) -> bool {
        r.left >= self.area.left && r.top >= self.area.top && r.right <= self.area.right && r.bottom <= self.area.bottom
    }
    fn cut(&self, r: RECT) -> Option<Picture> {
        let r = overlap(r, self.area)?;
        let (w, h) = ((r.right - r.left) as usize, (r.bottom - r.top) as usize);
        let mut p = Pixels::new(w, h);
        for y in 0..h {
            let from = (((r.top - self.area.top) as usize + y) * self.pixels.width + (r.left - self.area.left) as usize) * 4;
            p.data[y * w * 4..][..w * 4].copy_from_slice(&self.pixels.data[from..from + w * 4]);
        }
        Some(Picture { area: r, pixels: p })
    }
}
#[derive(Default)]
struct Store {
    full: Option<Picture>,
    full_until: Option<Instant>,
    tiles: Vec<Picture>,
    stamp: Option<Instant>,
    refreshing: bool,
}
static STORE: Mutex<Store> = Mutex::new(Store { full: None, full_until: None, tiles: Vec::new(), stamp: None, refreshing: false });
static PRETEND: Mutex<Option<Pixels>> = Mutex::new(None);
static TAKEN: AtomicU32 = AtomicU32::new(0);
const FRESH: Duration = Duration::from_secs(20);
const KEEP: Duration = Duration::from_secs(8);
thread_local! {
    static TRACKED: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) };
    static WITHOUT: RefCell<Vec<(HWND, Option<RECT>)>> = const { RefCell::new(Vec::new()) };
}
pub fn overlap(a: RECT, b: RECT) -> Option<RECT> {
    let r = RECT { left: a.left.max(b.left), top: a.top.max(b.top), right: a.right.min(b.right), bottom: a.bottom.min(b.bottom) };
    (r.right > r.left && r.bottom > r.top).then_some(r)
}

/// Bildfläche ohne Zeichenziel, nur für GDI
struct Dib {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    size: (i32, i32),
}
impl Dib {
    fn new(w: i32, h: i32) -> Option<Self> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(bitmap) => Some(Self { dc, bitmap, old: SelectObject(dc, bitmap.into()), bits: bits.cast(), size: (w, h) }),
                Err(_) => {
                    let _ = DeleteDC(dc);
                    None
                }
            }
        }
    }
    /// Deckende Bildpunkte
    fn pixels(&self) -> Pixels {
        let (w, h) = (self.size.0 as usize, self.size.1 as usize);
        let mut data = unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts(self.bits, w * h * 4).to_vec()
        };
        data.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        Pixels { width: w, height: h, data }
    }
}
impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// Prüfläufe geben ein eigenes Bild des ganzen Bildschirms vor; der echte Desktop bleibt, wie er ist.
pub fn pretend(picture: Option<Pixels>) {
    *PRETEND.lock().unwrap() = picture;
}
pub fn pretending() -> bool {
    PRETEND.lock().unwrap().is_some()
}
/// Der Desktop eines Bildschirms, frisch von Explorer geholt
pub fn desktop_in(area: RECT) -> Option<Pixels> {
    render()?.cut(area).map(|p| p.pixels)
}
/// Zahl der bisher geholten Desktopbilder
pub fn taken() -> u32 {
    TAKEN.load(Ordering::Relaxed)
}
fn render() -> Option<Picture> {
    TAKEN.fetch_add(1, Ordering::Relaxed);
    if let Some(pixels) = PRETEND.lock().unwrap().clone() {
        return Some(Picture { area: sys::virtual_screen(), pixels });
    }
    let desktop = unsafe { GetShellWindow() };
    if desktop.is_invalid() {
        return None;
    }
    let area = sys::rect(desktop);
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    if w <= 0 || h <= 0 || w as i64 * h as i64 > 80_000_000 {
        return None;
    }
    let dib = Dib::new(w, h)?;
    unsafe { PrintWindow(desktop, dib.dc, PRINT_WINDOW_FLAGS(2)) }.as_bool().then(|| Picture { area, pixels: dib.pixels() })
}
/// Fensterflächen der Miniaturen samt dem Überstand, den ihr Glas nach innen biegt
fn spots() -> Vec<RECT> {
    let wide = |r: RECT| RECT { left: r.left - BLEED, top: r.top - BLEED, right: r.right + BLEED, bottom: r.bottom + BLEED };
    TRACKED.with(|t| t.borrow().iter().map(|h| wide(sys::rect(*h))).collect())
}
fn accept(next: Option<Picture>, spots: &[RECT]) {
    let mut s = STORE.lock().unwrap();
    s.refreshing = false;
    let Some(next) = next else { return };
    s.tiles = spots.iter().filter_map(|r| next.cut(*r)).collect();
    s.stamp = Some(Instant::now());
    s.full = s.full_until.is_some_and(|t| t > Instant::now()).then_some(next);
}
/// Miniaturen, deren Stelle im Speicher bleiben soll
pub fn track(h: HWND) {
    TRACKED.with(|t| t.borrow_mut().push(h));
}
pub fn untrack(h: HWND) {
    TRACKED.with(|t| t.borrow_mut().retain(|x| *x != h));
}
/// Holt das Desktopbild im Hintergrund und gibt den Miniaturen Bescheid.
pub fn refresh() {
    {
        let mut s = STORE.lock().unwrap();
        if s.refreshing {
            return;
        }
        s.refreshing = true;
    }
    let spots = spots();
    let started = std::thread::Builder::new().name("Desktopbild".into()).stack_size(256 * 1024).spawn(move || {
        accept(render(), &spots);
        run::remote(crate::app::desktop_seen);
    });
    if started.is_err() {
        STORE.lock().unwrap().refreshing = false;
    }
}
fn refresh_now() -> bool {
    let next = render();
    let done = next.is_some();
    accept(next, &spots());
    done
}
/// Für laufendes Verschieben: das ganze Bild kurz bereithalten.
pub fn hold_full() {
    let missing = {
        let mut s = STORE.lock().unwrap();
        s.full_until = Some(Instant::now() + KEEP);
        s.full.is_none()
    };
    if missing {
        refresh_now();
    }
    run::after(KEEP.as_secs_f64() * 1000. + 200., || {
        let mut s = STORE.lock().unwrap();
        if s.full_until.is_none_or(|t| t <= Instant::now()) {
            if let Some(full) = s.full.take() {
                s.tiles = spots().iter().filter_map(|r| full.cut(*r)).collect();
            }
            s.full_until = None;
        }
    });
}

/// Solange er lebt, zeigen Aufnahmen an der Stelle des Fensters den reinen Desktop.
pub struct Cover(HWND);
impl Drop for Cover {
    fn drop(&mut self) {
        WITHOUT.with(|w| {
            let mut w = w.borrow_mut();
            if let Some(i) = w.iter().rposition(|x| x.0 == self.0) {
                w.remove(i);
            }
        });
    }
}
pub fn without(h: HWND) -> Option<Cover> {
    let spot = sys::rect(h);
    let (known, stale) = {
        let s = STORE.lock().unwrap();
        let screen = sys::virtual_screen();
        let visible = overlap(spot, screen).unwrap_or(spot);
        (s.full.iter().chain(&s.tiles).any(|p| p.holds(&visible)), s.stamp.is_none_or(|t| t.elapsed() > FRESH))
    };
    if !known {
        if !refresh_now() {
            return None;
        }
    } else if stale {
        refresh();
    }
    WITHOUT.with(|w| w.borrow_mut().push((h, None)));
    Some(Cover(h))
}
fn fill(sample: &mut Pixels, area: RECT, spot: RECT) -> bool {
    let Some(hole) = overlap(spot, area) else { return true };
    let s = STORE.lock().unwrap();
    let Some(from) = s.full.iter().chain(&s.tiles).find(|p| p.holds(&hole)) else { return false };
    let w = (hole.right - hole.left) as usize * 4;
    for y in hole.top..hole.bottom {
        let a = ((y - from.area.top) as usize * from.pixels.width + (hole.left - from.area.left) as usize) * 4;
        let b = ((y - area.top) as usize * sample.width + (hole.left - area.left) as usize) * 4;
        sample.data[b..b + w].copy_from_slice(&from.pixels.data[a..a + w]);
    }
    true
}

pub struct Sample {
    pub pixels: Pixels,
    /// Lage auf dem Bildschirm
    pub x: i32,
    pub y: i32,
}
pub const BLEED: i32 = 36;
/// Fläche samt Überstand, den das Glas nach innen biegt; nichts, wenn Windows keine Transparenz will
fn reach(bounds: PixelRect) -> Option<RECT> {
    if sys::high_contrast() || !sys::transparency() {
        return None;
    }
    let (x, y) = (bounds.x.floor() as i32 - BLEED, bounds.y.floor() as i32 - BLEED);
    overlap(sys::virtual_screen(), RECT { left: x, top: y, right: x + bounds.width.ceil() as i32 + BLEED * 2, bottom: y + bounds.height.ceil() as i32 + BLEED * 2 })
}
/// Der reine Desktop an dieser Stelle aus dem vorhandenen Bild: ohne Nachbarn und ohne fremde Fenster
pub fn desktop(bounds: PixelRect) -> Option<Sample> {
    let area = reach(bounds)?;
    let s = STORE.lock().unwrap();
    let cut = s.full.iter().chain(&s.tiles).find(|p| p.holds(&area))?.cut(area)?;
    Some(Sample { pixels: cut.pixels, x: area.left, y: area.top })
}
/// Wie `desktop`, holt das Bild aber sofort, wenn es die Stelle noch nicht zeigt
pub fn fetch_desktop(bounds: PixelRect) -> Option<Sample> {
    reach(bounds)?;
    desktop(bounds).or_else(|| if refresh_now() { desktop(bounds) } else { None })
}
/// Ausschnitt des Bildschirms, wie er gerade zu sehen ist, samt Überstand
pub fn capture(bounds: PixelRect) -> Option<Sample> {
    let area = reach(bounds)?;
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    if w as i64 * h as i64 > 4_000_000 {
        return None;
    }
    if let Some(p) = PRETEND.lock().unwrap().as_ref() {
        let all = sys::virtual_screen();
        return Some(Sample { pixels: crop(p, area.left - all.left, area.top - all.top, w, h), x: area.left, y: area.top });
    }
    let dib = Dib::new(w, h)?;
    unsafe {
        let screen = GetDC(None);
        let done = BitBlt(dib.dc, 0, 0, w, h, Some(screen), area.left, area.top, SRCCOPY | CAPTUREBLT);
        ReleaseDC(None, screen);
        if let Err(e) = done {
            log::write(&format!("Folder frost sample unavailable; using neutral rounded material. {e}"));
            return None;
        }
    }
    let mut pixels = dib.pixels();
    WITHOUT.with(|w| {
        for (h, last) in w.borrow_mut().iter_mut() {
            let spot = sys::rect(*h);
            // In Bewegung kann der Bildschirm noch das vorige Bild zeigen.
            if let Some(old) = last.filter(|l| *l != spot) {
                fill(&mut pixels, area, old);
            }
            *last = Some(spot);
            if !fill(&mut pixels, area, spot) {
                log::write("Desktop backdrop did not cover the sampled window.");
            }
        }
    });
    Some(Sample { pixels, x: area.left, y: area.top })
}
/// Ausschnitt eines Bildes
pub fn crop(p: &Pixels, x: i32, y: i32, w: i32, h: i32) -> Pixels {
    let (x, y) = (x.max(0) as usize, y.max(0) as usize);
    let (w, h) = ((w.max(0) as usize).min(p.width.saturating_sub(x)), (h.max(0) as usize).min(p.height.saturating_sub(y)));
    let mut out = Pixels::new(w, h);
    for row in 0..h {
        out.data[row * w * 4..][..w * 4].copy_from_slice(&p.data[((y + row) * p.width + x) * 4..][..w * 4]);
    }
    out
}
