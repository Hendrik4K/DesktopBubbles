//! Offener Ordner: Symbole starten, blättern, sortieren, herausziehen, ablegen.
use super::bubble::{Bubble, SHADE, draw_glass, draw_lens, fit, track_leave};
use super::look::{self, Tween, look, now};
use super::menu::{self, Item, item, tip};
use super::motion::{self, Frame, Motion, miniature_share};
use crate::app::app;
use crate::core::loc::t;
use crate::core::pages::{self, Pull};
use crate::core::spring::ease;
use crate::core::{AppEntry, Guid, Part as Glass, Spring, geometry};
use crate::win::access::{self, Deed, Id, Role, Source};
use crate::win::backdrop;
use crate::win::drag::{self, DropZone};
use crate::win::gfx::{BLACK, Canvas, Icon, Pixels, Rect, Surface, WHITE};
use crate::win::run::{self, Window};
use crate::win::{glass, mouse, shell, sys};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::IDataObject;
use windows::Win32::UI::Accessibility::{UIA_CONTROLTYPE_ID, UIA_WindowControlTypeId};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const EDGE: f64 = 23.;
/// So nah am Seitenrand blättert ein getragenes Symbol nach dieser Zeit weiter.
const NEAR: f64 = 30.;
const EDGE_HOLD: f64 = 650.;
/// Einrasten einer Seite: schwingt ein wenig über
const SNAP: Spring = Spring::new(0.4, 0.84);
struct Tile {
    entry: AppEntry,
    icon: Option<Rc<Icon>>,
    swell: Tween,
    /// Heller Grund als Tauschziel
    lit: Tween,
    /// Weg vom alten Platz nach einem Tausch
    glide: Option<(f64, f64, f64)>,
}
impl Tile {
    fn new(entry: AppEntry) -> Self {
        Self { entry, icon: None, swell: Tween::still(1.), lit: Tween::still(0.), glide: None }
    }
}
const GLIDE: Spring = Spring::new(0.36, 0.86);

/// Maße des Inhalts in DIP
#[derive(Clone, Copy, Default)]
pub struct Layout {
    pub width: f64,
    pub height: f64,
    pub columns: usize,
    step: f64,
    icon: f64,
    pub view: f64,
    /// Plätze je Seite und Zahl der Seiten
    pub per_page: usize,
    pub pages: usize,
}
/// Lage der Seiten
#[derive(Clone, Copy, PartialEq, Debug)]
enum Slide {
    Still,
    /// Am Zeiger: Lage und Zeigerstelle beim Zufassen, gewischter Weg in Seiten
    Held { from: f64, x: f64, way: f64 },
    /// Federt auf die Seite zu: Abstand, Geschwindigkeit, Beginn
    Snap { off: f64, speed: f64, start: f64 },
}
/// Letzte Messung beim Wischen: Zeit, Zeigerstelle, Seiten je Sekunde
#[derive(Clone, Copy, Default)]
struct Pace {
    at: f64,
    x: f64,
    speed: f64,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    Tile(usize),
    /// Punkt einer Seite
    Dot(usize),
    Glass,
}
pub struct Flyout {
    pub group: Guid,
    anchor: Rc<Bubble>,
    window: Cell<HWND>,
    pub scale: Cell<f64>,
    pub at: Cell<(f64, f64)>,
    pub layout: Cell<Layout>,
    tiles: RefCell<Vec<Tile>>,
    pub page: Cell<usize>,
    slide: Cell<Slide>,
    pace: Cell<Pace>,
    /// Gesammelte Rasten des Mausrads und Zeit des letzten Blätterns
    wheel: Cell<(f64, f64)>,
    pub liquid: bool,
    pub frosted: bool,
    frost: RefCell<Option<Pixels>>,
    lens: RefCell<Option<Pixels>>,
    background: RefCell<Option<glass::Backdrop>>,
    motion: RefCell<Option<Motion>>,
    canvas: RefCell<Option<(Surface, Rect)>>,
    pub captures: Cell<u32>,
    animation: Cell<u64>,
    auto: Cell<u64>,
    busy: Cell<bool>,
    closed: Cell<bool>,
    folding: Cell<bool>,
    pub prepared: Cell<bool>,
    settled: Cell<bool>,
    close_when_open: Cell<bool>,
    leave_when_open: Cell<bool>,
    force: Cell<bool>,
    hover: Cell<Option<usize>>,
    pub focus: Cell<usize>,
    /// Die Auswahl der Tastatur ist zu sehen, bis die Maus klickt.
    keys: Cell<bool>,
    // Drücken und Sortieren
    pressed: Cell<Option<usize>>,
    glass_press: Cell<bool>,
    down: Cell<(f64, f64)>,
    /// Laut WM_ACTIVATE das aktive Fenster
    awake: Cell<bool>,
    /// Lage der Seiten beim Drücken
    down_at: Cell<f64>,
    pub hold: Cell<u64>,
    pub sorting: Cell<bool>,
    sorting_since: Cell<f64>,
    pub picked: Cell<Option<usize>>,
    grow: Cell<Tween>,
    offset: Cell<(f64, f64)>,
    target: Cell<Option<usize>>,
    /// Helles Glas unter den Punkten
    bright: Cell<bool>,
    /// Wartet am Seitenrand mit einem getragenen Symbol: Richtung und Wecker
    edge: Cell<(isize, u64)>,
}
impl Flyout {
    pub fn new(anchor: Rc<Bubble>) -> Rc<Self> {
        let s = app().state.borrow().settings.clone();
        let group = anchor.group;
        let f = Rc::new(Self {
            group,
            anchor,
            window: Cell::default(),
            scale: Cell::new(1.),
            at: Cell::default(),
            layout: Cell::default(),
            tiles: RefCell::default(),
            page: Cell::new(0),
            slide: Cell::new(Slide::Still),
            pace: Cell::default(),
            wheel: Cell::default(),
            liquid: s.style(Glass::Folder).liquid,
            frosted: s.frosted(),
            frost: RefCell::default(),
            lens: RefCell::default(),
            background: RefCell::default(),
            motion: RefCell::default(),
            canvas: RefCell::default(),
            captures: Cell::new(0),
            animation: Cell::new(0),
            auto: Cell::new(0),
            busy: Cell::new(false),
            closed: Cell::new(false),
            folding: Cell::new(false),
            prepared: Cell::new(false),
            settled: Cell::new(false),
            close_when_open: Cell::new(false),
            leave_when_open: Cell::new(false),
            force: Cell::new(false),
            hover: Cell::new(None),
            focus: Cell::new(0),
            keys: Cell::new(false),
            pressed: Cell::new(None),
            glass_press: Cell::new(false),
            down: Cell::default(),
            awake: Cell::new(false),
            down_at: Cell::new(0.),
            hold: Cell::new(0),
            sorting: Cell::new(false),
            sorting_since: Cell::new(0.),
            picked: Cell::new(None),
            grow: Cell::new(Tween::still(1.)),
            offset: Cell::default(),
            target: Cell::new(None),
            bright: Cell::new(true),
            edge: Cell::default(),
        });
        let name = app().group(group).map(|g| g.name).unwrap_or_default();
        f.window.set(menu::layered(f.clone(), &name, WINDOW_EX_STYLE(0)));
        f
    }
    pub fn hwnd(&self) -> HWND {
        self.window.get()
    }
    pub fn anchor(&self) -> Rc<Bubble> {
        self.anchor.clone()
    }
    fn animate(&self) -> bool {
        look::animations(&app().state.borrow().settings) && !app().exiting()
    }
    pub fn animating(&self) -> bool {
        self.motion.borrow().is_some()
    }
    pub fn opening(&self) -> bool {
        !self.settled.get() && !self.closed.get()
    }
    /// Faltet sich gerade zusammen oder ist schon zu
    pub fn folding(&self) -> bool {
        self.folding.get() || self.closed.get()
    }
    pub fn closed(&self) -> bool {
        self.closed.get()
    }
    pub fn has_sample(&self) -> bool {
        self.lens.borrow().is_some() || self.frost.borrow().is_some()
    }
    /// Aktiv heißt: Windows hat es gemeldet, und der Ordner steht im Vordergrund. Der Vordergrund allein genügt nicht:
    /// Die Bubbles gehören dem Desktopfenster. Bei einem Klick auf den Desktop kommt deshalb erst WM_ACTIVATE (inaktiv),
    /// und GetForegroundWindow nennt noch einige Millisekunden lang den Ordner.
    pub fn is_active(&self) -> bool {
        self.awake.get() && sys::foreground() == self.hwnd()
    }
    /// Dem aktiven Fenster meldet Windows das Verlassen (WM_ACTIVATE). Lehnt Windows dem Ordner den Vordergrund ab,
    /// käme diese Meldung nie; nur dann hört er selbst auf Klicks daneben.
    fn watch_clicks(&self) {
        if self.closed.get() || self.folding.get() || self.is_active() { mouse::stop(self.hwnd()) } else { mouse::listen(self.hwnd()) }
    }
    /// Irgendwo wurde ein Mausknopf gedrückt, während der Ordner nicht das aktive Fenster ist.
    pub fn clicked(self: &Rc<Self>, x: i32, y: i32) {
        if self.closed.get() || self.folding.get() || self.busy.get() || menu::is_open() {
            return;
        }
        // Wie bei der Miniatur selbst: Solange der Ordner aufgeht, zählt ein zweiter Klick auf sie nicht.
        if self.opening() && self.anchor.window_bounds().contains(x as f64, y as f64) {
            return;
        }
        let under = unsafe { WindowFromPoint(windows::Win32::Foundation::POINT { x, y }) };
        // Eine andere Bubble entscheidet selbst, was ihr Klick bedeutet.
        if under == self.hwnd() || app().bubbles().iter().any(|b| b.hwnd() == under) {
            return;
        }
        self.leave();
    }
    fn leave(self: &Rc<Self>) {
        if self.opening() { self.leave_when_open.set(true) } else { self.close() }
    }
    fn mouse_over(&self) -> bool {
        let (x, y) = sys::cursor();
        !self.closed.get() && unsafe { WindowFromPoint(windows::Win32::Foundation::POINT { x, y }) == self.hwnd() }
    }

