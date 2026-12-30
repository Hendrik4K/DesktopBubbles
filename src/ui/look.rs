//! Farben und Materialien (Klar, Matt, Milchglas, Liquid Glass) sowie einfache Zeitverläufe.
use crate::core::color::ColorValue;
use crate::core::theme::ThemePalette;
use crate::core::{BubbleGroup, BubbleSettings, Part};
use crate::win::gfx::{BLACK, CLEAR, Paint, Rgba, WHITE};
use crate::win::{glass, sys};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;
use windows::Win32::Graphics::Gdi::*;

#[derive(Clone, Debug)]
pub struct Look {
    pub dark: bool,
    pub contrast: bool,
    pub ink: Rgba,
    pub muted: Rgba,
    pub surface: Rgba,
    pub control: Rgba,
    pub hover: Rgba,
    pub line: Rgba,
    pub accent: Rgba,
    basis: Rgba,
}
thread_local! {
    static LOOK: RefCell<Rc<Look>> = RefCell::new(Rc::new(Look { dark: false, contrast: false, ink: BLACK, muted: BLACK, surface: WHITE, control: WHITE, hover: WHITE, line: BLACK, accent: BLACK, basis: WHITE }));
}
pub fn look() -> Rc<Look> {
    LOOK.with(|l| l.borrow().clone())
}
pub fn apply(s: &BubbleSettings, draft: Option<&str>, opacity_draft: Option<f64>) {
    let dark = s.theme == "Dark" || (s.theme == "System" && sys::apps_dark());
    let p = ThemePalette::create(s, dark, draft, opacity_draft);
    let c = Rgba::parse;
    let mut l = Look { dark, contrast: sys::high_contrast(), ink: c(&p.ink), muted: c(&p.muted), surface: c(&p.surface), control: c(&p.control_fill), hover: c(&p.hover_fill), line: c(&p.line), accent: c(&s.app_color), basis: c(&p.material_basis) };
    if l.contrast {
        let (text, window) = (sys::system_color(COLOR_WINDOWTEXT), sys::system_color(COLOR_WINDOW));
        l = Look { ink: text, muted: text, surface: window, control: window, hover: sys::system_color(COLOR_HIGHLIGHT), line: text, accent: sys::system_color(COLOR_HOTLIGHT), ..l };
    }
    LOOK.with(|x| *x.borrow_mut() = Rc::new(l));
}
/// Vorschau der Akzentfarbe
pub fn set_accent(hex: &str) {
    if !look().contrast && ColorValue::parse(hex).is_some() {
        LOOK.with(|l| {
            let next = Look { accent: Rgba::parse(hex), ..(**l.borrow()).clone() };
            *l.borrow_mut() = Rc::new(next);
        });
    }
}

