//! Farbwahl: Farbkreis, Sättigung, Helligkeit, Deckkraft, HEX-Feld und Pipette.
use crate::win::access::Role;
use super::kit::{Event, Field, FieldLook, GLOW, Id, Ui};
use super::look::{look, rim};
use crate::core::color::ColorValue;
use crate::core::loc::t;
use crate::core::spring::ease;
use crate::win::gfx::{Align, BLACK, Font, Icon, Paint, Pixels, Rect, Rgba, Surface, WHITE};
use crate::win::run::{self, Window};
use crate::win::sys;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WHEEL: Id = ("farbkreis", 0);
pub const HEX: Id = ("hex", 0);
pub const SATURATION: Id = ("saettigung", 0);
pub const BRIGHTNESS: Id = ("helligkeit", 0);
pub const OPACITY: Id = ("deckkraft", 0);
/// Höhe des Inhalts samt Rahmen
pub const HEIGHT: f64 = 26. + 144. + 4. + 16.;
const SMALL: Font = Font::ui(12.);

pub struct ColorPanel {
    hue: Cell<f64>,
    pub saturation: Cell<f64>,
    pub brightness: Cell<f64>,
    opacity: Option<Cell<f64>>,
    hex: RefCell<String>,
    field: Rc<Field>,
    edited: Box<dyn Fn()>,
    cancel: Box<dyn Fn()>,
}
impl ColorPanel {
    pub fn new(initial: &str, opacity: Option<f64>, edited: impl Fn() + 'static, cancel: impl Fn() + 'static) -> Rc<Self> {
        let hex = ColorValue::normalize(initial);
        let (h, s, v) = ColorValue::parse(&hex).unwrap_or(ColorValue::new(0, 0, 0)).to_hsv();
        Rc::new(Self { hue: Cell::new(h), saturation: Cell::new(s), brightness: Cell::new(v), opacity: opacity.map(Cell::new), field: Field::new(&hex, 7), hex: RefCell::new(hex), edited: Box::new(edited), cancel: Box::new(cancel) })
    }
    pub fn hex(&self) -> String {
        self.hex.borrow().clone()
    }
    pub fn opacity(&self) -> f64 {
        self.opacity.as_ref().map_or(1., Cell::get)
    }
    pub fn valid(&self) -> bool {
        ColorValue::parse(&self.field.get()).is_some()
    }
    fn from_wheel(&self) {
        let hex = ColorValue::from_hsv(self.hue.get(), self.saturation.get(), self.brightness.get()).hex();
        self.field.set(&hex);
        *self.hex.borrow_mut() = hex;
        (self.edited)();
    }
    fn from_field(&self) {
        if let Some(c) = ColorValue::parse(&self.field.get()) {
            let (h, s, v) = c.to_hsv();
            self.hue.set(h);
            self.saturation.set(s);
            self.brightness.set(v);
            *self.hex.borrow_mut() = c.hex();
        }
        (self.edited)();
    }
    /// Übernimmt eine HEX-Farbe wie eingetippt.
    pub fn enter(&self, hex: &str) {
        self.field.set(hex);
        self.from_field();
    }
    fn select(&self, x: f64, y: f64, r: Rect) {
        let (dx, dy) = (x - r.center().0, y - r.center().1);
        self.hue.set(((-dy).atan2(dx).to_degrees() - 90. + 360.) % 360.);
        self.saturation.set((dx.hypot(dy) / (r.width / 2. - 4.)).clamp(0., 1.));
        self.from_wheel();
    }
    /// Zeichnet die Fläche; ist sie höher als ihr Inhalt, läuft sie unten weich aus.
    pub fn draw(self: &Rc<Self>, u: &Ui, r: Rect) {
        let l = look();
        let solid = Rgba::argb(0xFF000000);
        let mask = (r.height > HEIGHT + 12.).then(|| Paint::linear((0., 0.), (0., 1.), &[(0., solid), ((HEIGHT + 6.) / r.height, solid), (((HEIGHT + 90.) / r.height).min(1.), Rgba::argb(0))]));
        u.c.layer(r, None, 1., mask.as_ref(), || {
            u.c.border(r, 14., 1., &l.control.into(), &rim());
            self.content(u, r.inset(13.));
        });
    }
    fn content(self: &Rc<Self>, u: &Ui, r: Rect) {
        let l = look();
        let c = |v: ColorValue| Rgba { a: 255, r: v.r, g: v.g, b: v.b };
        let (hue, saturation, brightness) = (self.hue.get(), self.saturation.get(), self.brightness.get());
        let y = r.y + u.text(&t("Sättigung", "Saturation"), SMALL, r.x, r.y, l.ink) + 4.;
        let fill = Paint::linear((0., 1.), (0., 0.), &[(0., c(ColorValue::from_hsv(hue, 0., brightness))), (1., c(ColorValue::from_hsv(hue, 1., brightness)))]);
        let me = self.clone();
        let set = Rc::new(move |v: f64| {
            me.saturation.set(v);
            me.from_wheel();
        });
        u.slider(SATURATION, Rect::new(r.x, y - 8., 34., 160.), Rect::new(r.x + 5., y, 24., 144.), true, (0., 1., 0.01, 0.1), saturation, None, (&fill, WHITE), "", set);
        u.named(SATURATION, &t("Sättigung", "Saturation"));
        self.wheel(u, Rect::new(r.x + 38., y, 144., 144.));

        // Rechte Spalte
        let (x, w) = (r.x + 196., r.width - 196.);
        let mut y = r.y;
        let mut row = |id: Id, name: String, value: f64, paint: (&Paint, Rgba), hint: &str, set: Rc<dyn Fn(f64)>| {
            let label = u.text(&name, SMALL, x, y, l.ink);
            let track = Rect::new(x, y + label + 4., w - 42., 24.);
            let shown = u.slider(id, Rect::new(x, y, w, label + 28.), track, false, (0., 1., 0.01, 0.1), value, None, paint, hint, set);
            u.named(id, &if id == OPACITY { t("Deckkraft der Steuerelemente", "Control opacity") } else { name.clone() });
            u.label(&sys::percent(shown), SMALL, Rect::new(x + w - 42., track.y, 42., 24.), Align::Right, l.ink);
            y += label + 28. + 10.;
        };
        let light = Paint::linear((0., 0.), (1., 0.), &[(0., BLACK), (1., c(ColorValue::from_hsv(hue, saturation, 1.)))]);
        let me = self.clone();
        row(BRIGHTNESS, t("Helligkeit", "Brightness"), brightness, (&light, Rgba::argb(0)), "", Rc::new(move |v| {
            me.brightness.set(v);
            me.from_wheel();
        }));
        if let Some(o) = &self.opacity {
            let me = self.clone();
            row(OPACITY, t("Deckkraft", "Opacity"), o.get(), (&l.line.into(), l.accent), &t("Deckkraft der Steuerelement-Hintergründe. Helligkeit und Text bleiben unabhängig.", "Opacity of control backgrounds. Brightness and text stay independent."), Rc::new(move |v| {
                if let Some(o) = &me.opacity {
                    o.set(v);
                }
                (me.edited)();
            }));
        }
        y += u.text("HEX", SMALL, x, y, l.ink) + 4.;
        let fill = Rgba::parse(&self.hex.borrow());
        let light = (0.2126 * fill.r as f64 + 0.7152 * fill.g as f64 + 0.0722 * fill.b as f64) / 255. > 0.55;
        let style = FieldLook { font: Font::bold(13.), pad: (8., 6.), fill, line: fill, ink: if light { BLACK } else { WHITE }, glow: GLOW, radius: 0. };
        let hint = if self.valid() { t("HEX-Farbe", "HEX color") } else { t("Bitte sechs Hex-Ziffern eingeben, zum Beispiel #7B6BFF.", "Enter six hex digits, for example #7B6BFF.") };
        let me = self.clone();
        self.field.draw(u, HEX, Rect::new(x, y, w - 80., 34.), &style, &hint, move || me.from_field());
        u.named(HEX, &t("HEX-Farbe, sechs Stellen", "HEX color, six digits"));
        // Symbolknöpfe wachsen unter der Maus; das Kreuz wird zusätzlich rot und kräftiger.
        let me = self.clone();
        let icon = |id: Id, glyph: char, at: f64, danger: bool, hint: String, act: Box<dyn Fn()>| {
            let r = Rect::new(at, y, 34., 34.);
            let on = u.over(id);
            let swell = u.swell(id, on, 1.2);
            let glow = if danger { u.toward(id, "glut", if on { 1. } else { 0. }, 180., 300., ease::linear) } else { 0. };
            u.shape(glyph, 16., r.center(), swell, 0., l.ink.mix(Rgba::argb(0xFFE03A3A), glow), if danger { 0.1 + 0.9 * glow } else { 0. });
            u.click(id, r, &hint, act);
        };
        icon(("pipette", 0), '\u{EF3C}', x + w - 74., false, t("Farbe vom Bildschirm aufnehmen", "Pick a color from the screen"), Box::new(move || Dropper::show(me.clone())));
        let me = self.clone();
        icon(("verwerfen", 0), '\u{E711}', x + w - 34., true, t("Farbänderung verwerfen · Esc", "Discard color change · Esc"), Box::new(move || (me.cancel)()));
    }
    fn wheel(self: &Rc<Self>, u: &Ui, r: Rect) {
        thread_local!(static WHEEL_PICTURE: RefCell<Option<Rc<Icon>>> = const { RefCell::new(None) });
        let picture = WHEEL_PICTURE.with(|w| w.borrow_mut().get_or_insert_with(|| Rc::new(Icon::new(wheel_picture()))).clone());
        u.c.icon(&picture, r.inset(4.), 1.);
        let radius = (r.width / 2. - 4.) * self.saturation.get();
        let angle = (self.hue.get() + 90.).to_radians();
        let (x, y) = (r.center().0 + radius * angle.cos(), r.center().1 - radius * angle.sin());
        u.c.circle(x, y, 9.5, Rgba::argb(0), Rgba::argb(0x5528143C), 5.);
        u.c.circle(x, y, 8.25, Rgba::argb(0), WHITE, 2.5);
        let me = self.clone();
        u.hit(WHEEL, r, "", IDC_CROSS, true, move |e| {
            let step = if sys::key(VK_SHIFT) { 10. } else { 1. };
            match e {
                Event::Down(x, y) | Event::Drag(x, y) => {
                    me.select(x, y, r);
                    return true;
                }
                Event::Key(VK_LEFT) => me.hue.set((me.hue.get() - step + 360.) % 360.),
                Event::Key(VK_RIGHT) => me.hue.set((me.hue.get() + step) % 360.),
                Event::Key(VK_UP) => me.saturation.set((me.saturation.get() + step / 100.).min(1.)),
                Event::Key(VK_DOWN) => me.saturation.set((me.saturation.get() - step / 100.).max(0.)),
                _ => return false,
            }
            me.from_wheel();
            true
        });
        u.means(WHEEL, Role::Custom, &t("Farbkreis", "Color wheel"));
    }
}
fn wheel_picture() -> Pixels {
    let mut p = Pixels::new(256, 256);
    for y in 0..256 {
        for x in 0..256 {
            let (dx, dy) = ((x as f64 - 127.5) / 127., (y as f64 - 127.5) / 127.);
            let s = dx.hypot(dy);
            if s > 1. {
                continue;
            }
            let c = ColorValue::from_hsv(((-dy).atan2(dx).to_degrees() - 90. + 360.) % 360., s, 1.);
            p.data[(y * 256 + x) * 4..][..4].copy_from_slice(&[c.b, c.g, c.r, 255]);
        }
    }
    p
}