    // ---- Öffnen und Schließen
    pub fn show(self: &Rc<Self>) {
        let animate = self.animate();
        if !animate {
            self.anchor.set_expanded(true);
        }
        self.populate();
        self.place();
        let h = self.hwnd();
        drag::accept_drops(h, Rc::new(Zone(Rc::downgrade(self))));
        unsafe {
            let _ = ShowWindow(h, SW_SHOWNA);
            let _ = SetForegroundWindow(h);
            let _ = SetFocus(Some(h));
        }
        self.watch_clicks();
        if !self.liquid && !self.frosted {
            let me = self.clone();
            return run::post(move || me.reveal());
        }
        // Die Miniatur ist noch zu sehen und liegt oft unter dem Ordner: Sie bleibt aus der Aufnahme heraus.
        let cover = backdrop::without(self.anchor.hwnd());
        let excluded = cover.is_none() && sys::exclude_from_capture(self.anchor.hwnd(), true);
        if cover.is_none() && !excluded {
            self.anchor.set_expanded(true);
        }
        self.clone().sample_when_quiet(0, cover, excluded);
    }
    fn sample_when_quiet(self: Rc<Self>, tries: u32, cover: Option<backdrop::Cover>, excluded: bool) {
        // Ein Ordner, der woanders noch zuklappt, darf nicht in dieses Glas geraten.
        if tries < 16 && motion::active() && !self.closed.get() {
            run::after(50., move || self.sample_when_quiet(tries + 1, cover, excluded));
            return;
        }
        run::post(move || {
            if !self.closed.get() {
                sys::flush_composition();
                self.captures.set(self.captures.get() + 1);
                self.sample();
            }
            drop(cover);
            if excluded {
                sys::exclude_from_capture(self.anchor.hwnd(), false);
            }
            if !self.closed.get() {
                self.reveal();
            }
        });
    }
    pub fn bounds(&self) -> Rect {
        let (l, (x, y), k) = (self.layout.get(), self.at.get(), self.scale.get());
        Rect::new(x, y, (l.width * k).round_ties_even(), (l.height * k).round_ties_even())
    }
    fn radius(&self) -> f64 {
        let l = self.layout.get();
        geometry::radius(app().state.borrow().settings.style(Glass::Folder).roundness, l.width, l.height)
    }
    /// Eine Aufnahme für den Ordner und, wenn er sich bewegt, für den ganzen Weg ab der Miniatur
    fn sample(&self) {
        let (bounds, k) = (self.bounds(), self.scale.get());
        if !self.liquid {
            let Some(s) = backdrop::capture(bounds) else { return };
            let soft = glass::soften(&s.pixels, 24.);
            *self.frost.borrow_mut() = Some(backdrop::crop(&soft, bounds.x as i32 - s.x, bounds.y as i32 - s.y, bounds.width as i32, bounds.height as i32));
            return;
        }
        let area = if self.animate() { motion::path(self.anchor.tile_bounds(), bounds) } else { bounds };
        let Some(s) = backdrop::capture(area) else { return };
        let b = glass::prepare(&s.pixels, k, s.x as f64, s.y as f64);
        let options = {
            let a = app();
            let state = a.state.borrow();
            look::liquid(&state.settings, Glass::Folder, state.group(self.group), self.radius() * k, k)
        };
        *self.lens.borrow_mut() = Some(glass::render(&b, bounds.x - b.x, bounds.y - b.y, bounds.width as usize, bounds.height as usize, &options, 1.));
        *self.background.borrow_mut() = Some(b);
    }
    fn reveal(self: &Rc<Self>) {
        if self.closed.get() || self.folding.get() {
            self.prepared.set(true);
            return;
        }
        if self.animate() && self.anchor.tile_bounds().width > 0. {
            self.start(true);
        } else {
            self.paint();
            self.anchor.set_expanded(true);
            self.landed();
        }
        self.prepared.set(true);
        self.arm_auto_close();
    }
    fn start(self: &Rc<Self>, open: bool) {
        self.slide.set(Slide::Still);
        let (from, to, k) = (self.anchor.tile_bounds(), self.bounds(), self.scale.get());
        let s = app().state.borrow().settings.clone();
        let icons = {
            let tiles = self.tiles.borrow();
            let icon = |i: usize| {
                let r = self.icon_rect(i);
                Rect::new(to.x + r.x * k, to.y + r.y * k, r.width * k, r.height * k)
            };
            let seen = |i: usize| self.page_of(i) == self.page.get();
            tiles.iter().enumerate().filter(|(i, _)| seen(*i) || *i < 9).filter_map(|(i, t)| Some((i, t.icon.clone()?, seen(i).then(|| icon(i))))).collect()
        };
        let radii = (geometry::radius(s.corner_roundness, from.width, from.height), self.radius() * k);
        let m = Motion::new(open, from, to, radii, self.anchor.grid(), icons);
        let area = motion::path(from, to);
        *self.canvas.borrow_mut() = Some((Surface::new(area.width as i32, area.height as i32), area));
        *self.motion.borrow_mut() = Some(m);
        self.pass_clicks(true);
        if open && self.layout.get().pages > 1 {
            self.render(); // Die Punkte erscheinen schon unterwegs und brauchen dafür die Helligkeit des Glases.
        }
        // Das erste Bild sieht genau aus wie die Miniatur; danach tritt sie zur Seite.
        self.paint_motion();
        if open {
            self.anchor.set_expanded(true);
        }
        let me = self.clone();
        run::animate(move || me.paint_motion());
    }
    /// Während der Bewegung gehen Klicks durch das Fenster hindurch.
    fn pass_clicks(&self, through: bool) {
        unsafe {
            let ex = GetWindowLongPtrW(self.hwnd(), GWL_EXSTYLE) as u32;
            let next = if through { ex | WS_EX_TRANSPARENT.0 } else { ex & !WS_EX_TRANSPARENT.0 };
            SetWindowLongPtrW(self.hwnd(), GWL_EXSTYLE, next as isize);
        }
    }
    fn paint_motion(self: &Rc<Self>) -> bool {
        if self.closed.get() {
            return false;
        }
        let (frame, opening) = {
            let m = self.motion.borrow();
            let Some(m) = m.as_ref() else { return false };
            let frame = m.at(m.clock(now()));
            if !(frame.last && m.opening()) {
                self.draw_motion(m, &frame);
            }
            (frame.last, m.opening())
        };
        if !frame {
            return true;
        }
        if opening {
            self.motion.borrow_mut().take();
            self.canvas.borrow_mut().take();
            self.paint();
            self.pass_clicks(false);
            self.landed();
        } else {
            self.anchor.set_expanded(false);
            self.finish();
        }
        false
    }
    fn draw_motion(&self, m: &Motion, f: &Frame) {
        let canvas = self.canvas.borrow();
        let Some((surface, area)) = canvas.as_ref() else { return };
        let k = self.scale.get();
        let dip = |r: Rect| Rect::new((r.x - area.x) / k, (r.y - area.y) / k, r.width / k, r.height / k);
        let (s, g) = {
            let a = app();
            let state = a.state.borrow();
            (state.settings.clone(), state.group(self.group).cloned())
        };
        let lens = self.live_lens(f, &s, g.as_ref());
        surface.draw(k, true, |c| {
            let (r, radius) = (dip(f.glass), f.radius / k);
            if let Some(lens) = lens.as_ref().filter(|_| s.liquid_glass) {
                let opacity = s.opacity + (s.folder_opacity() - s.opacity) * f.p;
                draw_lens(c, r, radius, lens, opacity, 1.);
            } else {
                let mini = miniature_share(f.p);
                let blob = ((1. - mini) * 1.6).clamp(0., 1.);
                let all = Rect::new(0., 0., area.width / k, area.height / k);
                c.layer(all, None, blob, None, || match &lens {
                    Some(lens) => draw_lens(c, r, radius, lens, s.folder_opacity(), 1.),
                    None => self.draw_ground(c, r, radius),
                });
                // Trägt die Bubble ein anderes Glas als ihr Ordner, geht eines ins andere über.
                let own = self.anchor.lens().filter(|_| s.liquid_glass);
                c.layer(all, None, mini, None, || draw_glass(c, r, radius, &look::bubble_glass(&s, g.as_ref()), &look::bubble_rim(&s), own.as_ref().map(|l| (l, s.opacity))));
            }
            for (track, (r, opacity)) in m.tracks.iter().zip(&f.icons) {
                c.icon(&track.icon, dip(*r), *opacity);
            }
            let l = self.layout.get();
            let dots = ((f.p - 0.75) / 0.25).clamp(0., 1.);
            if l.pages > 1 && dots > 0. {
                c.layer(r, None, dots, None, || c.moved(r.x, r.y, || draw_dots(c, r.width, r.height, radius, foot(l.step, l.icon), l.pages, self.page.get() as f64, self.bright.get())));
            }
        });
        surface.present(self.hwnd(), area.x as i32, area.y as i32, 1.);
    }
    /// Reisendes Liquid Glass; große Flächen unterwegs in halber Auflösung
    fn live_lens(&self, f: &Frame, s: &crate::core::BubbleSettings, g: Option<&crate::core::BubbleGroup>) -> Option<Pixels> {
        let b = self.background.borrow();
        let b = b.as_ref()?;
        let r = f.glass;
        if r.width < 2. || r.height < 2. {
            return None;
        }
        let mut options = look::liquid(s, Glass::Folder, g, f.radius, self.scale.get());
        if s.liquid_glass {
            let from = look::liquid(s, Glass::Bubble, g, f.radius, self.scale.get());
            options.strength = from.strength + (options.strength - from.strength) * f.p;
            options.tint = from.tint.mix(options.tint, f.p);
        }
        let resolution = if r.width * r.height > 60_000. && f.p > 0.03 && f.p < 0.97 { 0.5 } else { 1. };
        Some(glass::render(b, r.x - b.x, r.y - b.y, r.width.round_ties_even() as usize, r.height.round_ties_even() as usize, &options, resolution))
    }
    fn landed(self: &Rc<Self>) {
        if self.settled.replace(true) || self.closed.get() || self.folding.get() {
            return;
        }
        self.watch_clicks();
        if self.close_when_open.get() || self.leave_when_open.get() && !self.is_active() && !self.busy.get() && !menu::is_open() {
            let me = self.clone();
            run::post(move || me.close());
        }
    }
    /// Schließt auf Wunsch der App: ein laufendes Öffnen kehrt sofort um.
    pub fn close_now(self: &Rc<Self>) {
        self.force.set(true);
        self.close();
    }
    pub fn close(self: &Rc<Self>) {
        if self.closed.get() || self.folding.get() {
            return;
        }
        if !self.animate() {
            self.anchor.set_expanded(false);
            return self.finish();
        }
        if self.opening() && !self.force.get() {
            self.close_when_open.set(true);
            return;
        }
        self.folding.set(true);
        mouse::stop(self.hwnd());
        tip::hide();
        if self.sorting.get() { self.stop_sorting() } else { self.cancel_press() }
        if let Some(m) = self.motion.borrow_mut().as_mut() {
            m.reverse(now());
            return;
        }
        if !self.settled.get() {
            // Noch nichts zu sehen: ohne Bewegung gehen.
            self.anchor.set_expanded(false);
            return self.finish();
        }
        self.start(false);
    }
    fn finish(self: &Rc<Self>) {
        if self.closed.replace(true) {
            return;
        }
        run::cancel(self.auto.replace(0));
        run::cancel(self.hold.replace(0));
        run::cancel(self.animation.replace(0));
        run::cancel(self.edge.take().1);
        mouse::stop(self.hwnd());
        tip::hide();
        drag::refuse_drops(self.hwnd());
        app().flyout_closed(self);
        unsafe {
            let _ = DestroyWindow(self.hwnd());
        }
        let me = self.clone();
        // Erst nach dem laufenden Bild freigeben, das die Bewegung noch in der Hand hält
        run::post(move || {
            me.motion.borrow_mut().take();
            me.canvas.borrow_mut().take();
            me.frost.borrow_mut().take();
            me.lens.borrow_mut().take();
            me.background.borrow_mut().take();
        });
    }
    pub fn arm_auto_close(self: &Rc<Self>) {
        run::cancel(self.auto.replace(0));
        let s = app().state.borrow().settings.clone();
        if !s.auto_close_folders || self.closed.get() || self.folding.get() || !self.prepared.get() || self.mouse_over() {
            return;
        }
        let me = self.clone();
        self.auto.set(run::after(s.auto_close_seconds.clamp(1, 120) as f64 * 1000., move || {
            me.auto.set(0);
            // Nie mitten in etwas: auf die nächste Ruhe warten.
            if me.busy.get() || menu::is_open() || me.sorting.get() || me.hold.get() != 0 || me.swiping() || me.mouse_over() || me.animating() {
                return me.arm_auto_close();
            }
            if app().is_current(&me) { app().close_flyout() } else { me.close() }
        }));
    }
    pub fn auto_close_armed(&self) -> bool {
        self.auto.get() != 0
    }

