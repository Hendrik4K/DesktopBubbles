//! Bühne der Verwaltung: Bubble, offener Ordner und Fenster auf dem echten Hintergrundbild, dazwischen die Kette.
use super::bubble::{Grid, Icons, draw_grid, draw_lens, fit};
use super::flyout::{draw_dots, foot};
use super::kit::{Id, Ui};
use super::look::{self, look};
use crate::core::loc::t;
use crate::core::model::{SIZES, TILES};
use crate::core::spring::ease;
use crate::core::{BubbleSettings, Part, geometry, pages};
use crate::win::access::Role;
use crate::win::gfx::{Align, BLACK, Canvas, Font, Pixels, Rect, Rgba, WHITE};
use crate::win::{backdrop, glass, wallpaper};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

pub const LINK: Id = ("kette", 0);
/// Abstand des Auswahlrahmens
const FRAME: f64 = 9.;
/// Maße des kleinen Fensters
const MODEL: (f64, f64) = (190., 226.);
/// So groß erscheint die kleinste und die größte Bubble. Die kleinen sind fast in Originalgröße, die größten
/// kleiner, damit der Ordner daneben Platz behält.
const SHOWN: (f64, f64) = (56., 168.);
/// Kettenknopf
const LINK_SIZE: f64 = 40.;

