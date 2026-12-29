//! Weg vom Symbol auf dem Desktop zum offenen Ordner und zurück: Federn für Glasfläche und Symbole.
//! Gerechnet wird in Bildpunkten des Bildschirms; gezeichnet wird im Ordnerfenster selbst, das für die
//! Dauer der Bewegung den ganzen Weg überdeckt.
use super::bubble::{Grid, fit};
use crate::core::Spring;
use crate::win::gfx::{Icon, Rect};
use std::cell::Cell;
use std::rc::Rc;

const GLASS_X: Spring = Spring::new(0.42, 1.);
const GLASS_Y: Spring = Spring::new(0.5, 1.);
const ICON_MOVE: Spring = Spring::new(0.42, 0.86);
const ICON_WIDTH: Spring = Spring::new(0.36, 0.94);
const ICON_HEIGHT: Spring = Spring::new(0.46, 0.92);
const CLOSE_X: Spring = Spring::new(0.36, 0.94);
const CLOSE_Y: Spring = Spring::new(0.4, 0.92);
const CLOSE_ICON: Spring = Spring::new(0.34, 0.96);
const STAGGER: f64 = 0.012;
const EXTRA_FADE: f64 = 0.1;

thread_local! {
    static ACTIVE: Cell<u32> = const { Cell::new(0) };
}
/// Läuft gerade irgendein Ordner auf oder zu?
pub fn active() -> bool {
    ACTIVE.with(Cell::get) > 0
}

pub struct Track {
    pub icon: Rc<Icon>,
    mini: Rect,
    last: Rect,
    in_miniature: bool,
    /// Nur in der Miniatur zu sehen, weil es im Ordner auf einer anderen Seite liegt
    only_miniature: bool,
    delay: f64,
}
impl Track {
    /// Deckkraft beim Öffnen
    fn shown_opening(&self, t: f64) -> f64 {
        let in_folder = (t / EXTRA_FADE).clamp(0., 1.);
        match (self.in_miniature, self.only_miniature) {
            (true, true) => 1. - in_folder,
            (true, false) => 1.,
            _ => in_folder,
        }
    }
}
enum Way {
    Open,
    Close,
    /// Umgekehrt aus dem laufenden Öffnen, vom jeweiligen Stand aus
    Back { x: f64, y: f64, icons: Vec<(f64, f64, f64, f64)> },
}
pub struct Motion {
    pub from: Rect,
    pub to: Rect,
    from_radius: f64,
    to_radius: f64,
    pub tracks: Vec<Track>,
    way: Way,
    start: Cell<Option<f64>>,
    end: f64,
}
/// Ein Bild der Bewegung
pub struct Frame {
    pub glass: Rect,
    pub radius: f64,
    /// 0 = Miniatur, 1 = Ordner
    pub p: f64,
    pub icons: Vec<(Rect, f64)>,
    pub last: bool,
}
fn point(r: Rect) -> Rect {
    let (x, y) = r.center();
    Rect::new(x, y, 0., 0.)
}
fn lerp(a: Rect, b: Rect, x: f64, y: f64) -> Rect {
    Rect::new(a.x + (b.x - a.x) * x, a.y + (b.y - a.y) * y, a.width + (b.width - a.width) * x, a.height + (b.height - a.height) * y)
}
fn travel(a: Rect, b: Rect, (go, width, height): (f64, f64, f64)) -> Rect {
    let ((ax, ay), (bx, by)) = (a.center(), b.center());
    let (cx, cy) = (ax + (bx - ax) * go, ay + (by - ay) * go);
    let (w, h) = ((a.width + (b.width - a.width) * width).max(0.), (a.height + (b.height - a.height) * height).max(0.));
    Rect::new(cx - w / 2., cy - h / 2., w, h)
}
fn icon_springs(t: f64) -> (f64, f64, f64) {
    (ICON_MOVE.value(t), ICON_WIDTH.value(t), ICON_HEIGHT.value(t))
}
fn close_end() -> f64 {
    CLOSE_X.settle_time().max(CLOSE_Y.settle_time()).max(CLOSE_ICON.settle_time())
}
/// Überdeckt den ganzen Weg samt Platz fürs Überschwingen, auf ganzen Bildpunkten.
pub fn path(a: Rect, b: Rect) -> Rect {
    const ROOM: f64 = 56.;
    let (x, y) = (a.x.min(b.x).floor() - ROOM, a.y.min(b.y).floor() - ROOM);
    Rect::new(x, y, a.right().max(b.right()).ceil() + ROOM - x, a.bottom().max(b.bottom()).ceil() + ROOM - y)
}