    // ---- Aufbau
    fn place(&self) {
        let a = self.anchor.window_bounds();
        let monitor = sys::monitor_at(a.x + a.width / 2., a.y + a.height / 2.);
        self.place_in(monitor.work, sys::monitor_scale(&monitor));
    }
    /// Richtet den Ordner in einem Arbeitsbereich mit dieser Skalierung ein.
    pub fn place_in(&self, work: Rect, k: f64) {
        let a = self.anchor.window_bounds();
        self.scale.set(k);
        self.arrange(work);
        let b = self.bounds();
        self.at.set(geometry::flyout(a, b.width, b.height, work));
        let (x, y) = self.at.get();
        self.at.set((x.round_ties_even(), y.round_ties_even()));
    }
    fn arrange(&self, work: Rect) {
        let k = self.scale.get();
        let px = |v: f64| (v * k).round_ties_even() / k;
        let s = app().state.borrow().settings.clone();
        let count = self.tiles.borrow().len();
        let width = (s.columns as f64 * s.tile_size + 48.).min((work.width / k - 24.).max(180.));
        let limit = ((work.height / k - 28.).max(100.) - 48.).max(80.);
        let step = px(s.tile_size);
        // Kleine Bildschirme bekommen weniger Spalten oder Reihen und dafür mehr Seiten; gezeigt wird immer alles.
        let columns = (((width - 2. * EDGE) / step + 1e-6).floor() as usize).max(1);
        let most = ((limit / step + 1e-6).floor() as usize).clamp(1, pages::ROWS);
        let per_page = columns * most;
        let pages = pages::count(count, per_page);
        // Alle Reihen stehen immer, auch leer: Der Ordner ändert seine Größe nicht mit dem Inhalt.
        let view = (most as f64 * step).min(limit);
        self.layout.set(Layout { width: px(width), height: px(view + 2. * EDGE), columns, step, icon: px((s.tile_size * 72. / 116.).min(112.)), view, per_page, pages });
        if self.page.get() >= pages {
            self.page.set(pages - 1);
            self.slide.set(Slide::Still);
        }
        self.focus_on_page();
    }
    pub fn populate(self: &Rc<Self>) {
        self.cancel_press();
        let items = app().group(self.group).map(|g| g.items).unwrap_or_default();
        *self.tiles.borrow_mut() = items.into_iter().map(Tile::new).collect();
        let targets: Vec<(Guid, String)> = self.tiles.borrow().iter().map(|t| (t.entry.id, app().resolve(&t.entry.target))).collect();
        let width = (app().state.borrow().settings.tile_size * 72. / 116.).min(112.) * self.anchor.scale();
        for (i, (id, target)) in targets.into_iter().enumerate() {
            let me = Rc::downgrade(self);
            let icon = shell::icon(&target, width, move |icon| {
                let Some(me) = me.upgrade() else { return };
                if let Some(t) = me.tiles.borrow_mut().iter_mut().find(|t| t.entry.id == id) {
                    t.icon = icon;
                }
                me.repaint();
            });
            self.tiles.borrow_mut()[i].icon = icon;
        }
        self.hover.set(None);
    }
    /// Nach Änderungen am Inhalt: neu füllen, einpassen und zeichnen
    pub fn refresh(self: &Rc<Self>) {
        if self.closed.get() || self.folding.get() {
            return;
        }
        let known: Vec<Guid> = self.tiles.borrow().iter().map(|t| t.entry.id).collect();
        self.populate();
        let old = self.bounds();
        self.place();
        // Was gerade dazugekommen ist, soll man auch sehen.
        let new = self.tiles.borrow().iter().rposition(|t| !known.contains(&t.entry.id));
        if let Some(page) = new.map(|i| self.page_of(i)).filter(|p| *p != self.page.get()) {
            self.turn(page, 0.);
        }
        if self.bounds() != old && self.settled.get() {
            // Das Glas zeigt den Hintergrund an seiner Stelle; bei neuer Größe rechnet es aus derselben Aufnahme.
            self.relens();
        }
        self.repaint();
    }
    fn relens(&self) {
        let b = self.background.borrow();
        let Some(b) = b.as_ref() else { return };
        let (r, k) = (self.bounds(), self.scale.get());
        let a = app();
        let state = a.state.borrow();
        let o = look::liquid(&state.settings, Glass::Folder, state.group(self.group), self.radius() * k, k);
        *self.lens.borrow_mut() = Some(glass::render(b, r.x - b.x, r.y - b.y, r.width as usize, r.height as usize, &o, 1.));
    }
    pub fn tile_rect(&self, i: usize) -> Rect {
        let l = self.layout.get();
        let (slot, columns) = (i % l.per_page.max(1), l.columns.max(1));
        let aside = (self.page_of(i) as f64 - self.position()) * l.width;
        Rect::new(EDGE + aside + (slot % columns) as f64 * l.step, EDGE + (slot / columns) as f64 * l.step, l.step, l.step)
    }
    pub fn icon_rect(&self, i: usize) -> Rect {
        let (t, l, k) = (self.tile_rect(i), self.layout.get(), self.scale.get());
        let gap = ((l.step - l.icon) / 2. * k).round_ties_even() / k;
        Rect::new(t.x + gap, t.y + gap, l.icon, l.icon)
    }
    fn view(&self) -> Rect {
        let l = self.layout.get();
        Rect::new(EDGE, EDGE, l.width - 2. * EDGE, l.view)
    }
    pub fn dot(&self, page: usize) -> Dot {
        let l = self.layout.get();
        Dot::new(page, l.pages, l.width, l.height, self.radius(), foot(l.step, l.icon))
    }
    fn hit(&self, x: f64, y: f64) -> Part {
        let l = self.layout.get();
        // Die Punkte stehen im freien Rand der untersten Kacheln und gehen ihnen vor.
        let first = self.dot(0);
        let i = ((x - first.x) / first.gap + 0.5).floor();
        if l.pages > 1 && y >= first.y - first.size / 2. - 4. && y < l.height && i >= 0. && i < l.pages as f64 {
            return Part::Dot(i as usize);
        }
        self.tile_at(x, y).map_or(Part::Glass, Part::Tile)
    }
    /// Die Kachel an dieser Stelle, auch unter den Punkten; so zählt sie beim Ablegen und Sortieren.
    fn tile_at(&self, x: f64, y: f64) -> Option<usize> {
        let n = self.tiles.borrow().len();
        (0..n).find(|i| self.view().contains(x, y) && self.tile_rect(*i).contains(x, y))
    }
    fn point(&self) -> (f64, f64) {
        self.inside(sys::cursor())
    }
    /// Wo der Zeiger war, als die Meldung entstand. Nach einem Stocken steht er längst woanders.
    fn sent(&self, lp: LPARAM) -> (f64, f64) {
        let (x, y) = sys::signed_point(lp);
        let mut p = POINT { x: x as i32, y: y as i32 };
        unsafe {
            let _ = ClientToScreen(self.hwnd(), &mut p);
        }
        self.inside((p.x, p.y))
    }
    fn inside(&self, (x, y): (i32, i32)) -> (f64, f64) {
        let ((l, t), k) = (self.at.get(), self.scale.get());
        ((x as f64 - l) / k, (y as f64 - t) / k)
    }