fn matte(s: &BubbleSettings, part: Part) -> bool {
    s.style(part).glass > MATTE
}
/// Ab hier gilt Glas als matt.
pub const MATTE: f64 = 0.65;
pub fn app_glass(s: &BubbleSettings) -> Paint {
    material(look().basis, s.app_opacity, matte(s, Part::Bubble))
}
/// Glasfläche eines Teils in einer bestimmten Farbe
pub fn part_glass(s: &BubbleSettings, part: Part, color: &str) -> Paint {
    if part == Part::Folder && s.frosted() { frost(s.folder_opacity()) } else { material(tint(color), s.opacity_of(part).clamp(0., 0.95), matte(s, part)) }
}
pub fn bubble_glass(s: &BubbleSettings, g: Option<&BubbleGroup>) -> Paint {
    part_glass(s, Part::Bubble, &s.color(g))
}
pub fn folder_glass(s: &BubbleSettings, g: Option<&BubbleGroup>) -> Paint {
    part_glass(s, Part::Folder, &s.color_of(Part::Folder, g))
}
fn tint(hex: &str) -> Rgba {
    ColorValue::parse(hex).map_or(BLACK, |c| Rgba { a: 255, r: c.r, g: c.g, b: c.b })
}
fn frost(opacity: f64) -> Paint {
    let l = look();
    if l.contrast {
        return sys::system_color(COLOR_WINDOW).into();
    }
    if opacity <= 0. {
        return Paint::NONE;
    }
    let a = (255. * opacity.clamp(0., 1.)).round_ties_even() as u8;
    let c = |r, g, b| Rgba { a, r, g, b };
    let (top, bottom) = if l.dark { (c(54, 62, 72), c(29, 35, 43)) } else { (c(255, 255, 255), c(230, 237, 242)) };
    Paint::linear((0., 0.), (0., 1.), &[(0., top), (1., bottom)])
}
fn material(rgb: Rgba, opacity: f64, matte: bool) -> Paint {
    let l = look();
    if l.contrast {
        return sys::system_color(COLOR_WINDOW).into();
    }
    if opacity <= 0. {
        return Paint::NONE;
    }
    let amount = if matte { 0.12 } else { 0.48 };
    let alpha = opacity * if matte { 1. } else { 0.48 };
    let blend = |basis: u8, c: u8| (basis as f64 * (1. - amount) + c as f64 * amount) as u8;
    let color = Rgba { a: (255. * alpha) as u8, r: blend(l.basis.r, rgb.r), g: blend(l.basis.g, rgb.g), b: blend(l.basis.b, rgb.b) };
    let lift = |c: Rgba, a: u8, by: u8| Rgba { a, r: c.r.saturating_add(by), g: c.g.saturating_add(by), b: c.b.saturating_add(by) };
    let white = lift(color, color.a, 12);
    let reflection = lift(color, (255. * opacity).min(color.a as f64 * if matte { 1. } else { 1.35 }) as u8, 30);
    Paint::linear((0., 0.), (0.65, 1.), &[(0., reflection), (0.16, white), (0.58, color), (1., white)])
}
pub fn rim() -> Paint {
    if look().contrast {
        return sys::system_color(COLOR_WINDOWTEXT).into();
    }
    Paint::linear((0., 0.), (1., 1.), &[(0., Rgba::argb(0xDCFFFFFF)), (0.45, Rgba::argb(0x28CCEBF5)), (1., Rgba::argb(0x6EFFFFFF))])
}
/// Rand eines Teils; ganz durchsichtig verschwindet auch er.
pub fn part_rim(s: &BubbleSettings, part: Part) -> Paint {
    if !look().contrast && s.opacity_of(part) <= 0. { Paint::NONE } else { rim() }
}
pub fn bubble_rim(s: &BubbleSettings) -> Paint {
    part_rim(s, Part::Bubble)
}
pub fn liquid(s: &BubbleSettings, part: Part, g: Option<&BubbleGroup>, radius: f64, scale: f64) -> glass::Options {
    liquid_in(s, part, &s.color_of(part, g), radius, scale)
}
pub fn liquid_in(s: &BubbleSettings, part: Part, color: &str, radius: f64, scale: f64) -> glass::Options {
    let dark = look().dark;
    glass::Options { radius, scale, dark, tint: tint(color), tint_amount: if dark { 0.1 } else { 0.08 }, strength: s.style(part).strength }
}
pub fn animations(s: &BubbleSettings) -> bool {
    s.animations && sys::system_animations()
}

// ---------------------------------------------------------------- Zeit
thread_local! {
    static START: Instant = Instant::now();
    static FIXED: Cell<Option<f64>> = const { Cell::new(None) };
}
/// Sekunden seit Programmstart
pub fn now() -> f64 {
    FIXED.with(Cell::get).unwrap_or_else(|| START.with(|s| s.elapsed().as_secs_f64()))
}
/// Hält die Zeit für reproduzierbare Bilder an.
pub fn freeze(at: Option<f64>) {
    FIXED.with(|f| f.set(at));
}
/// Verlauf von einem Wert zum nächsten
#[derive(Clone, Copy, Debug)]
pub struct Tween {
    from: f64,
    pub to: f64,
    start: f64,
    seconds: f64,
    ease: fn(f64) -> f64,
}
impl Tween {
    pub fn still(v: f64) -> Self {
        Self { from: v, to: v, start: 0., seconds: 0., ease: crate::core::spring::ease::linear }
    }
    pub fn new(from: f64, to: f64, ms: f64, ease: fn(f64) -> f64) -> Self {
        Self { from, to, start: now(), seconds: ms / 1000., ease }
    }
    pub fn delayed(self, ms: f64) -> Self {
        Self { start: self.start + ms / 1000., ..self }
    }
    pub fn value(&self) -> f64 {
        if self.done() {
            return self.to;
        }
        let t = ((now() - self.start) / self.seconds).clamp(0., 1.);
        self.from + (self.to - self.from) * (self.ease)(t)
    }
    pub fn done(&self) -> bool {
        self.seconds <= 0. || now() - self.start >= self.seconds
    }
    /// Neues Ziel vom jetzigen Stand aus
    pub fn aim(&mut self, to: f64, ms: f64, ease: fn(f64) -> f64) {
        if self.to != to {
            *self = Self::new(self.value(), to, ms, ease);
        }
    }
}
pub const NONE: Rgba = CLEAR;
