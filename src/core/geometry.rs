use super::model::{BubbleGroup, BubbleSettings};
use super::pages;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct PixelRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}
impl PixelRect {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { x, y, width, height }
    }
    pub fn right(&self) -> f64 {
        self.x + self.width
    }
    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
}

pub fn radius(percent: f64, width: f64, height: f64) -> f64 {
    width.min(height).max(0.) * (if percent.is_finite() { percent } else { 14. }).clamp(0., 50.) / 100.
}
/// Eckenradius einer Bubble in ihrer Größe
pub fn bubble_radius(s: &BubbleSettings, group: Option<&BubbleGroup>) -> f64 {
    let size = s.size_of(group);
    radius(s.corner_roundness, size, size)
}
/// Größe eines geöffneten Ordners in DIP: 22 Innenabstand und 1 Rand je Seite. Sie hängt nicht vom Inhalt ab.
pub fn folder(s: &BubbleSettings) -> PixelRect {
    PixelRect::new(0., 0., s.columns as f64 * s.tile_size + 48., pages::ROWS as f64 * s.tile_size + 46.)
}
pub fn clamp(x: f64, y: f64, width: f64, height: f64, area: PixelRect) -> (f64, f64) {
    let one = |v: f64, start: f64, end: f64, size: f64| (if v.is_finite() { v } else { start }).clamp(start, start.max(end - size));
    (one(x, area.x, area.right(), width), one(y, area.y, area.bottom(), height))
}
pub fn nearest(x: f64, y: f64, monitors: &[PixelRect]) -> PixelRect {
    let distance = |r: &PixelRect| (x - x.clamp(r.x, r.right())).powi(2) + (y - y.clamp(r.y, r.bottom())).powi(2);
    let mut best: Option<(f64, PixelRect)> = None;
    for m in monitors {
        let d = distance(m);
        if best.is_none_or(|(b, _)| d < b) {
            best = Some((d, *m));
        }
    }
    best.map_or(PixelRect::new(0., 0., 1920., 1080.), |b| b.1)
}
pub fn flyout(anchor: PixelRect, width: f64, height: f64, work: PixelRect) -> (f64, f64) {
    clamp(anchor.x + anchor.width / 2. - width / 2., anchor.y + anchor.height / 2. - height / 2., width, height, work)
}