    // ---- Seiten
    pub fn page_of(&self, i: usize) -> usize {
        i / self.layout.get().per_page.max(1)
    }
    /// Lage in Seiten; zwischen zwei Seiten eine gebrochene Zahl
    pub fn position(&self) -> f64 {
        match self.slide.get() {
            Slide::Still => self.page.get() as f64,
            Slide::Held { from, way, .. } => pages::drag(from + way, self.layout.get().pages),
            Slide::Snap { off, speed, start } => self.page.get() as f64 + SNAP.left(off, speed, now() - start),
        }
    }
    pub fn swiping(&self) -> bool {
        matches!(self.slide.get(), Slide::Held { .. })
    }
    pub fn sliding(&self) -> bool {
        self.slide.get() != Slide::Still
    }
    /// Beendet das Einrasten, sobald kein halber Bildpunkt mehr fehlt. `true`, wenn es gerade zu Ende ging.
    fn arrived(&self) -> bool {
        let Slide::Snap { off, speed, start } = self.slide.get() else { return false };
        let left = (-SNAP.damping * std::f64::consts::TAU / SNAP.response * (now() - start)).exp() * 2. * (off.abs() + speed.abs() * SNAP.response / 3.);
        let done = left * self.layout.get().width * self.scale.get() < 0.5;
        if done {
            self.slide.set(Slide::Still);
        }
        done
    }
    /// Blättert zu einer Seite; die Bewegung geht vom jetzigen Stand mit `speed` weiter.
    pub fn turn(self: &Rc<Self>, page: usize, speed: f64) {
        let at = self.position();
        let page = page.min(self.layout.get().pages.max(1) - 1);
        self.page.set(page);
        let off = at - page as f64;
        let still = !self.animate() || !self.settled.get() || off == 0. && speed == 0.;
        self.slide.set(if still { Slide::Still } else { Slide::Snap { off, speed, start: now() } });
        self.focus_on_page();
        self.set_hover(None);
        // Das Ziel eines getragenen Symbols lag auf der alten Seite. Das neue steht erst fest, wenn die Seite steht.
        self.aim_at(None);
        tip::hide();
        self.run_animation();
        if still {
            self.under_mouse();
        }
    }
    fn turn_by(self: &Rc<Self>, by: isize) -> bool {
        let to = self.page.get() as isize + by;
        let there = !self.opening() && !self.swiping() && (0..self.layout.get().pages as isize).contains(&to);
        if there {
            self.turn(to as usize, 0.);
        }
        there
    }
    /// Die Auswahl der Tastatur liegt immer auf der sichtbaren Seite.
    fn focus_on_page(&self) {
        let n = self.tiles.borrow().len();
        if self.page_of(self.focus.get()) != self.page.get() || self.focus.get() >= n {
            self.focus.set((self.page.get() * self.layout.get().per_page).min(n.saturating_sub(1)));
        }
    }
    /// Nach dem Blättern liegt ein anderes Symbol unter dem ruhenden Zeiger.
    fn under_mouse(self: &Rc<Self>) {
        if self.settled.get() && (self.picked.get().is_some() || self.pressed.get().is_none() && !self.glass_press.get() && self.mouse_over()) {
            self.mouse_moved();
        }
    }
    fn begin_swipe(self: &Rc<Self>, x: f64) {
        run::cancel(self.hold.replace(0));
        self.glass_press.set(false);
        self.slide.set(Slide::Held { from: self.position(), x, way: 0. });
        self.pace.set(Pace { at: now(), x, speed: 0. });
        self.set_hover(None);
        tip::hide();
    }
    fn swipe(self: &Rc<Self>, x: f64, y: f64) {
        let Slide::Held { from, x: start, .. } = self.slide.get() else { return };
        let l = self.layout.get();
        if let Some(i) = self.pressed.get().filter(|_| pages::away(x, y, l.width, l.height)) {
            return self.export(i);
        }
        self.slide.set(Slide::Held { from, x: start, way: (start - x) / l.width });
        let (p, t) = (self.pace.get(), now());
        if t - p.at >= 0.008 {
            let speed = (p.x - x) / l.width / (t - p.at);
            self.pace.set(Pace { at: t, x, speed: if t - p.at > 0.1 { speed } else { p.speed * 0.4 + speed * 0.6 } });
        }
        self.repaint();
    }
    /// Loslassen nach dem Wischen: einrasten, nie starten oder schließen
    fn release(self: &Rc<Self>) {
        let Slide::Held { way, .. } = self.slide.get() else { return };
        let p = self.pace.get();
        let speed = if now() - p.at > 0.08 { 0. } else { p.speed.clamp(-8., 8.) };
        self.pressed.set(None);
        self.turn(pages::land(self.page.get(), way, speed, self.layout.get().pages), speed);
    }
    /// Ein getragenes Symbol wartet am Seitenrand: nach kurzer Zeit kommt die nächste Seite.
    fn lean(self: &Rc<Self>, x: f64, y: f64) {
        let l = self.layout.get();
        let inside = y > -NEAR && y < l.height + NEAR;
        let way = if inside && x < NEAR {
            -1
        } else if inside && x > l.width - NEAR {
            1
        } else {
            0
        };
        let way = if (0..l.pages as isize).contains(&(self.page.get() as isize + way)) { way } else { 0 };
        let (old, timer) = self.edge.get();
        if way == old {
            return;
        }
        run::cancel(timer);
        let me = self.clone();
        let wait = || {
            run::after(EDGE_HOLD, move || {
                me.edge.set((0, 0));
                if me.picked.get().is_some() {
                    me.turn_by(way);
                    me.mouse_moved();
                }
            })
        };
        self.edge.set((way, if way == 0 { 0 } else { wait() }));
    }
    /// Blättern verschiebt den Platz eines getragenen Symbols, nicht das Symbol am Zeiger.
    fn turned_away(&self) -> f64 {
        (self.position() - self.down_at.get()) * self.layout.get().width
    }