/// Lage der drei Teile auf der Bühne, von ihrer linken oberen Ecke aus
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub bubble: Rect,
    pub folder: Rect,
    pub window: Rect,
    /// Verkleinerung von Bubble, Ordner und Fenster
    pub scales: (f64, f64, f64),
    pub link: (f64, f64),
}
impl Layout {
    pub fn new(s: &BubbleSettings, w: f64, h: f64) -> Self {
        let wide = w.min(940.);
        let (left, mid) = ((w - wide) / 2., h / 2.);
        let room = (h - 2. * (FRAME + 13.)).max(40.);
        let centered = |x: f64, width: f64, height: f64| Rect::new(x - width / 2., mid - height / 2., width, height);
        let (fit, kw) = ((room / SHOWN.1).min(1.), (room / MODEL.1).min(1.));
        let share = ((s.miniature_size - SIZES.0) / (SIZES.1 - SIZES.0)).clamp(0., 1.);
        let kb = (SHOWN.0 + (SHOWN.1 - SHOWN.0) * share) * fit / s.miniature_size.max(1.);
        let slot = SHOWN.1 * fit;
        let x = left + 24. + FRAME + slot / 2.;
        let bubble = centered(x, s.miniature_size * kb, s.miniature_size * kb);
        let window = centered(left + wide - 24. - MODEL.0 * kw / 2., MODEL.0 * kw, MODEL.1 * kw);
        // Der Ordner bekommt, was zwischen Kette und Fenster frei ist. Kleine Ordner sind etwas größer
        // dargestellt; so ist jeder Schritt des Reglers zu sehen und der größte passt noch.
        let (from, to) = (x + slot / 2. + 2. * FRAME + LINK_SIZE + 12., window.x - 2. * FRAME - 12.);
        let f = geometry::folder(s);
        let most = |tile: f64| geometry::folder(&BubbleSettings { tile_size: tile, ..s.clone() });
        let (small, large) = (most(TILES.0), most(TILES.1));
        let tight = ((to - from) / large.width).min(room / large.height).min(0.72);
        let loose = (tight * 1.25).min(0.72);
        let share = ((s.tile_size - TILES.0) / (TILES.1 - TILES.0)).clamp(0., 1.);
        let kf = (small.width * loose + (large.width * tight - small.width * loose) * share) / f.width;
        let folder = centered((from + to) / 2., f.width * kf, f.height * kf);
        Self { bubble, folder, window, scales: (kb, kf, kw), link: ((bubble.right() + folder.x) / 2., mid) }
    }
}
/// Was die Bühne zeigt
pub struct Show<'a> {
    pub settings: &'a BubbleSettings,
    /// Farbe von Bubble und Ordner, auch während sie nur ausprobiert wird
    pub colors: (String, String),
    pub icons: &'a Icons,
    /// Deckkraft der Symbole beim Wechsel der Bubble
    pub fresh: f64,
}
/// Hintergrund in der Größe der Bühne
struct View {
    size: (usize, usize),
    picture: Rc<Pixels>,
    soft: Rc<glass::Backdrop>,
}
#[derive(Default)]
pub struct Stage {
    key: RefCell<String>,
    wall: RefCell<Option<Pixels>>,
    view: RefCell<Option<View>>,
    made: RefCell<HashMap<&'static str, (String, Rc<Pixels>)>>,
    /// Wie oft Glas neu gerechnet wurde
    pub renders: Cell<u32>,
}
impl Stage {
    pub fn key(&self) -> String {
        self.key.borrow().clone()
    }
    pub fn has_wall(&self) -> bool {
        self.wall.borrow().is_some()
    }
    pub fn set_wall(&self, key: String, p: Pixels) {
        *self.key.borrow_mut() = key;
        *self.wall.borrow_mut() = Some(p);
        self.forget();
    }
    /// Gibt frei, was sich aus dem Hintergrundbild neu rechnen lässt.
    pub fn forget(&self) {
        self.view.borrow_mut().take();
        self.made.borrow_mut().clear();
    }
    fn prepare(&self, size: (usize, usize), scale: f64) {
        if look().contrast {
            return self.forget();
        }
        let wall = self.wall.borrow();
        let Some(wall) = wall.as_ref() else { return };
        if self.view.borrow().as_ref().is_some_and(|v| v.size == size) {
            return;
        }
        let picture = wallpaper::cover(wall, (size.0 as f64, size.1 as f64), size);
        let soft = Rc::new(glass::prepare(&picture, scale, 0., 0.));
        *self.view.borrow_mut() = Some(View { size, picture: Rc::new(picture), soft });
        self.made.borrow_mut().clear();
    }
    fn picture(&self) -> Option<Rc<Pixels>> {
        self.view.borrow().as_ref().map(|v| v.picture.clone())
    }
    /// Merkt sich ein berechnetes Bild, bis sich seine Vorgaben ändern.
    fn made(&self, name: &'static str, key: String, make: impl FnOnce() -> Pixels) -> Rc<Pixels> {
        if let Some((k, p)) = self.made.borrow().get(name).filter(|m| m.0 == key) {
            let _ = k;
            return p.clone();
        }
        self.renders.set(self.renders.get() + 1);
        let p = Rc::new(make());
        self.made.borrow_mut().insert(name, (key, p.clone()));
        p
    }
    /// Glaslinse über dem Bild der Bühne; `r` in Bildpunkten
    fn lens(&self, name: &'static str, r: Rect, o: &glass::Options) -> Option<Rc<Pixels>> {
        let soft = self.view.borrow().as_ref()?.soft.clone();
        Some(self.made(name, format!("{r:?}{o:?}"), || glass::render(&soft, r.x, r.y, r.width as usize, r.height as usize, o, 1.)))
    }
    fn frost(&self, name: &'static str, r: Rect, radius: f64) -> Option<Rc<Pixels>> {
        let picture = self.picture()?;
        Some(self.made(name, format!("{r:?}{radius}"), || {
            // Mit Überstand weichzeichnen, sonst wiederholt sich der Rand.
            let more = (radius * 1.5).ceil();
            let (x, y) = ((r.x - more).max(0.), (r.y - more).max(0.));
            let wide = backdrop::crop(&picture, x as i32, y as i32, (r.right() + more - x) as i32, (r.bottom() + more - y) as i32);
            backdrop::crop(&glass::soften(&wide, radius), (r.x - x) as i32, (r.y - y) as i32, r.width as i32, r.height as i32)
        }))
    }

