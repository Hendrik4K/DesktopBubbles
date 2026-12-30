//! Zeichnen ohne Grafikkarte: Direct2D in Software auf eine 32-Bit-Fläche mit Alphakanal.
use std::mem::ManuallyDrop;
use crate::core::text::wide;
use std::cell::{OnceCell, RefCell};
use std::rc::Rc;
use windows::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};
use windows::core::{Interface, PCWSTR, w};
use windows_numerics::{Matrix3x2, Vector2};

pub use crate::core::PixelRect as Rect;
impl Rect {
    pub fn inset(self, d: f64) -> Self {
        Self::new(self.x + d, self.y + d, (self.width - 2. * d).max(0.), (self.height - 2. * d).max(0.))
    }
    pub fn shift(self, dx: f64, dy: f64) -> Self {
        Self::new(self.x + dx, self.y + dy, self.width, self.height)
    }
    pub fn center(self) -> (f64, f64) {
        (self.x + self.width / 2., self.y + self.height / 2.)
    }
    pub fn intersect(self, o: Rect) -> Rect {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        Rect::new(x, y, (self.right().min(o.right()) - x).max(0.), (self.bottom().min(o.bottom()) - y).max(0.))
    }
    fn d2d(self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x as f32, top: self.y as f32, right: self.right() as f32, bottom: self.bottom() as f32 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rgba {
    pub a: u8,
    pub r: u8,
    pub g: u8,
    pub b: u8,
}
pub const CLEAR: Rgba = Rgba::argb(0x00FFFFFF);
pub const WHITE: Rgba = Rgba::argb(0xFFFFFFFF);
pub const BLACK: Rgba = Rgba::argb(0xFF000000);
impl Rgba {
    pub const fn argb(v: u32) -> Self {
        Self { a: (v >> 24) as u8, r: (v >> 16) as u8, g: (v >> 8) as u8, b: v as u8 }
    }
    pub fn parse(hex: &str) -> Self {
        let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
        Self::argb(if hex.len() <= 7 { v | 0xFF000000 } else { v })
    }
    /// Zusätzliche Deckkraft
    pub fn fade(self, opacity: f64) -> Self {
        Self { a: (self.a as f64 * opacity.clamp(0., 1.)).round() as u8, ..self }
    }
    pub fn mix(self, o: Self, t: f64) -> Self {
        let one = |a: u8, b: u8| (a as f64 + (b as f64 - a as f64) * t).round().clamp(0., 255.) as u8;
        Self { a: one(self.a, o.a), r: one(self.r, o.r), g: one(self.g, o.g), b: one(self.b, o.b) }
    }
    fn d2d(self) -> D2D1_COLOR_F {
        D2D1_COLOR_F { r: self.r as f32 / 255., g: self.g as f32 / 255., b: self.b as f32 / 255., a: self.a as f32 / 255. }
    }
}

/// Füllung; Verläufe sind relativ zur gefüllten Fläche angegeben.
#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    Solid(Rgba),
    Linear { from: (f64, f64), to: (f64, f64), stops: Rc<[(f64, Rgba)]> },
}
impl Paint {
    pub const NONE: Paint = Paint::Solid(CLEAR);
    pub fn is_none(&self) -> bool {
        matches!(self, Paint::Solid(c) if c.a == 0)
    }
    pub fn linear(from: (f64, f64), to: (f64, f64), stops: &[(f64, Rgba)]) -> Self {
        Paint::Linear { from, to, stops: stops.into() }
    }
}
impl From<Rgba> for Paint {
    fn from(c: Rgba) -> Self {
        Paint::Solid(c)
    }
}

/// Bild mit vormultipliziertem Alpha, Reihenfolge BGRA
#[derive(Clone, Default)]
pub struct Pixels {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}
impl Pixels {
    pub fn new(width: usize, height: usize) -> Self {
        Self { width, height, data: vec![0; width * height * 4] }
    }
    pub fn row(&self, y: usize) -> &[u8] {
        &self.data[y * self.width * 4..(y + 1) * self.width * 4]
    }
    /// Verkleinern über Flächenmittel, damit feine Symbole nicht flimmern.
    pub fn resized(&self, w: usize, h: usize) -> Pixels {
        let (w, h) = (w.max(1), h.max(1));
        if w == self.width && h == self.height || self.width == 0 || self.height == 0 {
            return self.clone();
        }
        // Gewichte je Zielspalte bzw. Zielzeile
        fn weights(from: usize, to: usize) -> Vec<(usize, Vec<f32>)> {
            let scale = from as f64 / to as f64;
            (0..to)
                .map(|i| {
                    if scale <= 1. {
                        let c = ((i as f64 + 0.5) * scale - 0.5).clamp(0., from as f64 - 1.);
                        let a = c.floor() as usize;
                        let f = (c - a as f64) as f32;
                        return if a + 1 < from { (a, vec![1. - f, f]) } else { (a, vec![1.]) };
                    }
                    let (s, e) = (i as f64 * scale, (i as f64 + 1.) * scale);
                    let (a, b) = (s.floor() as usize, (e.ceil() as usize).min(from));
                    (a, (a..b).map(|k| ((e.min(k as f64 + 1.) - s.max(k as f64)) / scale) as f32).collect())
                })
                .collect()
        }
        let (cols, rows) = (weights(self.width, w), weights(self.height, h));
        let mut middle = vec![0f32; w * self.height * 4];
        for y in 0..self.height {
            let row = self.row(y);
            for (x, (start, ws)) in cols.iter().enumerate() {
                let out = &mut middle[(y * w + x) * 4..][..4];
                for (k, f) in ws.iter().enumerate() {
                    let p = &row[(start + k) * 4..][..4];
                    for c in 0..4 {
                        out[c] += p[c] as f32 * f;
                    }
                }
            }
        }
        let mut out = Pixels::new(w, h);
        for (y, (start, ws)) in rows.iter().enumerate() {
            for x in 0..w {
                let mut sum = [0f32; 4];
                for (k, f) in ws.iter().enumerate() {
                    let p = &middle[((start + k) * w + x) * 4..][..4];
                    for c in 0..4 {
                        sum[c] += p[c] * f;
                    }
                }
                for c in 0..4 {
                    out.data[(y * w + x) * 4 + c] = (sum[c] + 0.5) as u8;
                }
            }
        }
        out
    }
}

/// Symbol in voller Größe samt halbierten Stufen. Zu stark auf einmal verkleinert zerreißen feine Linien, aus
/// einer zu knappen Vorlage werden sie weich. Deshalb hat die Vorlage immer etwas Reserve.
pub struct Icon {
    full: Pixels,
    halves: OnceCell<Vec<Pixels>>,
}
impl Icon {
    pub fn new(source: Pixels) -> Self {
        Self { full: source, halves: OnceCell::new() }
    }
    pub fn aspect(&self) -> f64 {
        self.full.width as f64 / self.full.height.max(1) as f64
    }
    /// Kleinste Stufe mit genug Reserve für `width` Bildpunkte
    pub fn step(&self, width: f64) -> &Pixels {
        const RESERVE: f64 = 1.5;
        let width = width * RESERVE;
        if width * 2. > self.full.width as f64 {
            return &self.full;
        }
        let halves = self.halves.get_or_init(|| {
            let mut list: Vec<Pixels> = vec![];
            loop {
                let last = list.last().unwrap_or(&self.full);
                if last.width.min(last.height) < 24 {
                    return list;
                }
                let next = last.resized(last.width / 2, last.height / 2);
                list.push(next);
            }
        });
        halves.iter().rev().find(|p| p.width as f64 >= width).unwrap_or(&self.full)
    }
}

struct Gfx {
    d2d: ID2D1Factory,
    dwrite: IDWriteFactory,
    params: IDWriteRenderingParams,
    round: ID2D1StrokeStyle,
}
thread_local! {
    // Bleibt bis zum Prozessende: Beim Abbau laufen die Hilfsthreads von Direct2D nicht mehr,
    // eine Freigabe scheitert dann und das Programm endet mit einem Fehlercode.
    static GFX: ManuallyDrop<Gfx> = unsafe {
        let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).expect("Direct2D");
        let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).expect("DirectWrite");
        let base = dwrite.CreateRenderingParams().expect("DirectWrite");
        let params = dwrite
            .CreateCustomRenderingParams(base.GetGamma(), base.GetEnhancedContrast(), 0., DWRITE_PIXEL_GEOMETRY_FLAT, DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC)
            .unwrap_or(base);
        let round = d2d.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_FLAT, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 10., dashStyle: D2D1_DASH_STYLE_SOLID, dashOffset: 0. }, None).expect("Direct2D");
        ManuallyDrop::new(Gfx { d2d, dwrite, params, round })
    };
}