    // ---- Zeichnen
    fn draw_ground(&self, c: &Canvas, r: Rect, radius: f64) {
        let a = app();
        let state = a.state.borrow();
        let (s, g) = (&state.settings, state.group(self.group));
        if let Some(lens) = self.lens.borrow().as_ref() {
            return draw_lens(c, r, radius, lens, s.folder_opacity(), 1.);
        }
        let rim = look::part_rim(s, Glass::Folder);
        if let Some(frost) = self.frost.borrow().as_ref() {
            c.image_round(frost, r.inset(0.5), radius, 1.);
        }
        c.border(r, radius, 1., &look::folder_glass(s, g), &rim);
    }
    pub fn repaint(self: &Rc<Self>) {
        if self.settled.get() && !self.animating() {
            self.paint();
            access::notice(self.clone());
        }
    }
    fn paint(&self) {
        if self.closed.get() {
            return;
        }
        let b = self.bounds();
        self.render().present(self.hwnd(), b.x as i32, b.y as i32, 1.);
    }
    fn render(&self) -> Surface {
        let (b, l, k) = (self.bounds(), self.layout.get(), self.scale.get());
        let s = Surface::new(b.width as i32, b.height as i32);
        s.draw(k, true, |c| self.draw(c));
        if l.pages > 1 {
            let d = self.dot(0);
            self.bright.set(bright(&s, ((d.y - d.size) * k) as usize, ((d.y + d.size) * k) as usize));
            s.draw(k, false, |c| draw_dots(c, l.width, l.height, self.radius(), foot(l.step, l.icon), l.pages, self.position(), self.bright.get()));
        }
        s
    }
    /// Der ruhende Ordner als Bild, für den Bildvergleich
    pub fn pixels(&self) -> Option<Pixels> {
        Some(self.render().pixels())
    }
    fn draw(&self, c: &Canvas) {
        let l = self.layout.get();
        self.draw_ground(c, Rect::new(0., 0., l.width, l.height), self.radius());
        let icons = || {
            let tiles = self.tiles.borrow();
            let top = |i: &usize| self.picked.get() == Some(*i) || tiles[*i].glide.is_some();
            let (above, below): (Vec<usize>, Vec<usize>) = (0..tiles.len()).partition(top);
            for i in below.into_iter().chain(above) {
                self.draw_tile(c, i, &tiles[i]);
            }
        };
        if l.pages > 1 && (self.sliding() || self.picked.get().is_some()) {
            // Unterwegs reicht eine Seite bis an den Rand des Glases.
            c.layer(Rect::new(0., 0., l.width, l.height), Some(self.radius()), 1., None, icons);
        } else {
            c.clip(self.view(), icons);
        }
    }
    /// Rahmen um das Symbol, das Enter startet; erst zu sehen, wenn die Tastatur im Spiel ist
    fn draw_focus(&self, c: &Canvas, r: Rect) {
        let (r, look) = (r.inset(4.), look());
        if look.contrast {
            return c.stroke(r, 14., 3., &look.ink.into());
        }
        c.stroke(r, 14., 4., &BLACK.fade(0.45).into());
        c.stroke(r.inset(1.), 13., 2., &WHITE.into());
    }
    fn draw_tile(&self, c: &Canvas, i: usize, t: &Tile) {
        let r = self.tile_rect(i);
        let picked = self.picked.get() == Some(i);
        if !picked && t.glide.is_none() && (r.right() < 0. || r.x > self.layout.get().width) {
            return;
        }
        if self.keys.get() && self.focus.get() == i {
            self.draw_focus(c, r);
        }
        let lit = t.lit.value();
        if lit > 0. {
            c.fill(r, 16., &SHADE.fade(lit).into());
        }
        let Some(icon) = &t.icon else { return };
        let (cx, cy) = r.center();
        let (mut dx, mut dy) = (0., 0.);
        if let Some((x, y, start)) = t.glide {
            let left = 1. - GLIDE.value(now() - start);
            (dx, dy) = (x * left, y * left);
        }
        let (mut size, mut angle) = (t.swell.value(), 0.);
        if picked {
            size *= self.grow.get().value();
            let (x, y) = self.offset.get();
            (dx, dy) = (dx + x * t.swell.value() + self.turned_away(), dy + y * t.swell.value());
        } else if self.sorting.get() && self.animate() {
            angle = wiggle(i, now() - self.sorting_since.get());
        }
        let at = fit(self.icon_rect(i), icon.aspect());
        let still = size == 1. && angle == 0. && dx == 0. && dy == 0.;
        if still {
            return c.icon(icon, at, 1.);
        }
        c.moved(dx, dy, || c.scaled(size, size, cx, cy, || c.turned(angle, cx, cy, || c.icon(icon, at, 1.))));
    }
    fn moving(&self) -> bool {
        let end = GLIDE.settle_time();
        let mut tiles = self.tiles.borrow_mut();
        for t in tiles.iter_mut() {
            if t.glide.is_some_and(|g| now() - g.2 > end) {
                t.glide = None;
            }
        }
        matches!(self.slide.get(), Slide::Snap { .. }) || (self.sorting.get() && self.animate()) || !self.grow.get().done() || tiles.iter().any(|t| !t.swell.done() || !t.lit.done() || t.glide.is_some())
    }
    fn run_animation(self: &Rc<Self>) {
        self.repaint();
        if self.animation.get() != 0 || self.closed.get() {
            return;
        }
        let me = self.clone();
        self.animation.set(run::animate(move || {
            let arrived = me.arrived();
            let more = me.moving() && !me.closed.get();
            me.repaint();
            if !more {
                me.animation.set(0);
            }
            if arrived && !me.closed.get() && !me.folding.get() {
                me.under_mouse();
            }
            more
        }));
    }
    fn set_hover(self: &Rc<Self>, next: Option<usize>) {
        if self.hover.replace(next) == next {
            return;
        }
        for (i, t) in self.tiles.borrow_mut().iter_mut().enumerate() {
            if Some(i) == next { t.swell.aim(1.12, 200., ease::cubic_out) } else { t.swell.aim(1., 300., ease::cubic_out) }
        }
        self.run_animation();
    }