    /// Zeichnet in `area`; ist sie niedriger als `full`, zeigt sie die Mitte der ganzen Bühne.
    pub fn draw(&self, u: &Ui, area: Rect, full: f64, show: &Show) -> Layout {
        let k = u.k.scale();
        let px = |v: f64| (v * k).round();
        let l = look();
        self.prepare((px(area.width) as usize, px(full) as usize), k);
        let all = Rect::new(0., 0., area.width, full);
        let shift = area.y - (full - area.height) / 2.;
        let snap = |r: Rect| Rect::new(px(r.x), px(r.y), px(r.width), px(r.height));
        let back = |r: Rect| Rect::new(r.x / k, r.y / k, r.width / k, r.height / k);
        let at = Layout::new(show.settings, area.width, full);
        u.c.moved(0., (shift * k).round() / k, || {
            match self.picture() {
                Some(p) => u.c.image(&p, back(Rect::new(0., 0., p.width as f64, p.height as f64)), 1.),
                None => u.c.fill(all, 0., &l.surface.mix(l.ink, if l.contrast { 0. } else { 0.06 }).into()),
            }
            self.bubble(u.c, snap(at.bubble), k, at.scales.0, show);
            self.folder(u.c, snap(at.folder), k, at.scales.1, show);
            self.window(u, snap(at.window), k, at.scales.2, show.settings);
        });
        let moved = |r: Rect| r.shift(0., shift);
        Layout { bubble: moved(at.bubble), folder: moved(at.folder), window: moved(at.window), link: (at.link.0, at.link.1 + shift), ..at }
    }
    fn bubble(&self, c: &Canvas, r: Rect, k: f64, part: f64, show: &Show) {
        let s = show.settings;
        let at = Rect::new(r.x / k, r.y / k, r.width / k, r.height / k);
        let radius = geometry::radius(s.corner_roundness, at.width, at.height);
        let lens = s.liquid_glass.then(|| self.lens("bubble", r, &look::liquid_in(s, Part::Bubble, &show.colors.0, radius * k, k * part))).flatten();
        match &lens {
            Some(lens) => draw_lens(c, at, radius, lens, s.opacity, 1.),
            None => c.border(at, radius, 1., &look::part_glass(s, Part::Bubble, &show.colors.0), &look::part_rim(s, Part::Bubble)),
        }
        let grid = Grid { pad: at.width * 10. / 76., border: if lens.is_some() { 0. } else { part }, inset: part };
        c.layer(at, None, show.fresh, None, || draw_grid(c, at, grid, show.icons, show.icons.is_empty()));
    }
    fn folder(&self, c: &Canvas, r: Rect, k: f64, part: f64, show: &Show) {
        let s = show.settings;
        let at = Rect::new(r.x / k, r.y / k, r.width / k, r.height / k);
        let style = s.style(Part::Folder);
        let f = geometry::folder(s);
        let whole = geometry::radius(style.roundness, f.width, f.height);
        let radius = whole * part;
        let lens = style.liquid.then(|| self.lens("ordner", r, &look::liquid_in(s, Part::Folder, &show.colors.1, radius * k, k * part))).flatten();
        if let Some(lens) = &lens {
            draw_lens(c, at, radius, lens, s.folder_opacity(), 1.);
        } else {
            if let Some(frost) = s.frosted().then(|| self.frost("milch", r, 24. * part * k)).flatten() {
                c.image_round(&frost, at.inset(0.5), radius, 1.);
            }
            c.border(at, radius, 1., &look::part_glass(s, Part::Folder, &show.colors.1), &look::part_rim(s, Part::Folder));
        }
        // Raster wie im echten Ordner: 22 Innenabstand und 1 Rand
        let icon = (s.tile_size * 72. / 116.).min(112.);
        let per_page = pages::size(s);
        c.layer(at, None, show.fresh, None, || {
            for (i, image) in show.icons.iter().take(per_page).enumerate() {
                let (column, row) = (i as i32 % s.columns, i as i32 / s.columns);
                let place = |n: i32| (24. + n as f64 * s.tile_size + (s.tile_size - icon) / 2.) * part;
                if let Some(image) = image {
                    c.icon(image, fit(Rect::new(at.x + place(column), at.y + place(row) - part, icon * part, icon * part), image.aspect()), 1.);
                }
            }
            let bright = self.luma(Rect::new(r.x + r.width / 4., r.bottom() - r.height * 0.12, r.width / 2., r.height * 0.1), &show.colors.1, s.folder_opacity()) > 145.;
            c.moved(at.x, at.y, || c.scaled(part, part, 0., 0., || draw_dots(c, f.width, f.height, whole, foot(s.tile_size, icon), pages::count(show.icons.len(), per_page), 0., bright)));
        });
    }
    /// Mittlere Helligkeit des Glases in einem Ausschnitt
    fn luma(&self, r: Rect, tint: &str, opacity: f64) -> f64 {
        let of = |r: f64, g: f64, b: f64| 0.299 * r + 0.587 * g + 0.114 * b;
        let c = Rgba::parse(tint);
        let own = of(c.r as f64, c.g as f64, c.b as f64);
        let behind = self.picture().map(|p| backdrop::crop(&p, r.x as i32, r.y as i32, r.width as i32, r.height as i32)).filter(|p| !p.data.is_empty()).map_or_else(
            || of(look().surface.r as f64, look().surface.g as f64, look().surface.b as f64),
            |p| p.data.chunks_exact(4).map(|v| of(v[2] as f64, v[1] as f64, v[0] as f64)).sum::<f64>() / (p.data.len() / 4) as f64,
        );
        behind + (own - behind) * opacity * 0.5
    }
    /// Kleines Abbild dieses Fensters: Fläche, Schrift, Regler und Knopf in den eingestellten Farben
    fn window(&self, u: &Ui, r: Rect, k: f64, part: f64, s: &BubbleSettings) {
        let (l, c) = (look(), u.c);
        let at = Rect::new(r.x / k, r.y / k, r.width / k, r.height / k);
        let radius = s.app_corner_radius * part;
        for i in 0..6 {
            c.fill(at.shift(0., 4.).inset(i as f64 - 4.), radius + 4., &BLACK.fade(0.045).into());
        }
        match s.blur.then(|| self.frost("fenster", r, 30. * k)).flatten() {
            Some(frost) => {
                c.image_round(&frost, at, radius, 1.);
                c.fill(at, radius, &Rgba { a: 255, ..l.surface }.fade(0.5).into());
            }
            None => c.fill(at, radius, &Rgba { a: 255, ..l.surface }.into()),
        }
        c.border(at, radius, 1., &look::app_glass(s), &look::rim());
        let word = t("Einstellungen", "Settings");
        c.moved(at.x, at.y, || {
            c.scaled(part, part, 0., 0., || {
                c.text(&u.measure(&word, Font::bold(13.)), 14., 14., l.ink);
                let bar = |y: f64, share: f64, value: f64| {
                    let w = 162. * share;
                    c.fill(Rect::new(14., y, w, 5.), 2.5, &l.line.into());
                    c.fill(Rect::new(14., y, w * value, 5.), 2.5, &l.accent.into());
                    c.circle(14. + w * value, y + 2.5, 6., WHITE, BLACK.fade(0.25), 1.);
                };
                bar(53., 1., 0.62);
                bar(83., 1., 0.3);
                let field = |y: f64, w: f64| c.border(Rect::new(14., y, w, 26.), 8., 1., &l.control.into(), &l.line.into());
                field(108., 162.);
                c.fill(Rect::new(24., 118.5, 74., 5.), 2.5, &l.muted.fade(0.55).into());
                field(144., 76.);
                let button = Rect::new(14., 184., 76., 28.);
                c.fill(button, 8., &l.accent.into());
                c.label(&t("Akzent", "Accent"), Font::ui(12.), button, Align::Center, on(l.accent));
            })
        });
    }
}
/// Schwarz oder Weiß, je nachdem, was sich auf der Farbe besser liest
pub fn on(c: Rgba) -> Rgba {
    if 0.299 * c.r as f64 + 0.587 * c.g as f64 + 0.114 * c.b as f64 > 150. { BLACK } else { WHITE }
}