// ---------------------------------------------------------------- Text
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}
#[derive(Clone, Copy, Debug)]
pub struct Font {
    pub family: &'static str,
    pub size: f64,
    pub weight: i32,
}
pub const UI: &str = "Segoe UI";
pub const ICONS: &str = "Segoe Fluent Icons";
impl Font {
    pub const fn ui(size: f64) -> Self {
        Self { family: UI, size, weight: 400 }
    }
    pub const fn bold(size: f64) -> Self {
        Self { family: UI, size, weight: 600 }
    }
    pub const fn weight(self, weight: i32) -> Self {
        Self { weight, ..self }
    }
    pub const fn icon(size: f64) -> Self {
        Self { family: ICONS, size, weight: 400 }
    }
}
#[derive(Clone)]
pub struct Text {
    layout: IDWriteTextLayout,
    pub width: f64,
    pub height: f64,
    pub lines: u32,
}
impl Text {
    pub fn new(text: &str, font: Font, max_width: f64) -> Self {
        Self::build(text, font, max_width, Align::Left, true, false)
    }
    pub fn line(text: &str, font: Font) -> Self {
        Self::build(text, font, 1e6, Align::Left, false, false)
    }
    pub fn trimmed(text: &str, font: Font, max_width: f64) -> Self {
        Self::build(text, font, max_width, Align::Left, false, true)
    }
    pub fn build(text: &str, font: Font, max_width: f64, align: Align, wrap: bool, trim: bool) -> Self {
        GFX.with(|g| unsafe {
            let family = wide(font.family);
            let format = g.dwrite.CreateTextFormat(PCWSTR(family.as_ptr()), None, DWRITE_FONT_WEIGHT(font.weight), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, font.size as f32, w!("de-de")).expect("Schrift");
            let _ = format.SetWordWrapping(if wrap { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP });
            let _ = format.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            if trim && let Ok(sign) = g.dwrite.CreateEllipsisTrimmingSign(&format) {
                let _ = format.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &sign);
            }
            let units: Vec<u16> = text.encode_utf16().collect();
            let layout = g.dwrite.CreateTextLayout(&units, &format, max_width.max(0.) as f32, 1e6).expect("Textsatz");
            let mut m = DWRITE_TEXT_METRICS::default();
            let _ = layout.GetMetrics(&mut m);
            Self { layout, width: m.widthIncludingTrailingWhitespace as f64, height: m.height as f64, lines: m.lineCount }
        })
    }
    /// Zeichenstelle (UTF-16) am Punkt
    pub fn index_at(&self, x: f64, y: f64) -> usize {
        let (mut trailing, mut inside) = (Default::default(), Default::default());
        let mut m = DWRITE_HIT_TEST_METRICS::default();
        unsafe {
            let _ = self.layout.HitTestPoint(x as f32, y as f32, &mut trailing, &mut inside, &mut m);
        }
        (m.textPosition + if trailing.as_bool() { m.length } else { 0 }) as usize
    }
    pub fn caret(&self, index: usize) -> (f64, f64) {
        let (mut x, mut y) = (0f32, 0f32);
        let mut m = DWRITE_HIT_TEST_METRICS::default();
        unsafe {
            let _ = self.layout.HitTestTextPosition(index as u32, false, &mut x, &mut y, &mut m);
        }
        (x as f64, y as f64)
    }
}