    // ---- Sortieren
    fn begin_press(self: &Rc<Self>, i: usize) {
        self.cancel_press();
        self.pressed.set(Some(i));
        if self.sorting.get() {
            return self.pick(i);
        }
        let me = self.clone();
        self.hold.set(run::after(500., move || {
            me.hold.set(0);
            let Some(i) = me.pressed.get().filter(|_| me.is_active()) else { return };
            me.sorting.set(true);
            me.sorting_since.set(now());
            tip::hide();
            me.pick(i);
        }));
    }
    fn pick(self: &Rc<Self>, i: usize) {
        self.picked.set(Some(i));
        self.offset.set((0., 0.));
        self.grow.set(if self.animate() { Tween::new(1.06, 1.12, 180., ease::cubic_out) } else { Tween::still(1.12) });
        self.run_animation();
    }
    fn aim_at(self: &Rc<Self>, next: Option<usize>) {
        let old = self.target.replace(next);
        if old == next {
            return;
        }
        let ms = if self.animate() { 180. } else { 0. };
        let mut tiles = self.tiles.borrow_mut();
        if let Some(t) = old.and_then(|i| tiles.get_mut(i)) {
            t.lit.aim(0., 220., ease::linear);
        }
        if let Some(t) = next.and_then(|i| tiles.get_mut(i)) {
            t.lit = Tween::new(0., 1., ms, ease::linear);
        }
        drop(tiles);
        self.run_animation();
    }
    fn cancel_press(self: &Rc<Self>) {
        run::cancel(self.hold.replace(0));
        run::cancel(self.edge.take().1);
        self.aim_at(None);
        self.picked.set(None);
        self.offset.set((0., 0.));
        self.grow.set(Tween::still(1.));
        let swiping = self.swiping();
        if self.pressed.replace(None).is_some() || swiping {
            if swiping {
                self.turn(self.page.get(), 0.);
            }
            unsafe {
                let _ = ReleaseCapture();
            }
        }
        self.repaint();
    }
    fn stop_sorting(self: &Rc<Self>) {
        self.sorting.set(false);
        self.cancel_press();
    }
    fn drop_picked(self: &Rc<Self>) {
        let (picked, target, offset) = (self.picked.get(), self.target.get(), (self.offset.get().0 + self.turned_away(), self.offset.get().1));
        self.cancel_press();
        let Some((a, b)) = picked.zip(target).filter(|(a, b)| a != b) else {
            // Ohne Ziel bleibt alles, wie es war: zurück zur Seite des Symbols.
            if let Some(page) = picked.map(|i| self.page_of(i)).filter(|p| *p != self.page.get()) {
                self.turn(page, 0.);
            }
            return;
        };
        self.swap(a, b, offset);
    }
    /// Tauscht zwei Einträge; beide gleiten sichtbar auf ihren neuen Platz.
    pub fn swap(self: &Rc<Self>, a: usize, b: usize, offset: (f64, f64)) {
        let ids = {
            let tiles = self.tiles.borrow();
            let (Some(x), Some(y)) = (tiles.get(a), tiles.get(b)) else { return };
            (x.entry.id, y.entry.id)
        };
        let (from_a, from_b) = (self.tile_rect(a), self.tile_rect(b));
        self.with_dialog(|| app().swap_entries(self.group, ids.0, ids.1));
        self.populate();
        if self.animate() {
            for (id, x, y) in [(ids.0, from_a.x + offset.0, from_a.y + offset.1), (ids.1, from_b.x, from_b.y)] {
                let at = self.tiles.borrow().iter().position(|t| t.entry.id == id);
                if let Some(i) = at {
                    let r = self.tile_rect(i);
                    let (dx, dy) = (x - r.x, y - r.y);
                    if dx.hypot(dy) >= 0.5 {
                        self.tiles.borrow_mut()[i].glide = Some((dx, dy, now()));
                    }
                }
            }
        }
        self.run_animation();
    }
    fn with_dialog(self: &Rc<Self>, action: impl FnOnce()) {
        self.busy.set(true);
        action();
        self.busy.set(false);
        if !self.closed.get() {
            unsafe {
                let _ = SetForegroundWindow(self.hwnd());
            }
            self.watch_clicks();
        }
    }
    fn launch(self: &Rc<Self>, id: Guid) {
        let Some(entry) = app().group(self.group).and_then(|g| g.entry(id).cloned()) else { return };
        match app().launch(&entry) {
            Ok(()) => self.close(),
            Err(e) => {
                self.busy.set(true);
                sys::error(&e);
                self.busy.set(false);
                self.watch_clicks();
            }
        }
    }
    fn export(self: &Rc<Self>, i: usize) {
        let Some(id) = self.tiles.borrow().get(i).map(|t| t.entry.id) else { return };
        self.cancel_press();
        tip::hide();
        self.busy.set(true);
        app().drag_entry(self.group, id);
        self.busy.set(false);
        if self.closed.get() {
            return;
        }
        if !self.is_active() && !menu::is_open() { self.close() } else { self.refresh() }
    }
    pub fn entry_menu(self: &Rc<Self>, id: Guid) -> Vec<Item> {
        let group = self.group;
        let (a, b, c) = (self.clone(), self.clone(), self.clone());
        let mut delete = item(t("Aus Gruppe löschen", "Remove from group"), move || {
            c.with_dialog(|| app().delete_entry(group, id));
            c.refresh();
        });
        delete.tip = t("Entfernt nur diesen Eintrag. Keine Dateien oder Programme werden gelöscht und keine Verknüpfung wird auf dem Desktop angelegt.", "Removes only this entry. No files or programs are deleted and no shortcut is placed on the desktop.");
        vec![
            item(t("Starten", "Launch"), move || a.launch(id)),
            item(t("Zurück zum Desktop", "Back to desktop"), move || {
                b.with_dialog(|| app().remove_entry(group, id));
                b.refresh();
            }),
            delete,
        ]
    }
    fn add_menu(self: &Rc<Self>) -> Vec<Item> {
        let group = self.group;
        let make = |text: String, action: Box<dyn Fn()>| {
            let me = self.clone();
            item(text, move || {
                me.with_dialog(&action);
                me.refresh();
            })
        };
        let owner = self.hwnd();
        vec![
            make(t("Dateien / Verknüpfungen hinzufügen …", "Add files / shortcuts …"), Box::new(move || app().add_files(group, false))),
            make(t("Ordner hinzufügen …", "Add folder …"), Box::new(move || app().add_folder(group, false))),
            make(t("Installierte App hinzufügen …", "Add installed app …"), Box::new(move || app().pick_app(group, false))),
            make(t("Webadresse hinzufügen …", "Add web address …"), Box::new(move || app().add_web(group, Some(owner), false))),
        ]
    }
    fn show_menu(self: &Rc<Self>, part: Part, at: Option<(f64, f64)>) {
        self.cancel_press();
        let id = if let Part::Tile(i) = part { self.tiles.borrow().get(i).map(|t| t.entry.id) } else { None };
        let items = id.map_or_else(|| self.add_menu(), |id| self.entry_menu(id));
        match at {
            Some((x, y)) => menu::show_at(items, x, y),
            None => menu::show(items),
        }
        // Wer das Menü mit einem Klick daneben schließt, verlässt damit auch den Ordner.
        if !self.closed.get() && !self.is_active() && !self.busy.get() {
            self.close();
        }
    }
    fn step_focus(self: &Rc<Self>, by: isize) {
        let n = self.tiles.borrow().len() as isize;
        if n == 0 {
            return;
        }
        let (l, old) = (self.layout.get(), self.focus.get() as isize);
        let next = old + by;
        let next = if by.abs() == 1 && !(0..n).contains(&next) {
            next.rem_euclid(n)
        } else if (0..n).contains(&next) {
            next
        } else if l.pages > 1 && by > 1 && (n - 1) / l.columns as isize > old / l.columns as isize {
            n - 1 // Unter der letzten vollen Reihe steht noch eine kürzere.
        } else {
            old
        };
        self.show_focus(next as usize);
    }
    /// Setzt die Auswahl sichtbar auf ein Symbol und blättert dafür, wenn nötig.
    fn show_focus(self: &Rc<Self>, i: usize) {
        let page = self.page_of(i);
        if page != self.page.get() && (self.opening() || self.swiping()) {
            return;
        }
        self.keys.set(true);
        if page != self.page.get() {
            self.turn(page, 0.);
        }
        self.focus.set(i);
        self.repaint();
        access::notice(self.clone());
    }
    /// Pfeil links und rechts: blättern, die Auswahl bleibt an ihrem Platz auf der Seite.
    fn arrow(self: &Rc<Self>, by: isize) {
        let l = self.layout.get();
        if l.pages < 2 {
            return self.step_focus(by);
        }
        let (to, last) = (self.page.get() as isize + by, self.tiles.borrow().len() - 1);
        if (0..l.pages as isize).contains(&to) {
            let slot = self.focus.get() % l.per_page;
            self.show_focus((to as usize * l.per_page + slot).min(last));
        }
    }
    /// Eine Raste blättert eine Seite; feine Räder und Tastfelder sammeln bis dahin.
    fn wheeled(self: &Rc<Self>, notches: f64) {
        let (mut sum, last) = self.wheel.get();
        if sum * notches < 0. {
            sum = 0.;
        }
        sum += notches;
        if sum.abs() < 0.999 {
            return self.wheel.set((sum, last));
        }
        let free = self.pressed.get().is_none() || self.picked.get().is_some();
        let turned = free && now() - last >= 0.12 && self.turn_by(sum.signum() as isize);
        self.wheel.set((0., if turned { now() } else { last }));
    }
    fn mouse_moved(self: &Rc<Self>) {
        self.moved_to(self.point());
    }
    fn moved_to(self: &Rc<Self>, (x, y): (f64, f64)) {
        if self.swiping() {
            return self.swipe(x, y);
        }
        let (dx, dy) = (x - self.down.get().0, y - self.down.get().1);
        if self.picked.get().is_some() {
            self.offset.set((dx, dy));
            self.lean(x, y);
            let over = self.tile_at(x, y).filter(|i| self.picked.get() != Some(*i) && !self.sliding());
            self.aim_at(over);
            return self.run_animation();
        }
        let pressed = self.pressed.get();
        if pressed.is_some() || self.glass_press.get() {
            match (pages::pull(dx, dy, pressed.is_some(), self.layout.get().pages), pressed) {
                (Pull::Swipe, _) => {
                    // Eine schnelle Maus springt weit über die Schwelle: Weg und Schwung zählen ab dem Druckpunkt.
                    let since = (now() - self.pace.get().at).max(0.016);
                    self.begin_swipe(self.down.get().0 + dx.signum() * pages::SLOP.min(dx.abs()));
                    self.pace.set(Pace { at: now(), x, speed: -dx / self.layout.get().width / since });
                    return self.swipe(x, y);
                }
                (Pull::Take, Some(i)) => return self.export(i),
                (_, Some(_)) => return,
                _ => {}
            }
        }
        if self.sliding() {
            return; // Unter dem Zeiger ziehen gerade Symbole vorbei.
        }
        let part = self.hit(x, y);
        self.set_hover(if let Part::Tile(i) = part { Some(i) } else { None });
        let text = match part {
            Part::Tile(i) if !self.sorting.get() => self.tiles.borrow().get(i).map(|t| t.entry.clone()).map(|e| format!("{}\n{}", e.name, app().entry_location(&e))),
            Part::Dot(page) => Some(pages::name(page, self.layout.get().pages)),
            _ => None,
        };
        tip::track(&text.unwrap_or_default());
    }
}
/// Punkt einer Seite: Mitte, Abstand zum nächsten und Durchmesser
#[derive(Clone, Copy)]
pub struct Dot {
    pub x: f64,
    pub y: f64,
    gap: f64,
    size: f64,
}
/// Freier Raum unter den Symbolen der untersten Reihe; die Punkte stehen in seiner Mitte.
pub fn foot(tile: f64, icon: f64) -> f64 {
    EDGE + (tile - icon) / 2.
}
impl Dot {
    fn new(page: usize, pages: usize, width: f64, height: f64, radius: f64, foot: f64) -> Self {
        let room = width - 2. * EDGE.max(radius * 0.6);
        let gap = (room / pages.max(1) as f64).min(20.);
        let size = gap * 0.45;
        Self { x: width / 2. + (page as f64 - (pages as f64 - 1.) / 2.) * gap, y: height - foot / 2., gap, size }
    }
}
/// Ist das Glas dort, wo die Punkte stehen, hell? Was durchscheint, zählt als mittleres Grau.
fn bright(s: &Surface, top: usize, bottom: usize) -> bool {
    let (w, h) = (s.width as usize, s.height as usize);
    let strip = &s.bytes()[top.min(h) * w * 4..bottom.max(top).min(h) * w * 4];
    let (mut sum, mut n) = (0., 0.);
    for p in strip.chunks_exact(4).enumerate().filter(|(i, _)| (i % w).abs_diff(w / 2) < w / 4).map(|(_, p)| p) {
        sum += 0.114 * p[0] as f64 + 0.587 * p[1] as f64 + 0.299 * p[2] as f64 + (255 - p[3]) as f64 / 2.;
        n += 1.;
    }
    sum > 145. * n
}
/// Seitenanzeige unten im Glas; `at` ist die Lage in Seiten.
pub fn draw_dots(c: &Canvas, width: f64, height: f64, radius: f64, foot: f64, pages: usize, at: f64, bright: bool) {
    if pages < 2 {
        return;
    }
    let look = look();
    for page in 0..pages {
        let d = Dot::new(page, pages, width, height, radius, foot);
        let on = (1. - (page as f64 - at).abs()).clamp(0., 1.);
        if look.contrast {
            c.circle(d.x, d.y, d.size / 2., look.surface.mix(look.ink, on), look.ink, 1.);
        } else {
            // Die gezeigte Seite leuchtet weiß, die übrigen sind grau; ein dunkler Ring hält das Weiß auch auf hellem Grund sichtbar.
            let (rest, ring) = if bright { (BLACK.fade(0.32), BLACK.fade(0.5 * on)) } else { (WHITE.fade(0.4), BLACK.fade(0.22)) };
            c.circle(d.x, d.y, d.size / 2., rest.mix(WHITE, on), ring, 1.);
        }
    }
}
/// Zittern beim Sortieren: ±2° hin und her, je Spalte etwas versetzt
fn wiggle(i: usize, t: f64) -> f64 {
    let (half, begin) = ((120. + (i % 3) as f64 * 15.) / 1000., (i % 3) as f64 * 0.035);
    if t < begin {
        return 0.;
    }
    let k = ((t - begin) / half) % 2.;
    -2. + 4. * if k <= 1. { k } else { 2. - k }
}
const TILE: &str = "kachel";
const DOT: &str = "seite";
impl Source for Flyout {
    fn window(&self) -> HWND {
        self.hwnd()
    }
    fn kind(&self) -> UIA_CONTROLTYPE_ID {
        UIA_WindowControlTypeId
    }
    fn parts(&self) -> Vec<access::Part> {
        let Ok(tiles) = self.tiles.try_borrow() else { return vec![] };
        let help = if self.sorting.get() {
            t("Sortiermodus · Auf ein anderes Symbol ziehen zum Platztausch · Esc beendet das Sortieren", "Sorting mode · drag onto another icon to swap places · Esc ends sorting")
        } else {
            t("Kurz klicken zum Starten · Gedrückt halten zum Sortieren", "Click to launch · press and hold to sort")
        };
        let (b, k, v) = (self.bounds(), self.scale.get(), self.view());
        let part = |(i, tile): (usize, &Tile)| {
            let r = self.tile_rect(i);
            let seen = r.intersect(v);
            access::Part { id: (TILE, i), parent: None, role: Role::Button, name: tile.entry.name.clone(), help: help.clone(), r: Rect::new(b.x + r.x * k, b.y + r.y * k, r.width * k, r.height * k), hidden: seen.width <= 0. || seen.height <= 0., enabled: true, focus: true }
        };
        let l = self.layout.get();
        let dot = |page: usize| {
            let d = self.dot(page);
            let name = if page == self.page.get() { pages::current(page, l.pages) } else { pages::name(page, l.pages) };
            let r = Rect::new(b.x + (d.x - d.gap / 2.) * k, b.y + (l.height - EDGE) * k, d.gap * k, EDGE * k);
            access::Part { id: (DOT, page), parent: None, role: Role::Button, name, help: t("Blättert zu dieser Seite", "Turns to this page"), r, hidden: false, enabled: true, focus: false }
        };
        let dots = (0..if l.pages > 1 { l.pages } else { 0 }).map(dot);
        tiles.iter().enumerate().map(part).chain(dots).collect()
    }
    fn focused(&self) -> Option<Id> {
        (self.focus.get() < self.tiles.try_borrow().ok()?.len()).then(|| (TILE, self.focus.get()))
    }
    fn aim(self: Rc<Self>, id: Id) {
        if id.0 == TILE && id.1 < self.tiles.borrow().len() {
            self.show_focus(id.1);
        }
    }
    fn perform(self: Rc<Self>, id: Id, _: Deed) {
        if id.0 == DOT {
            return run::post(move || {
                if !self.opening() && !self.swiping() && !self.closed.get() && !self.folding.get() {
                    self.turn(id.1, 0.);
                }
            });
        }
        let entry = self.tiles.borrow().get(id.1).map(|t| t.entry.id);
        if let Some(entry) = entry.filter(|_| !self.sorting.get()) {
            run::post(move || self.launch(entry));
        }
    }
}
impl Window for Flyout {
    fn source(self: Rc<Self>, _: HWND) -> Option<Rc<dyn Source>> {
        Some(self)
    }
    fn message(self: Rc<Self>, h: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        if self.folding.get() && !matches!(message, WM_ACTIVATE | WM_NCDESTROY) {
            return None;
        }
        match message {
            WM_SETCURSOR => {
                let (x, y) = self.point();
                let shape = match self.hit(x, y) {
                    Part::Tile(_) if self.sorting.get() => IDC_SIZEALL,
                    Part::Tile(_) | Part::Dot(_) => IDC_HAND,
                    _ => IDC_ARROW,
                };
                unsafe {
                    SetCursor(LoadCursorW(None, shape).ok());
                }
                return Some(LRESULT(1));
            }
            WM_ACTIVATE => {
                self.awake.set(wp.0 & 0xFFFF != 0);
                self.watch_clicks();
                if wp.0 & 0xFFFF != 0 {
                    self.leave_when_open.set(false);
                    return Some(LRESULT(0));
                }
                if self.folding.get() || self.closed.get() {
                    return Some(LRESULT(0));
                }
                if self.sorting.get() { self.stop_sorting() } else { self.cancel_press() }
                let me = self.clone();
                run::post(move || {
                    if me.busy.get() || me.is_active() || menu::is_open() || me.closed.get() {
                        return;
                    }
                    me.leave();
                });
            }
            WM_INPUT => {
                if mouse::listening(h) && mouse::pressed(lp) {
                    let ((x, y), me) = (sys::cursor(), self.clone());
                    run::post(move || me.clicked(x, y));
                }
                return None; // Windows räumt die Meldung selbst auf.
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                tip::hide();
                self.watch_clicks();
                let (x, y) = self.sent(lp);
                self.down.set((x, y));
                self.down_at.set(self.position());
                self.pace.set(Pace { at: now(), x, speed: 0. });
                if self.keys.replace(false) {
                    self.repaint();
                }
                let (part, l) = (self.hit(x, y), self.layout.get());
                self.glass_press.set(part == Part::Glass && !self.opening() && (!self.sorting.get() || l.pages > 1));
                unsafe {
                    SetCapture(h);
                }
                match part {
                    Part::Dot(page) => {
                        if !self.opening() {
                            self.turn(page, 0.);
                        }
                    }
                    // Ein Griff in die laufende Seite hält sie fest. Der Klick meint dann kein Symbol.
                    _ if !self.sorting.get() && (self.position() - self.page.get() as f64).abs() * l.width > 6. => self.begin_swipe(x),
                    Part::Tile(i) => self.begin_press(i),
                    Part::Glass if self.sorting.get() && l.pages < 2 => self.stop_sorting(),
                    Part::Glass => {}
                }
            }
            WM_LBUTTONUP => {
                let (x, y) = self.sent(lp);
                let part = self.hit(x, y);
                let way = (x - self.down.get().0).hypot(y - self.down.get().1);
                run::cancel(self.hold.replace(0));
                if self.swiping() {
                    self.release();
                } else if self.picked.get().is_some() {
                    self.drop_picked();
                } else if let Some(i) = self.pressed.get() {
                    let id = self.tiles.borrow().get(i).map(|t| t.entry.id);
                    self.cancel_press();
                    // Auch ohne Bewegung dazwischen: Wer so weit weg loslässt, hat nicht geklickt.
                    if let Some(id) = id.filter(|_| part == Part::Tile(i) && !self.sorting.get() && way < pages::SLOP) {
                        self.launch(id);
                    }
                }
                let glass = self.glass_press.replace(false);
                unsafe {
                    let _ = ReleaseCapture();
                }
                if glass && part == Part::Glass && way < 6. {
                    if self.sorting.get() { self.stop_sorting() } else { self.close() }
                }
            }
            WM_CAPTURECHANGED => {
                self.glass_press.set(false);
                if self.pressed.get().is_some() || self.swiping() {
                    self.cancel_press();
                }
            }
            WM_MOUSEMOVE => {
                run::cancel(self.auto.replace(0));
                track_leave(h);
                self.moved_to(self.sent(lp));
            }
            WM_MOUSELEAVE => {
                tip::hide();
                self.set_hover(None);
                self.repaint();
                self.arm_auto_close();
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                let notches = ((wp.0 >> 16) & 0xFFFF) as i16 as f64 / 120.;
                // Nach unten und nach rechts geht es zur nächsten Seite.
                self.wheeled(if message == WM_MOUSEWHEEL { -notches } else { notches });
            }
            WM_RBUTTONUP => {
                let (x, y) = self.sent(lp);
                self.show_menu(self.hit(x, y), None);
            }
            WM_CONTEXTMENU if lp.0 == -1 => {
                let i = self.focus.get().min(self.tiles.borrow().len().saturating_sub(1));
                let (r, b, k) = (self.tile_rect(i), self.bounds(), self.scale.get());
                let part = if self.tiles.borrow().is_empty() { Part::Glass } else { Part::Tile(i) };
                self.show_menu(part, Some((b.x + r.center().0 * k, b.y + r.center().1 * k)));
            }
            WM_KEYDOWN => {
                let columns = self.layout.get().columns as isize;
                match VIRTUAL_KEY(wp.0 as u16) {
                    VK_ESCAPE if self.sorting.get() => self.stop_sorting(),
                    VK_ESCAPE => self.close(),
                    VK_TAB => self.step_focus(if sys::key(VK_SHIFT) { -1 } else { 1 }),
                    VK_RIGHT => self.arrow(1),
                    VK_LEFT => self.arrow(-1),
                    VK_DOWN => self.step_focus(columns.max(2)),
                    VK_UP => self.step_focus(-columns.max(2)),
                    VK_RETURN | VK_SPACE if !self.sorting.get() => {
                        let id = self.tiles.borrow().get(self.focus.get()).map(|t| t.entry.id);
                        if let Some(id) = id {
                            self.launch(id);
                        }
                    }
                    _ => return None,
                }
            }
            WM_CLOSE => self.close(),
            _ => return None,
        }
        Some(LRESULT(0))
    }
}
struct Zone(Weak<Flyout>);
impl DropZone for Zone {
    fn over(&self, data: &IDataObject, _: i32, _: i32) -> u32 {
        self.0.upgrade().map_or(0, |f| app().drop_effect(data, f.group))
    }
    fn dropped(&self, data: &IDataObject, _: i32, _: i32) {
        let Some(f) = self.0.upgrade() else { return };
        let (x, y) = f.point();
        let index = f.tile_at(x, y);
        app().receive_drop(f.group, data, false, index);
        let f = f.clone();
        run::post(move || f.refresh());
    }
}
