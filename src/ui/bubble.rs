//! Miniatur auf dem Desktop: Glasfläche mit bis zu neun Symbolen und Namen darunter.
use super::look::{self, Tween, look};
use super::menu::{self, Item, item, line, tip};
use super::motion;
use crate::app::app;
use crate::core::geometry;
use crate::core::spring::ease;
use crate::core::{BubbleGroup, BubbleSettings, Guid, Part, PixelRect};
use crate::win::access::{Deed, Id, Part as Spot, Source};
use crate::win::backdrop::{self, Cover};
use crate::win::drag::{self, DropZone};
use crate::win::gfx::{Align, Canvas, Font, Icon, Paint, Pixels, Rect, Rgba, Surface, Text, WHITE};
use crate::win::run::{self, Window};
use crate::win::{glass, shell, sys};
use std::hash::Hasher;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Com::IDataObject;
use windows::Win32::UI::Accessibility::{UIA_CONTROLTYPE_ID, UIA_WindowControlTypeId};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::*;

pub type Icons = Vec<Option<Rc<Icon>>>;
/// Lage des 3×3-Rasters in der Miniatur: Innenabstand, Rand und Abstand je Symbol
#[derive(Clone, Copy, Debug)]
pub struct Grid {
    pub pad: f64,
    pub border: f64,
    pub inset: f64,
}
impl Grid {
    pub fn cell(&self, tile: Rect, i: usize) -> Rect {
        let cell = (tile.width - 2. * (self.pad + self.border)) / 3.;
        let (x, y) = (tile.x + self.pad + self.border, tile.y + self.pad + self.border);
        Rect::new(x + (i % 3) as f64 * cell + self.inset, y + (i / 3) as f64 * cell + self.inset, cell - 2. * self.inset, cell - 2. * self.inset)
    }
}
/// Größtes Rechteck mit dem Seitenverhältnis, mittig in `r`
pub fn fit(r: Rect, aspect: f64) -> Rect {
    if !aspect.is_finite() || aspect <= 0. {
        return r;
    }
    let (mut w, mut h) = (r.width, r.height);
    if w / h.max(1e-6) > aspect { w = h * aspect } else { h = w / aspect }
    Rect::new(r.x + (r.width - w) / 2., r.y + (r.height - h) / 2., w, h)
}
/// Rasterinhalt: Symbole oder neun Platzhalter
pub fn draw_grid(c: &Canvas, tile: Rect, g: Grid, icons: &Icons, empty: bool) {
    if empty {
        let muted = look().muted.fade(0.16);
        for i in 0..9 {
            c.fill(g.cell(tile, i), 3. * g.inset, &muted.into());
        }
        return;
    }
    for (i, icon) in icons.iter().take(9).enumerate() {
        if let Some(icon) = icon {
            c.icon(icon, fit(g.cell(tile, i), icon.aspect()), 1.);
        }
    }
}
/// Glasfläche in der eingestellten Art; `lens` trägt ihren Rand selbst.
pub fn draw_glass(c: &Canvas, r: Rect, radius: f64, fill: &Paint, rim: &Paint, lens: Option<(&Pixels, f64)>) {
    match lens {
        Some((lens, opacity)) => draw_lens(c, r, radius, lens, opacity, 1.),
        None => c.border(r, radius, 1., fill, rim),
    }
}
pub fn draw_lens(c: &Canvas, r: Rect, radius: f64, lens: &Pixels, opacity: f64, all: f64) {
    let (clear, milk) = glass::material(opacity);
    c.image_round(lens, r, radius, clear * all);
    if clear > 0. && milk > 0. {
        c.fill(r, radius, &glass::milk(look().dark).fade(milk * all).into());
    }
}
/// Name mit weichem Schatten, höchstens zwei Zeilen
fn draw_label(c: &Canvas, text: &str, r: Rect, opacity: f64, scale: f64) {
    if opacity <= 0. || text.is_empty() {
        return;
    }
    let t = Text::build(text, Font::ui(12.), r.width, Align::Center, true, false);
    let h = t.height.min(r.height);
    let room = 6.;
    let s = Surface::new(((r.width + 2. * room) * scale).ceil() as i32, ((h + 2. * room) * scale).ceil() as i32);
    s.draw(scale, true, |c| c.clip(Rect::new(room, room, r.width, h), || c.text(&t, room, room, crate::win::gfx::BLACK)));
    let mut p = s.pixels();
    for _ in 0..3 {
        glass::blur(&mut p.data, p.width, p.height, (scale.round() as usize).max(1));
    }
    let shift = std::f64::consts::FRAC_1_SQRT_2;
    c.image(&p, Rect::new(r.x - room + shift, r.y - room + shift, p.width as f64 / scale, p.height as f64 / scale), 0.8 * opacity);
    c.clip(Rect::new(r.x, r.y, r.width, h), || c.text(&t, r.x, r.y, WHITE.fade(opacity)));
}