// ---------------------------------------------------------------- Formen
#[derive(Clone)]
pub struct Shape(ID2D1Geometry);
pub fn v(x: f64, y: f64) -> Vector2 {
    Vector2 { X: x as f32, Y: y as f32 }
}
impl Shape {
    fn path(build: impl FnOnce(&ID2D1GeometrySink)) -> Self {
        GFX.with(|g| unsafe {
            let p = g.d2d.CreatePathGeometry().expect("Form");
            let sink = p.Open().expect("Form");
            build(&sink);
            let _ = sink.Close();
            Shape(p.cast().expect("Form"))
        })
    }
    pub fn polyline(points: &[(f64, f64)], closed: bool) -> Self {
        Self::path(|s| unsafe {
            s.BeginFigure(v(points[0].0, points[0].1), if closed { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
            for p in &points[1..] {
                s.AddLine(v(p.0, p.1));
            }
            s.EndFigure(if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
        })
    }
    /// Kreisbogen, Winkel in Grad ab 12 Uhr im Uhrzeigersinn
    pub fn arc(cx: f64, cy: f64, radius: f64, start: f64, sweep: f64) -> Self {
        let at = |deg: f64| v(cx + radius * deg.to_radians().sin(), cy - radius * deg.to_radians().cos());
        Self::path(|s| unsafe {
            s.BeginFigure(at(start), D2D1_FIGURE_BEGIN_HOLLOW);
            for half in 1..=2 {
                s.AddArc(&D2D1_ARC_SEGMENT { point: at(start + sweep * half as f64 / 2.), size: D2D_SIZE_F { width: radius as f32, height: radius as f32 }, rotationAngle: 0., sweepDirection: if sweep >= 0. { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE }, arcSize: D2D1_ARC_SIZE_SMALL });
            }
            s.EndFigure(D2D1_FIGURE_END_OPEN);
        })
    }
    /// Rechteck mit eigenen Radien je Ecke: oben links, oben rechts, unten rechts, unten links
    pub fn corners(r: Rect, radii: [f64; 4], open_top: bool) -> Self {
        let limit = r.width.min(r.height) / 2.;
        let q = radii.map(|x| x.clamp(0., limit));
        let corner = |s: &ID2D1GeometrySink, x: f64, y: f64, radius: f64| unsafe {
            if radius > 0. {
                s.AddArc(&D2D1_ARC_SEGMENT { point: v(x, y), size: D2D_SIZE_F { width: radius as f32, height: radius as f32 }, rotationAngle: 0., sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE, arcSize: D2D1_ARC_SIZE_SMALL });
            }
        };
        Self::path(|s| unsafe {
            if open_top {
                s.BeginFigure(v(r.right(), r.y), D2D1_FIGURE_BEGIN_FILLED);
            } else {
                s.BeginFigure(v(r.x, r.y + q[0]), D2D1_FIGURE_BEGIN_FILLED);
                corner(s, r.x + q[0], r.y, q[0]);
                s.AddLine(v(r.right() - q[1], r.y));
                corner(s, r.right(), r.y + q[1], q[1]);
            }
            s.AddLine(v(r.right(), r.bottom() - q[2]));
            corner(s, r.right() - q[2], r.bottom(), q[2]);
            s.AddLine(v(r.x + q[3], r.bottom()));
            corner(s, r.x, r.bottom() - q[3], q[3]);
            if open_top {
                s.AddLine(v(r.x, r.y));
            }
            s.EndFigure(if open_top { D2D1_FIGURE_END_OPEN } else { D2D1_FIGURE_END_CLOSED });
        })
    }
    /// Weiche Linie durch alle Punkte (Catmull-Rom als Bézierkurven)
    pub fn smooth(points: &[(f64, f64)], tension: f64) -> Self {
        Self::path(|s| unsafe {
            s.BeginFigure(v(points[0].0, points[0].1), D2D1_FIGURE_BEGIN_HOLLOW);
            let at = |i: isize| points[i.clamp(0, points.len() as isize - 1) as usize];
            for i in 0..points.len() as isize - 1 {
                let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
                s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v(b.0 + (c.0 - a.0) * tension, b.1 + (c.1 - a.1) * tension), point2: v(c.0 - (d.0 - b.0) * tension, c.1 - (d.1 - b.1) * tension), point3: v(c.0, c.1) });
            }
            s.EndFigure(D2D1_FIGURE_END_OPEN);
        })
    }
    /// Umriss eines Schriftzeichens, Ursprung auf der Grundlinie
    fn outline(family: &str, weight: i32, letter: char, size: f64) -> Option<ID2D1PathGeometry> {
        GFX.with(|g| unsafe {
            let mut fonts = None;
            g.dwrite.GetSystemFontCollection(&mut fonts, false).ok()?;
            let fonts = fonts?;
            let (mut index, mut found) = (0, Default::default());
            fonts.FindFamilyName(PCWSTR(wide(family).as_ptr()), &mut index, &mut found).ok()?;
            if !found.as_bool() {
                return None;
            }
            let face = fonts.GetFontFamily(index).ok()?.GetFirstMatchingFont(DWRITE_FONT_WEIGHT(weight), DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL).ok()?.CreateFontFace().ok()?;
            let mut id = 0u16;
            face.GetGlyphIndices(&(letter as u32), 1, &mut id).ok()?;
            let p = g.d2d.CreatePathGeometry().ok()?;
            let sink = p.Open().ok()?;
            let simple: ID2D1SimplifiedGeometrySink = sink.cast().ok()?;
            face.GetGlyphRunOutline(size as f32, &id, None, None, 1, false, false, &simple).ok()?;
            sink.Close().ok()?;
            Some(p)
        })
    }
    /// Buchstabe als Form, Ursprung auf der Grundlinie
    pub fn letter(letter: char, font: Font) -> Option<Self> {
        Some(Shape(Self::outline(font.family, font.weight, letter, font.size)?.cast().ok()?))
    }
    /// Umriss eines Symbolzeichens, auf seine Tinte zugeschnitten
    pub fn glyph(glyph: char, size: f64) -> (Self, f64, f64) {
        let outline = [ICONS, "Segoe MDL2 Assets"].iter().find_map(|name| {
            let p = Self::outline(name, 400, glyph, size)?;
            GFX.with(|g| unsafe {
                let b = p.GetBounds(None).ok()?;
                let moved = g.d2d.CreateTransformedGeometry(&p, &Matrix3x2::translation(-b.left, -b.top)).ok()?;
                Some((Shape(moved.cast().ok()?), (b.right - b.left) as f64, (b.bottom - b.top) as f64))
            })
        });
        outline.unwrap_or_else(|| (Self::polyline(&[(0., 0.), (0., 0.)], false), size, size))
    }
}

// ---------------------------------------------------------------- Fläche
/// 32-Bit-Fläche samt Gerätekontext und Zeichenziel
pub struct Surface {
    pub width: i32,
    pub height: i32,
    pub dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
    target: ID2D1DCRenderTarget,
}
impl Surface {
    pub fn new(width: i32, height: i32) -> Self {
        let (width, height) = (width.max(1), height.max(1));
        unsafe {
            let dc = CreateCompatibleDC(None);
            let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: width, biHeight: -height, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).expect("Zeichenfläche");
            let previous = SelectObject(dc, bitmap.into());
            let target = GFX.with(|g| {
                g.d2d
                    .CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                        r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                        dpiX: 96.,
                        dpiY: 96.,
                        ..Default::default()
                    })
                    .expect("Zeichenziel")
            });
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            GFX.with(|g| target.SetTextRenderingParams(&g.params));
            Self { width, height, dc, bitmap, previous, bits: bits.cast(), target }
        }
    }
    pub fn bytes(&self) -> &[u8] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts(self.bits, (self.width * self.height * 4) as usize)
        }
    }
    pub fn bytes_mut(&mut self) -> &mut [u8] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.width * self.height * 4) as usize)
        }
    }
    pub fn pixels(&self) -> Pixels {
        Pixels { width: self.width as usize, height: self.height as usize, data: self.bytes().to_vec() }
    }
    /// Zeichnet in geräteunabhängigen Einheiten; `scale` ist die Bildschirmskalierung.
    pub fn draw(&self, scale: f64, clear: bool, body: impl FnOnce(&Canvas)) {
        unsafe {
            let area = RECT { left: 0, top: 0, right: self.width, bottom: self.height };
            if self.target.BindDC(self.dc, &area).is_err() {
                return;
            }
            self.target.BeginDraw();
            let base = Matrix3x2::scale(scale as f32, scale as f32);
            self.target.SetTransform(&base);
            if clear {
                self.target.Clear(Some(&D2D1_COLOR_F::default()));
            }
            let canvas = Canvas { target: &self.target, transform: RefCell::new(base) };
            body(&canvas);
            let _ = self.target.EndDraw(None, None);
        }
    }
    /// Gibt die Fläche mit Alphakanal an ein Ebenenfenster.
    pub fn present(&self, window: HWND, x: i32, y: i32, opacity: f64) {
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: (opacity.clamp(0., 1.) * 255.).round() as u8, AlphaFormat: AC_SRC_ALPHA as u8 };
        unsafe {
            let _ = UpdateLayeredWindow(window, None, Some(&POINT { x, y }), Some(&SIZE { cx: self.width, cy: self.height }), Some(self.dc), Some(&POINT::default()), Default::default(), Some(&blend), ULW_ALPHA);
        }
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