impl Motion {
    /// `icons`: Nummer im Ordner, Bild und Endlage; ohne Endlage liegt das Symbol auf einer anderen Seite.
    pub fn new(open: bool, from: Rect, to: Rect, radii: (f64, f64), grid: Grid, icons: Vec<(usize, Rc<Icon>, Option<Rect>)>) -> Self {
        let (cx, cy) = from.center();
        let mut tracks: Vec<Track> = icons
            .into_iter()
            .map(|(i, icon, r)| {
                let aspect = icon.aspect();
                // Was der Ordner gerade nicht zeigt, wächst mit dem Glas mit und blendet dabei aus.
                let last = r.unwrap_or_else(|| Grid { pad: grid.pad * 3., border: grid.border, inset: grid.inset * 3. }.cell(to, i));
                Track { mini: if i < 9 { fit(grid.cell(from, i), aspect) } else { point(from) }, last: fit(last, aspect), in_miniature: i < 9, only_miniature: r.is_none(), delay: 0., icon }
            })
            .collect();
        // Die nächsten Symbole starten zuerst; so faltet sich das Raster von der Miniatur aus auf.
        let far = |t: &Track| (t.last.center().0 - cx).powi(2) + (t.last.center().1 - cy).powi(2);
        tracks.sort_by(|a, b| far(a).total_cmp(&far(b)));
        for (rank, t) in tracks.iter_mut().enumerate() {
            t.delay = rank as f64 * STAGGER;
        }
        let end = if open {
            let icons = ICON_MOVE.settle_time().max(ICON_WIDTH.settle_time()).max(ICON_HEIGHT.settle_time());
            GLASS_X.settle_time().max(GLASS_Y.settle_time()).max(tracks.last().map_or(0., |t| t.delay) + icons)
        } else {
            close_end()
        };
        ACTIVE.with(|a| a.set(a.get() + 1));
        Self { from, to, from_radius: radii.0, to_radius: radii.1, tracks, way: if open { Way::Open } else { Way::Close }, start: Cell::new(None), end }
    }
    /// Zeit seit dem ersten gezeigten Bild
    pub fn clock(&self, now: f64) -> f64 {
        match self.start.get() {
            Some(s) => now - s,
            None => {
                self.start.set(Some(now));
                0.
            }
        }
    }
    pub fn opening(&self) -> bool {
        matches!(self.way, Way::Open)
    }
    /// Kehrt ein laufendes Öffnen genau dort um, wo Glas und Symbole gerade sind.
    pub fn reverse(&mut self, now: f64) {
        let t = self.clock(now);
        let icons = self
            .tracks
            .iter()
            .map(|k| {
                let local = t - k.delay;
                let (a, b, c) = icon_springs(local);
                (a, b, c, k.shown_opening(local))
            })
            .collect();
        self.way = Way::Back { x: GLASS_X.value(t), y: GLASS_Y.value(t), icons };
        self.start.set(Some(now));
        self.end = close_end();
    }
    pub fn at(&self, t: f64) -> Frame {
        let last = t >= self.end;
        let glass = |x: f64, y: f64| {
            let p = x.min(y);
            (lerp(self.from, self.to, x, y), self.from_radius + (self.to_radius - self.from_radius) * p.clamp(0., 1.), p.clamp(0., 1.))
        };
        let start = |k: &Track| if k.in_miniature { k.mini } else { point(self.from) };
        let leaving = |k: &Track| match (k.in_miniature, k.only_miniature) {
            (true, true) => if last { 1. } else { ((t - EXTRA_FADE) / EXTRA_FADE).clamp(0., 1.) },
            (true, false) => 1.,
            _ => (1. - t / EXTRA_FADE).clamp(0., 1.),
        };
        let close = |s: Spring| if last { 0. } else { 1. - s.value(t) };
        let ((glass, radius, p), icons) = match &self.way {
            Way::Open => {
                let icons = self.tracks.iter().map(|k| {
                    let local = t - k.delay;
                    let shown = k.shown_opening(if last { f64::MAX } else { local });
                    (if last { k.last } else { travel(start(k), k.last, icon_springs(local)) }, shown)
                });
                (if last { glass(1., 1.) } else { glass(GLASS_X.value(t), GLASS_Y.value(t)) }, icons.collect())
            }
            Way::Close => {
                let q = close(CLOSE_ICON);
                (glass(close(CLOSE_X), close(CLOSE_Y)), self.tracks.iter().map(|k| (travel(start(k), k.last, (q, q, q)), leaving(k))).collect())
            }
            Way::Back { x, y, icons } => {
                let q = close(CLOSE_ICON);
                let icons = self.tracks.iter().zip(icons).map(|(k, s)| (travel(start(k), k.last, (s.0 * q, s.1 * q, s.2 * q)), if k.only_miniature { s.3.max(leaving(k)) } else { s.3 * leaving(k) }));
                (glass(x * close(CLOSE_X), y * close(CLOSE_Y)), icons.collect())
            }
        };
        Frame { glass, radius, p, icons, last }
    }
}
impl Drop for Motion {
    fn drop(&mut self) {
        ACTIVE.with(|a| a.set(a.get() - 1));
    }
}
/// Deckkraft des Miniatur-Glases über dem Ordnerglas
pub fn miniature_share(p: f64) -> f64 {
    1. - crate::core::spring::ease::smoothstep(p.clamp(0., 1.) / 0.75)
}