pub struct Bubble {
    pub group: Guid,
    window: Cell<HWND>,
    scale: Cell<f64>,
    at: Cell<(f64, f64)>,
    pub icons: RefCell<Icons>,
    /// Vorlage, aus der die Symbole gezeichnet werden
    edge: Cell<i32>,
    /// Platz, von dem nur eine größere Bubble am Bildschirmrand sie verdrängt hat
    home: Cell<Option<(f64, f64)>>,
    lens: RefCell<Option<Pixels>>,
    pub expanded: Cell<bool>,
    label: Cell<Tween>,
    veil: Cell<Tween>,
    moving: Cell<u64>,
    closing: Cell<bool>,
    pressed: Cell<bool>,
    dragging: Cell<bool>,
    start: Cell<((i32, i32), (f64, f64))>,
    resample: Cell<u64>,
    sampling: Cell<bool>,
    live: Cell<bool>,
    cover: RefCell<Option<Cover>>,
    frame: Cell<f64>,
    /// Prüfsumme des Desktops, den die Linse zeigt
    shown: Cell<u64>,
    pub samples: Cell<u32>,
    parked: Cell<bool>,
    rescue: Cell<u64>,
    rescued: Cell<f64>,
    tries: Cell<i32>,
}
impl Bubble {
    pub fn new(group: Guid) -> Rc<Self> {
        let b = Rc::new(Self {
            group,
            window: Cell::default(),
            scale: Cell::new(1.),
            at: Cell::default(),
            icons: RefCell::default(),
            edge: Cell::new(0),
            home: Cell::default(),
            lens: RefCell::default(),
            expanded: Cell::new(false),
            label: Cell::new(Tween::still(1.)),
            veil: Cell::new(Tween::still(1.)),
            moving: Cell::new(0),
            closing: Cell::new(false),
            pressed: Cell::new(false),
            dragging: Cell::new(false),
            start: Cell::default(),
            resample: Cell::new(0),
            sampling: Cell::new(false),
            live: Cell::new(false),
            cover: RefCell::default(),
            frame: Cell::new(0.),
            shown: Cell::new(0),
            samples: Cell::new(0),
            parked: Cell::new(false),
            rescue: Cell::new(0),
            rescued: Cell::new(f64::NEG_INFINITY),
            tries: Cell::new(0),
        });
        let name = app().group(group).map(|g| g.name).unwrap_or_default();
        b.window.set(menu::layered(b.clone(), &name, WS_EX_NOACTIVATE));
        b
    }
    pub fn hwnd(&self) -> HWND {
        self.window.get()
    }
    /// Erstes Anzeigen: an den Desktop binden, platzieren, Symbole holen
    pub fn show(self: &Rc<Self>, invisible: bool) {
        if invisible {
            self.veil.set(Tween::still(0.));
        }
        let h = self.hwnd();
        app().host.set(sys::Host::attach(h, app().state.borrow().settings.desktop_integration));
        drag::accept_drops(h, Rc::new(Zone(Rc::downgrade(self))));
        self.load_icons();
        self.restore_position();
        unsafe {
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        backdrop::track(h);
    }
    fn size(&self) -> f64 {
        let a = app();
        let state = a.state.borrow();
        state.settings.size_of(state.group(self.group))
    }
    pub fn scale(&self) -> f64 {
        self.scale.get()
    }
    /// Setzt die Miniatur auf ihren gespeicherten Platz, begrenzt auf den Arbeitsbereich.
    pub fn restore_position(self: &Rc<Self>) {
        self.home.set(None);
        self.settle();
    }
    fn settle(self: &Rc<Self>) {
        let Some(mut g) = app().group(self.group) else { return };
        let home = self.home.take().unwrap_or((g.x, g.y));
        (g.x, g.y) = home;
        let monitor = sys::monitor_at(g.x, g.y);
        let scale = sys::monitor_scale(&monitor);
        self.scale.set(scale);
        let size = self.size();
        let (x, y) = geometry::clamp(g.x, g.y, ((size + 28.) * scale).round(), ((size + 40.) * scale).round(), monitor.work);
        let (px, py) = (x.round_ties_even(), y.round_ties_even());
        self.at.set((px, py));
        if (g.x - x).abs() > 0.5 || (g.y - y).abs() > 0.5 {
            self.home.set(Some(home));
            app().request_save();
        }
        let name = sys::monitor_at(x, y).name;
        if let Some(g) = app().state.borrow_mut().group_mut(self.group) {
            (g.x, g.y) = (x, y);
            g.monitor = Some(name);
        }
        if self.edge.get() != self.wanted_edge() {
            self.load_icons();
        }
        self.paint();
        self.schedule(400.);
    }
    fn icon_width(&self) -> f64 {
        self.grid().cell(self.tile_bounds(), 0).width
    }
    fn wanted_edge(&self) -> i32 {
        shell::icon_edge(self.icon_width())
    }
    fn save_position(self: &Rc<Self>) {
        let (x, y) = self.at.get();
        if let Some(g) = app().state.borrow_mut().group_mut(self.group) {
            (g.x, g.y) = (x, y);
        }
        self.restore_position();
    }
    fn still(&self) -> bool {
        self.label.get().done() && self.veil.get().done()
    }
    pub fn paint(&self) {
        if self.closing.get() || self.parked.get() {
            return;
        }
        let Some(g) = app().group(self.group) else { return };
        let s = app().state.borrow().settings.clone();
        let scale = self.scale.get();
        let size = s.size_of(Some(&g));
        let surface = Surface::new(((size + 28.) * scale).round() as i32, ((size + 40.) * scale).round() as i32);
        surface.draw(scale, true, |c| {
            if !self.expanded.get() {
                self.draw_tile(c, Rect::new(14., 3., size, size), &s, &g);
            }
            if g.show_name {
                draw_label(c, &g.name, Rect::new(4., 3. + size + 6., size + 20., 32.), self.label.get().value(), scale);
            }
        });
        let (x, y) = self.at.get();
        surface.present(self.hwnd(), x as i32, y as i32, self.veil.get().value());
    }
    fn draw_tile(&self, c: &Canvas, r: Rect, s: &BubbleSettings, g: &BubbleGroup) {
        let lens = self.lens.borrow();
        let lens = lens.as_ref().filter(|_| s.liquid_glass);
        draw_glass(c, r, geometry::bubble_radius(s, Some(g)), &look::bubble_glass(s, Some(g)), &look::bubble_rim(s), lens.map(|l| (l, s.opacity)));
        draw_grid(c, r, self.grid_dip(s, r.width), &self.icons.borrow(), g.items.is_empty());
    }
    fn grid_dip(&self, s: &BubbleSettings, size: f64) -> Grid {
        Grid { pad: size * 10. / 76., border: if self.has_lens() && s.liquid_glass { 0. } else { 1. }, inset: 1. }
    }
    pub fn has_lens(&self) -> bool {
        self.lens.borrow().is_some()
    }
    pub fn lens(&self) -> Option<Pixels> {
        self.lens.borrow().clone()
    }
    /// Raster in Bildpunkten, passend zu `tile_bounds`
    pub fn grid(&self) -> Grid {
        let g = self.grid_dip(&app().state.borrow().settings, self.size());
        let k = self.scale.get();
        Grid { pad: g.pad * k, border: g.border * k, inset: g.inset * k }
    }
    /// Glasfläche ohne Namen in Bildpunkten des Bildschirms
    pub fn tile_bounds(&self) -> PixelRect {
        let ((x, y), k, size) = (self.at.get(), self.scale.get(), self.size());
        PixelRect::new(x + 14. * k, y + 3. * k, size * k, size * k)
    }
    pub fn window_bounds(&self) -> PixelRect {
        sys::bounds(self.hwnd())
    }
    pub fn load_icons(self: &Rc<Self>) {
        let Some(g) = app().group(self.group) else { return };
        let mut icons: Icons = vec![];
        let width = self.icon_width();
        self.edge.set(self.wanted_edge());
        for (i, e) in g.items.iter().take(9).enumerate() {
            let me = Rc::downgrade(self);
            let id = e.id;
            icons.push(shell::icon(&app().resolve(&e.target), width, move |icon| {
                let Some(me) = me.upgrade() else { return };
                let same = app().group(me.group).is_some_and(|g| g.items.get(i).is_some_and(|e| e.id == id));
                if same && let Some(slot) = me.icons.borrow_mut().get_mut(i) {
                    *slot = icon;
                }
                me.paint_soon();
            }));
        }
        *self.icons.borrow_mut() = icons;
        self.paint_soon();
    }
    /// Mehrere Symbole auf einmal: einmal zeichnen
    fn paint_soon(self: &Rc<Self>) {
        thread_local!(static WAITING: RefCell<Vec<isize>> = const { RefCell::new(vec![]) });
        let key = self.hwnd().0 as isize;
        if WAITING.with(|w| w.borrow().contains(&key)) {
            return;
        }
        WAITING.with(|w| w.borrow_mut().push(key));
        let me = self.clone();
        run::post(move || {
            WAITING.with(|w| w.borrow_mut().retain(|k| *k != key));
            me.paint();
        });
    }
    pub fn refresh_appearance(self: &Rc<Self>) {
        if !app().state.borrow().settings.liquid_glass {
            self.lens.borrow_mut().take();
        }
        // Beim Ausprobieren der Größe rückt die Bubble am Rand nur so lange zur Seite, wie sie den Platz braucht.
        self.settle();
    }
    fn animate(self: &Rc<Self>) {
        if self.moving.get() != 0 {
            return;
        }
        let me = self.clone();
        self.moving.set(run::animate(move || {
            me.paint();
            let more = !me.still() && !me.closing.get();
            if !more {
                me.moving.set(0);
            }
            more
        }));
    }
    /// Der Ordner ersetzt die Glasfläche sofort, der Name blendet weich.
    pub fn set_expanded(self: &Rc<Self>, value: bool) {
        if self.closing.get() {
            return;
        }
        self.expanded.set(value);
        let target = if value { 0. } else { 1. };
        let mut t = self.label.get();
        if look::animations(&app().state.borrow().settings) {
            t.aim(target, if value { 120. } else { 220. }, ease::cubic_out);
        } else {
            t = Tween::still(target);
        }
        self.label.set(t);
        self.paint();
        self.animate();
    }
    /// Blendet das ganze Fenster.
    pub fn fade(self: &Rc<Self>, from: Option<f64>, to: f64, ms: f64) {
        self.veil.set(Tween::new(from.unwrap_or_else(|| self.veil.get().value()), to, ms, ease::cubic_in_out));
        self.paint();
        self.animate();
    }
    /// Zweimal kurz abdunkeln, um die Miniatur zu zeigen
    pub fn pulse(self: &Rc<Self>) {
        fn wave(t: f64) -> f64 {
            let k = (t * 4.) % 2.;
            if k <= 1. { k } else { 2. - k }
        }
        self.veil.set(Tween::new(1., 0.45, 1400., wave));
        self.animate();
        let me = self.clone();
        run::after(1400., move || {
            me.veil.set(Tween::still(1.));
            me.paint();
        });
    }
    pub fn finish(&self) {
        if self.closing.replace(true) {
            return;
        }
        run::cancel(self.resample.replace(0));
        run::cancel(self.rescue.replace(0));
        self.cover.borrow_mut().take();
        let h = self.hwnd();
        backdrop::untrack(h);
        drag::refuse_drops(h);
        unsafe {
            let _ = DestroyWindow(h);
        }
    }

    // ---- Von außen minimiert
    /// Ein anderes Programm hat die Miniatur minimiert. Ohne Taskleistenknopf bliebe sie als Balken am
    /// unteren Rand liegen, deshalb kommt sie nach kurzer Zeit zurück. Geschieht es gleich wieder,
    /// verdoppelt sich die Wartezeit bis auf eine Minute, damit beide Programme nicht gegeneinander arbeiten.
    fn minimized(self: &Rc<Self>) {
        if self.closing.get() || self.parked.replace(true) {
            return;
        }
        let again = look::now() - self.rescued.get() < 90.;
        self.tries.set(if again { (self.tries.get() + 1).min(7) } else { 0 });
        let me = Rc::downgrade(self);
        run::cancel(self.rescue.replace(run::after((700. * 2f64.powi(self.tries.get())).min(60000.), move || {
            if let Some(me) = me.upgrade() {
                me.unpark();
            }
        })));
    }
    /// Zurück an den gespeicherten Platz, ohne Fokus und hinter normale Fenster
    fn unpark(self: &Rc<Self>) {
        run::cancel(self.rescue.replace(0));
        if self.closing.get() || !self.parked.replace(false) {
            return;
        }
        let h = self.hwnd();
        unsafe {
            if self.pressed.get() {
                let _ = ReleaseCapture();
            }
            if IsIconic(h).as_bool() {
                self.rescued.set(look::now());
                let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
        self.restore_position();
    }

    // ---- Liquid Glass
    fn schedule(self: &Rc<Self>, ms: f64) {
        run::cancel(self.resample.replace(0));
        if self.closing.get() || !app().state.borrow().settings.liquid_glass {
            return;
        }
        let me = Rc::downgrade(self);
        self.resample.set(run::after(ms, move || {
            if let Some(me) = me.upgrade() {
                me.resample.set(0);
                me.sample();
            }
        }));
    }
    fn busy(&self) -> bool {
        self.dragging.get() || self.pressed.get()
    }
    fn sample(self: &Rc<Self>) {
        if self.closing.get() || self.sampling.get() || !app().state.borrow().settings.liquid_glass {
            return;
        }
        if self.busy() {
            return self.schedule(400.);
        }
        if motion::active() || app().has_flyout() {
            return self.schedule(800.);
        }
        let bounds = self.tile_bounds();
        if self.expanded.get() || bounds.width < 4. {
            return self.schedule(4000.);
        }
        if let Some(sample) = backdrop::fetch_desktop(bounds) {
            return self.refract(bounds, &sample);
        }
        // Ohne Desktopbild von Explorer bleibt der sichtbare Bildschirm.
        if self.covered(bounds) {
            return self.schedule(4000.);
        }
        self.sampling.set(true);
        let cover = backdrop::without(self.hwnd());
        let excluded = cover.is_none() && sys::exclude_from_capture(self.hwnd(), true);
        let me = self.clone();
        run::post(move || {
            let blocked = me.busy() || motion::active() || app().has_flyout();
            if !me.closing.get() && !blocked && (cover.is_some() || excluded) {
                sys::flush_composition();
                me.render_lens(bounds);
            }
            drop(cover);
            me.sampling.set(false);
            if excluded && !me.live.get() {
                sys::exclude_from_capture(me.hwnd(), false);
            }
            if blocked {
                me.schedule(400.);
            }
        });
    }
    fn render_lens(&self, bounds: PixelRect) {
        if let Some(sample) = backdrop::desktop(bounds).or_else(|| backdrop::capture(bounds)) {
            self.refract(bounds, &sample);
        }
    }
    /// Ein neues Desktopbild liegt vor: Die Linse rechnet nur neu, wenn sich ihre Stelle geändert hat.
    pub fn desktop_seen(self: &Rc<Self>) {
        if !self.busy() && backdrop::desktop(self.tile_bounds()).is_some_and(|s| checksum(&s.pixels) != self.shown.get()) {
            self.schedule(0.);
        }
    }
    fn refract(&self, bounds: PixelRect, sample: &backdrop::Sample) {
        let options = {
            let a = app();
            let state = a.state.borrow();
            if !state.settings.liquid_glass {
                return;
            }
            let group = state.group(self.group);
            look::liquid(&state.settings, Part::Bubble, group, geometry::bubble_radius(&state.settings, group) * self.scale.get(), self.scale.get())
        };
        let b = glass::prepare(&sample.pixels, options.scale, sample.x as f64, sample.y as f64);
        let (x, y) = (bounds.x.round_ties_even() - b.x, bounds.y.round_ties_even() - b.y);
        *self.lens.borrow_mut() = Some(glass::render(&b, x, y, bounds.width.ceil() as usize, bounds.height.ceil() as usize, &options, 1.));
        self.shown.set(checksum(&sample.pixels));
        self.samples.set(self.samples.get() + 1);
        self.paint();
    }
    fn covered(&self, r: PixelRect) -> bool {
        [(0.5, 0.5), (0.15, 0.15), (0.85, 0.15), (0.15, 0.85), (0.85, 0.85)].iter().any(|(fx, fy)| {
            let hit = unsafe { WindowFromPoint(POINT { x: (r.x + r.width * fx) as i32, y: (r.y + r.height * fy) as i32 }) };
            hit != self.hwnd()
        })
    }
    /// Beim Ziehen bricht das Glas laufend den Hintergrund an der neuen Stelle.
    fn begin_live(&self) {
        if !app().state.borrow().settings.liquid_glass {
            return;
        }
        let cover = backdrop::without(self.hwnd());
        self.live.set(cover.is_some() || sys::exclude_from_capture(self.hwnd(), true));
        *self.cover.borrow_mut() = cover;
        self.frame.set(-1.);
    }
    fn live_glass(&self) {
        let r = self.tile_bounds();
        if !self.live.get() || motion::active() || look::now() - self.frame.get() < 0.033 || r.width < 4. {
            return;
        }
        self.frame.set(look::now());
        self.render_lens(r);
    }
    fn end_live(&self) {
        if self.live.replace(false) && self.cover.borrow_mut().take().is_none() {
            sys::exclude_from_capture(self.hwnd(), false);
        }
    }
    fn release(self: &Rc<Self>) -> bool {
        let moved = self.pressed.replace(false) && self.dragging.get();
        self.dragging.set(false);
        self.end_live();
        if moved {
            self.save_position();
            app().changed(false);
        }
        moved
    }
}
fn checksum(p: &Pixels) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    h.write(&p.data);
    h.finish()
}
/// Für Bildschirmleser ein Fenster mit dem Namen der Gruppe, wie im Original
impl Source for Bubble {
    fn window(&self) -> HWND {
        self.hwnd()
    }
    fn kind(&self) -> UIA_CONTROLTYPE_ID {
        UIA_WindowControlTypeId
    }
    fn parts(&self) -> Vec<Spot> {
        vec![]
    }
    fn focused(&self) -> Option<Id> {
        None
    }
    fn aim(self: Rc<Self>, _: Id) {}
    fn perform(self: Rc<Self>, _: Id, _: Deed) {}
}
impl Window for Bubble {
    fn source(self: Rc<Self>, _: HWND) -> Option<Rc<dyn Source>> {
        Some(self)
    }
    fn message(self: Rc<Self>, h: HWND, message: u32, wp: WPARAM, _: LPARAM) -> Option<LRESULT> {
        match message {
            WM_SYSCOMMAND if wp.0 as u32 & 0xFFF0 == SC_MINIMIZE => {}
            WM_SIZE if wp.0 as u32 == SIZE_MINIMIZED => self.minimized(),
            // Das andere Programm oder „Auf dem Desktop finden“ war schneller.
            WM_SIZE if self.parked.get() => {
                let me = self.clone();
                run::post(move || me.unpark());
            }
            WM_MOUSEACTIVATE => return Some(LRESULT(MA_NOACTIVATE as isize)),
            WM_NCHITTEST if self.expanded.get() => return Some(LRESULT(HTTRANSPARENT as isize)),
            WM_SETCURSOR => unsafe {
                SetCursor(LoadCursorW(None, IDC_HAND).ok());
                return Some(LRESULT(1));
            },
            WM_NCDESTROY if !self.closing.get() => app().schedule_recovery(),
            WM_DPICHANGED if !self.dragging.get() => {
                let me = self.clone();
                run::post(move || me.restore_position());
            }
            WM_LBUTTONDOWN => {
                tip::hide();
                self.start.set((sys::cursor(), self.at.get()));
                self.pressed.set(true);
                self.dragging.set(false);
                unsafe {
                    SetCapture(h);
                }
                self.begin_live();
            }
            WM_MOUSEMOVE => {
                if !self.pressed.get() {
                    if let Some(g) = app().group(self.group) {
                        let n = g.items.len();
                        tip::track(&crate::tr!("{} · {} Einträge\nZiehen zum Verschieben · Rechtsklick zum Bearbeiten", "{} · {} items\nDrag to move · right-click to edit", g.name, n));
                        track_leave(h);
                    }
                    return Some(LRESULT(0));
                }
                let (cursor, (from, origin)) = (sys::cursor(), self.start.get());
                let (dx, dy) = ((cursor.0 - from.0) as f64, (cursor.1 - from.1) as f64);
                if !self.dragging.get() && dx.abs() + dy.abs() < 6. {
                    return Some(LRESULT(0));
                }
                if !self.dragging.replace(true) {
                    app().close_flyout();
                    run::cancel(self.resample.replace(0));
                    if self.live.get() {
                        backdrop::hold_full();
                    }
                }
                self.at.set((origin.0 + dx, origin.1 + dy));
                sys::place(h, origin.0 + dx, origin.1 + dy);
                self.live_glass();
            }
            WM_LBUTTONUP if self.pressed.get() => {
                let moved = self.release();
                unsafe {
                    let _ = ReleaseCapture();
                }
                if !moved {
                    app().toggle(&self);
                }
            }
            WM_CAPTURECHANGED => {
                self.release();
            }
            WM_MOUSELEAVE => tip::hide(),
            WM_RBUTTONUP => menu::show(actions(self.group, true)),
            _ => return None,
        }
        Some(LRESULT(0))
    }
}
pub fn track_leave(h: HWND) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
    unsafe {
        let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
    }
}
struct Zone(std::rc::Weak<Bubble>);
impl DropZone for Zone {
    fn over(&self, data: &IDataObject, _: i32, _: i32) -> u32 {
        self.0.upgrade().map_or(0, |b| app().drop_effect(data, b.group))
    }
    fn dropped(&self, data: &IDataObject, _: i32, _: i32) {
        if let Some(b) = self.0.upgrade() {
            app().receive_drop(b.group, data, true, None);
        }
    }
}
/// Menü einer Gruppe: an der Miniatur und in der Verwaltung
pub fn actions(group: Guid, settings: bool) -> Vec<Item> {
    use crate::core::loc::t;
    let shown = app().group(group).is_some_and(|g| g.show_name);
    let mut name = item(t("Name unter Bubble anzeigen", "Show name under bubble"), move || app().toggle_name(group));
    name.checked = shown;
    let add = Item {
        text: t("Hinzufügen", "Add"),
        sub: vec![
            item(t("Dateien / Verknüpfungen …", "Files / shortcuts …"), move || app().add_files(group, true)),
            item(t("Installierte App …", "Installed app …"), move || app().pick_app(group, true)),
            item(t("Ordner …", "Folder …"), move || app().add_folder(group, true)),
            item(t("Webadresse …", "Web address …"), move || app().add_web(group, None, true)),
        ],
        ..Default::default()
    };
    let mut list = vec![
        item(t("Umbenennen …", "Rename …"), move || app().rename(group)),
        name,
        line(),
        item(t("Auf dem Desktop finden", "Find on desktop"), move || app().show_desktop(Some(group))),
        add,
        line(),
        item(t("Bubble entfernen …", "Remove bubble …"), move || app().delete(group)),
    ];
    if settings {
        list.push(line());
        list.push(item(t("Einstellungen", "Settings"), || app().show_settings()));
    }
    list
}
pub const SHADE: Rgba = Rgba::argb(0x8CFFFFFF);