pub struct Canvas<'a> {
    target: &'a ID2D1DCRenderTarget,
    transform: RefCell<Matrix3x2>,
}
fn rounded(r: Rect, radius: f64) -> D2D1_ROUNDED_RECT {
    let radius = radius.clamp(0., r.width.min(r.height).max(0.) / 2.) as f32;
    D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius }
}
impl Canvas<'_> {
    fn brush(&self, paint: &Paint, bounds: Rect) -> Option<ID2D1Brush> {
        unsafe {
            match paint {
                Paint::Solid(c) if c.a == 0 => None,
                Paint::Solid(c) => self.target.CreateSolidColorBrush(&c.d2d(), None).ok()?.cast().ok(),
                Paint::Linear { from, to, stops } => {
                    let stops: Vec<_> = stops.iter().map(|(p, c)| D2D1_GRADIENT_STOP { position: *p as f32, color: c.d2d() }).collect();
                    let stops = self.target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()?;
                    let at = |p: &(f64, f64)| v(bounds.x + bounds.width * p.0, bounds.y + bounds.height * p.1);
                    self.target.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: at(from), endPoint: at(to) }, None, &stops).ok()?.cast().ok()
                }
            }
        }
    }
    pub fn fill(&self, r: Rect, radius: f64, paint: &Paint) {
        if let Some(b) = self.brush(paint, r) {
            unsafe { self.target.FillRoundedRectangle(&rounded(r, radius), &b) }
        }
    }
    /// Linie mittig auf dem Rand von `r`
    pub fn stroke(&self, r: Rect, radius: f64, thickness: f64, paint: &Paint) {
        if let Some(b) = self.brush(paint, r.inset(-thickness / 2.)) {
            unsafe { self.target.DrawRoundedRectangle(&rounded(r, radius), &b, thickness as f32, None) }
        }
    }
    /// Wie WPF-Border: Füllung innerhalb des Randes, Randlinie im äußeren Radius
    pub fn border(&self, r: Rect, radius: f64, thickness: f64, fill: &Paint, line: &Paint) {
        self.fill(r.inset(thickness), (radius - thickness / 2.).max(0.), fill);
        if thickness > 0. {
            self.stroke(r.inset(thickness / 2.), radius, thickness, line);
        }
    }
    pub fn fill_shape(&self, s: &Shape, paint: &Paint, bounds: Rect) {
        if let Some(b) = self.brush(paint, bounds) {
            unsafe { self.target.FillGeometry(&s.0, &b, None) }
        }
    }
    pub fn stroke_shape(&self, s: &Shape, thickness: f64, color: Rgba) {
        if let Some(b) = self.brush(&color.into(), Rect::default()) {
            GFX.with(|g| unsafe { self.target.DrawGeometry(&s.0, &b, thickness as f32, &g.round) });
        }
    }
    /// Gestrichelte Rundung; Strichmuster in Vielfachen der Linienstärke
    pub fn dashes(&self, r: Rect, radius: f64, thickness: f64, color: Rgba, pattern: &[f32], offset: f64) {
        if let Some(b) = self.brush(&color.into(), r) {
            GFX.with(|g| unsafe {
                let style = g.d2d.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_FLAT, endCap: D2D1_CAP_STYLE_FLAT, dashCap: D2D1_CAP_STYLE_FLAT, lineJoin: D2D1_LINE_JOIN_MITER, miterLimit: 10., dashStyle: D2D1_DASH_STYLE_CUSTOM, dashOffset: offset as f32 }, Some(pattern));
                if let Ok(style) = style {
                    self.target.DrawRoundedRectangle(&rounded(r, radius), &b, thickness as f32, &style);
                }
            });
        }
    }
    pub fn line(&self, a: (f64, f64), b: (f64, f64), thickness: f64, color: Rgba) {
        if let Some(brush) = self.brush(&color.into(), Rect::default()) {
            GFX.with(|g| unsafe { self.target.DrawLine(v(a.0, a.1), v(b.0, b.1), &brush, thickness as f32, &g.round) });
        }
    }
    pub fn circle(&self, cx: f64, cy: f64, radius: f64, fill: Rgba, line: Rgba, thickness: f64) {
        self.ellipse(Rect::new(cx - radius, cy - radius, radius * 2., radius * 2.), fill, line, thickness);
    }
    pub fn ellipse(&self, r: Rect, fill: Rgba, line: Rgba, thickness: f64) {
        let e = |r: Rect| D2D1_ELLIPSE { point: v(r.center().0, r.center().1), radiusX: (r.width / 2.) as f32, radiusY: (r.height / 2.) as f32 };
        unsafe {
            if let Some(b) = self.brush(&fill.into(), r) {
                self.target.FillEllipse(&e(r.inset(thickness / 2.)), &b);
            }
            if let Some(b) = self.brush(&line.into(), r) {
                self.target.DrawEllipse(&e(r.inset(thickness / 2.)), &b, thickness as f32, None);
            }
        }
    }
    pub fn text(&self, t: &Text, x: f64, y: f64, color: Rgba) {
        if let Some(b) = self.brush(&color.into(), Rect::default()) {
            unsafe { self.target.DrawTextLayout(v(x, y), &t.layout, &b, D2D1_DRAW_TEXT_OPTIONS_NONE) }
        }
    }
    /// Text senkrecht mittig in einer Fläche
    pub fn label(&self, text: &str, font: Font, r: Rect, align: Align, color: Rgba) {
        let t = Text::build(text, font, r.width, align, false, true);
        self.text(&t, r.x, r.y + (r.height - t.height) / 2., color);
    }
    fn upload(&self, p: &Pixels) -> Option<ID2D1Bitmap> {
        if p.width == 0 || p.height == 0 {
            return None;
        }
        unsafe {
            self.target
                .CreateBitmap(D2D_SIZE_U { width: p.width as u32, height: p.height as u32 }, Some(p.data.as_ptr().cast()), p.width as u32 * 4, &D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96., dpiY: 96. })
                .ok()
        }
    }
    pub fn image(&self, p: &Pixels, r: Rect, opacity: f64) {
        if opacity > 0. && let Some(b) = self.upload(p) {
            unsafe { self.target.DrawBitmap(&b, Some(&r.d2d()), opacity as f32, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None) }
        }
    }
    /// Bild, auf eine gerundete Fläche gestreckt
    pub fn image_round(&self, p: &Pixels, r: Rect, radius: f64, opacity: f64) {
        if opacity <= 0. {
            return;
        }
        let Some(b) = self.upload(p) else { return };
        let transform = Matrix3x2::scale((r.width / p.width as f64) as f32, (r.height / p.height as f64) as f32) * Matrix3x2::translation(r.x as f32, r.y as f32);
        unsafe {
            if let Ok(brush) = self.target.CreateBitmapBrush(&b, Some(&D2D1_BITMAP_BRUSH_PROPERTIES { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR }), Some(&D2D1_BRUSH_PROPERTIES { opacity: opacity as f32, transform })) {
                self.target.FillRoundedRectangle(&rounded(r, radius), &brush);
            }
        }
    }
    pub fn icon(&self, icon: &Icon, r: Rect, opacity: f64) {
        let m = *self.transform.borrow();
        self.image(icon.step(r.width * (m.M11 as f64).hypot(m.M12 as f64)), r, opacity);
    }
    /// Sorgfältig verkleinert und genau auf Bildpunkten
    pub fn icon_fine(&self, icon: &Icon, r: Rect) {
        let m = *self.transform.borrow();
        let (sx, sy) = (m.M11 as f64, m.M22 as f64);
        let (w, h) = ((r.width * sx).round().max(1.), (r.height * sy).round().max(1.));
        self.image(&icon.full.resized(w as usize, h as usize), Rect::new(r.x, r.y, w / sx, h / sy), 1.);
    }
    pub fn clip(&self, r: Rect, body: impl FnOnce()) {
        unsafe {
            self.target.PushAxisAlignedClip(&r.d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            body();
            self.target.PopAxisAlignedClip();
        }
    }
    /// Gemeinsame Deckkraft und Rundung für alles, was `body` zeichnet
    pub fn layer(&self, bounds: Rect, radius: Option<f64>, opacity: f64, mask: Option<&Paint>, body: impl FnOnce()) {
        let shape = radius.and_then(|r| GFX.with(|g| unsafe { g.d2d.CreateRoundedRectangleGeometry(&rounded(bounds, r)).ok()?.cast::<ID2D1Geometry>().ok() }));
        self.push(bounds, shape, opacity, mask, body)
    }
    /// Zeichnet nur innerhalb der Form.
    pub fn within(&self, shape: &Shape, bounds: Rect, body: impl FnOnce()) {
        self.push(bounds, Some(shape.0.clone()), 1., None, body)
    }
    fn push(&self, bounds: Rect, shape: Option<ID2D1Geometry>, opacity: f64, mask: Option<&Paint>, body: impl FnOnce()) {
        if opacity <= 0. {
            return;
        }
        if shape.is_none() && opacity >= 1. && mask.is_none() {
            return body();
        }
        unsafe {
            let mut p = D2D1_LAYER_PARAMETERS {
                contentBounds: bounds.d2d(),
                geometricMask: std::mem::ManuallyDrop::new(shape),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: opacity as f32,
                opacityBrush: std::mem::ManuallyDrop::new(mask.and_then(|m| self.brush(m, bounds))),
                layerOptions: D2D1_LAYER_OPTIONS_NONE,
            };
            self.target.PushLayer(&p, None);
            body();
            self.target.PopLayer();
            std::mem::ManuallyDrop::drop(&mut p.geometricMask);
            std::mem::ManuallyDrop::drop(&mut p.opacityBrush);
        }
    }
    pub fn with(&self, m: Matrix3x2, body: impl FnOnce()) {
        let old = *self.transform.borrow();
        let new = m * old;
        *self.transform.borrow_mut() = new;
        unsafe {
            self.target.SetTransform(&new);
            body();
            self.target.SetTransform(&old);
        }
        *self.transform.borrow_mut() = old;
    }
    pub fn moved(&self, dx: f64, dy: f64, body: impl FnOnce()) {
        self.with(Matrix3x2::translation(dx as f32, dy as f32), body);
    }
    pub fn scaled(&self, sx: f64, sy: f64, cx: f64, cy: f64, body: impl FnOnce()) {
        self.with(Matrix3x2::translation(-cx as f32, -cy as f32) * Matrix3x2::scale(sx as f32, sy as f32) * Matrix3x2::translation(cx as f32, cy as f32), body);
    }
    /// Um die senkrechte Achse gekippt: erst geneigt, dann gestaucht
    pub fn leaned(&self, sx: f64, skew: f64, cx: f64, cy: f64, body: impl FnOnce()) {
        if sx == 1. && skew == 0. {
            return body();
        }
        let lean = Matrix3x2 { M11: 1., M12: skew.to_radians().tan() as f32, M21: 0., M22: 1., M31: 0., M32: 0. };
        self.with(Matrix3x2::translation(-cx as f32, -cy as f32) * lean * Matrix3x2::scale(sx.max(1e-3) as f32, 1.) * Matrix3x2::translation(cx as f32, cy as f32), body);
    }
    /// Leert den gerade beschnittenen Bereich.
    pub fn clear(&self) {
        unsafe { self.target.Clear(Some(&D2D1_COLOR_F::default())) }
    }
    pub fn turned(&self, degrees: f64, cx: f64, cy: f64, body: impl FnOnce()) {
        self.with(Matrix3x2::translation(-cx as f32, -cy as f32) * Matrix3x2::rotation(degrees as f32) * Matrix3x2::translation(cx as f32, cy as f32), body);
    }
}