/// Auswahlrahmen: gewählt in der Akzentfarbe, unter der Maus weiß. Verbunden leuchtet der Partner halb mit.
pub fn frame(u: &Ui, id: Id, r: Rect, radius: f64, chosen: bool, partner: bool) {
    let l = look();
    let ms = |v: f64| v;
    let strong = u.toward(id, "rahmen", if chosen { 1. } else if partner { 0.55 } else { 0. }, ms(180.), ms(220.), ease::cubic_out);
    let lit = u.toward(id, "sheen", if u.over(id) && !chosen { 0.56 } else { 0. }, 140., 220., ease::linear);
    let (r, radius) = (r.inset(-FRAME), (radius + FRAME).max(4.));
    u.c.stroke(r.inset(1.), radius, 2., &WHITE.fade(lit * (1. - strong)).into());
    u.c.stroke(r.inset(-0.5), radius, 1., &BLACK.fade(0.38 * strong).into());
    u.c.stroke(r.inset(1.), radius, 2., &l.accent.fade(strong).into());
}
pub fn target(r: Rect) -> Rect {
    r.inset(-FRAME)
}
/// Der Kettenknopf samt den Strichen zu beiden Teilen. Getrennt stehen die Glieder auseinander.
pub fn link(u: &Ui, at: &Layout, linked: bool, toggle: impl Fn() + 'static) {
    let l = look();
    let p = u.toward(LINK, "zu", if linked { 1. } else { 0. }, 320., 260., ease::cubic_in_out);
    let swell = u.swell(LINK, u.over(LINK), 1.08);
    let (x, y) = at.link;
    let (left, right) = (at.bubble.right() + FRAME + 2., at.folder.x - FRAME - 2.);
    let half = LINK_SIZE / 2. * swell;
    for (a, b) in [(left, x - half), (right, x + half)] {
        // Getrennt endet der Strich auf halbem Weg.
        let end = a + (b - a) * (0.35 + 0.65 * p);
        if (b - a).abs() > 1. {
            u.c.line((a, y), (end, y), 4., BLACK.fade(0.28));
            u.c.line((a, y), (end, y), 2., WHITE.fade(0.75).mix(l.accent, p));
        }
    }
    let disc = Rect::new(x - LINK_SIZE / 2., y - LINK_SIZE / 2., LINK_SIZE, LINK_SIZE);
    u.c.scaled(swell, swell, x, y, || {
        for i in 0..4 {
            u.c.fill(disc.shift(0., 2.).inset(i as f64 - 3.), LINK_SIZE, &BLACK.fade(0.06).into());
        }
        let (ground, ink) = if l.contrast { (l.surface, l.ink) } else { (Rgba::argb(0xD0181C22).mix(l.accent, p), WHITE.mix(on(l.accent), p)) };
        u.c.circle(x, y, LINK_SIZE / 2. - 0.75, ground, if l.contrast { l.ink } else { WHITE.fade(0.55) }, 1.5);
        // Zwei Glieder, schräg wie ein übliches Verknüpfungszeichen
        let apart = 4.1 + 3.4 * (1. - p);
        u.c.turned(-45., x, y, || {
            for side in [-1., 1.] {
                u.c.stroke(Rect::new(x + side * apart - 6.2, y - 4., 12.4, 8.), 4., 2., &ink.into());
            }
        });
    });
    let (name, hint) = (
        t("Bubble und Ordner verbinden", "Link bubble and folder"),
        if linked {
            t("Verbunden: Jede Änderung gilt für Bubble und Ordner. Klicken trennt sie, am Aussehen ändert sich dabei nichts.", "Linked: every change applies to bubble and folder. Click to separate them; nothing changes in their look.")
        } else {
            t("Getrennt: Bubble und Ordner haben eigene Werte. Klicken verbindet sie, dann gelten die Werte des ausgewählten Teils für beide.", "Separate: bubble and folder have their own values. Click to link them; the values of the selected part then apply to both.")
        },
    );
    u.click(LINK, disc, &hint, toggle);
    u.means(LINK, Role::Check(linked), &name);
}