/// Pipette: fast unsichtbare Fläche über allen Bildschirmen; die Farbe unter dem Zeiger wird laufend gezeigt.
struct Dropper {
    panel: Rc<ColorPanel>,
    before: String,
    done: Cell<bool>,
}
impl Dropper {
    fn show(panel: Rc<ColorPanel>) {
        let d = Rc::new(Dropper { before: panel.field.get(), panel, done: Cell::new(false) });
        let h = super::menu::layered(d, "", WS_EX_TOPMOST);
        let r = sys::virtual_screen();
        let (w, height) = (r.right - r.left, r.bottom - r.top);
        // Eine Fläche mit Deckkraft 1/255 fängt die Maus, ohne sichtbar zu sein.
        let mut s = Surface::new(w, height);
        s.bytes_mut().chunks_exact_mut(4).for_each(|p| p[3] = 1);
        s.present(h, r.left, r.top, 1.);
        unsafe {
            let _ = ShowWindow(h, SW_SHOW);
            let _ = SetForegroundWindow(h);
            let _ = SetFocus(Some(h));
        }
    }
    fn sample() -> Option<String> {
        let (x, y) = sys::cursor();
        unsafe {
            let dc = GetDC(None);
            let v = GetPixel(dc, x, y).0;
            ReleaseDC(None, dc);
            (v != u32::MAX).then(|| format!("#{:02X}{:02X}{:02X}", v & 0xFF, (v >> 8) & 0xFF, (v >> 16) & 0xFF))
        }
    }
    fn finish(&self, h: HWND, hex: Option<String>) {
        if self.done.replace(true) {
            return;
        }
        self.panel.enter(hex.as_deref().unwrap_or(&self.before));
        let h = h.0 as isize;
        run::post(move || unsafe {
            let _ = DestroyWindow(HWND(h as _));
        });
    }
}
impl Window for Dropper {
    fn message(self: Rc<Self>, h: HWND, message: u32, wp: WPARAM, _: LPARAM) -> Option<LRESULT> {
        match message {
            WM_SETCURSOR => unsafe {
                SetCursor(LoadCursorW(None, IDC_CROSS).ok());
                return Some(LRESULT(1));
            },
            WM_MOUSEMOVE if !self.done.get() => {
                if let Some(hex) = Self::sample() {
                    self.panel.enter(&hex);
                }
            }
            WM_LBUTTONDOWN => self.finish(h, Self::sample()),
            WM_RBUTTONDOWN => self.finish(h, None),
            WM_KEYDOWN if wp.0 as u16 == VK_ESCAPE.0 => self.finish(h, None),
            WM_ACTIVATE if wp.0 & 0xFFFF == 0 => self.finish(h, None),
            _ => return None,
        }
        Some(LRESULT(0))
    }
}
