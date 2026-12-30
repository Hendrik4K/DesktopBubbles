//! Verwaltungsfenster: oben die Bühne mit Bubble, Ordner und Fenster auf dem Hintergrundbild, darunter die
//! Regler des ausgewählten Teils, ganz unten alle Bubbles.
use super::bubble::{Grid, Icons, actions, draw_grid};
use super::color::{self, ColorPanel};
use super::kit::{Event, Field, FieldLook, Id, Kit, Owner, Skin, Ui};
use super::look::{self, Tween, look, now};
use super::menu;
use super::meter::Meter;
use super::stage::{self, Show, Stage};
use crate::app::{VERSION, app};
use crate::core::loc::{english, t};
use crate::core::spring::ease;
use crate::core::theme::mode_color;
use crate::core::model::{SIZES, USUAL_SIZE, USUAL_TILE};
use crate::core::{BubbleGroup, BubbleSettings, Guid, Part, PixelRect, Res, geometry, model, pages};
use crate::diagnostics;
use crate::infra::{log, startup};
use crate::win::access::{Role, Source};
use crate::win::drag::{self, DropZone};
use crate::win::gfx::{Align, Canvas, Font, Paint, Rect, Rgba, WHITE};
use crate::win::run::{self, Window};
use crate::win::{shell, sys, wallpaper};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::DwmExtendFrameIntoClientArea;
use windows::Win32::System::Com::IDataObject;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Reiter unter der Bühne
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Scope {
    Bubble,
    Folder,
    Window,
    Start,
    Data,
}
const SCOPES: [Scope; 5] = [Scope::Bubble, Scope::Folder, Scope::Window, Scope::Start, Scope::Data];
impl Scope {
    /// Hat der Reiter etwas auf der Bühne?
    pub fn staged(self) -> bool {
        matches!(self, Scope::Bubble | Scope::Folder | Scope::Window)
    }
    fn label(self) -> String {
        match self {
            Scope::Bubble => "Bubble".into(),
            Scope::Folder => t("Ordner", "Folder"),
            Scope::Window => t("Fenster", "Window"),
            Scope::Start => t("Start & Desktop", "Startup & desktop"),
            Scope::Data => t("Daten", "Data"),
        }
    }
}
/// Was die Farbwahl gerade ändert
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tint {
    Bubble,
    Folder,
    Accent,
    Mode,
}
const TITLE: u8 = 1;
const STAGE: u8 = 2;
const TABS: u8 = 4;
const PAGE: u8 = 8;
const STRIP: u8 = 16;

pub const COLOR: Id = ("farbe", 0);
pub const COLOR_APPLY: Id = ("farbe", 1);
pub const MODE_COLOR: Id = ("modusfarbe", 0);
pub const COLORS: Id = ("farben", 0);
pub const GLASS: &str = "glas";
pub const THEME: &str = "farbmodus";
pub const LANGUAGE: Id = ("sprache", 0);
/// Schritte für „Zusätzliche Seiten im Ordner“
pub const EXTRA: &str = "seiten";
/// Schalter für die eigene Größe der ausgewählten Bubble
pub const OWN_SIZE: Id = ("haken", 7);
pub const SHOW_NAME: Id = ("haken", 8);
pub const NEW_BUTTON: Id = ("neu", 0);
/// Eingabefeld für den Namen einer Bubble in der Leiste
pub const NAME: Id = ("name", 0);
const BAR: Id = ("rollbalken", 0);
const FADE: Id = ("wechsel", 0);
const ICONS: Id = ("symbole", 0);

/// Höhen der festen Streifen
const TITLE_HEIGHT: f64 = 44.;
const TABS_HEIGHT: f64 = 46.;
const STRIP_HEIGHT: f64 = 97.;
const MARGIN: f64 = 14.;
/// Breite einer Bubble in der Leiste, mit Platz für den Stift neben dem Namen
const ITEM: f64 = 112.;
/// Zeilen der Karten: Regler und alles andere
const TALL: f64 = 62.;
const FLAT: f64 = 52.;
const TEXT: Font = Font::ui(13.);
const NOTE: Font = Font::ui(12.);
const BADGE: Font = Font::bold(9.5);
const USUAL: (f64, f64) = (800., 830.);
pub const LEAST: (f64, f64) = (720., 560.);

pub struct Settings {
    kit: Rc<Kit>,
    pub meter: Rc<Meter>,
    pub stage: Stage,
    pub scope: Cell<Scope>,
    pub selected: Cell<Option<Guid>>,
    icons: RefCell<HashMap<Guid, Icons>>,
    pub panel: RefCell<Option<Rc<ColorPanel>>>,
    pub editing: Cell<Tint>,
    /// Wie weit die Bühne offen ist; der zweite Wert gilt für das ganze jetzige Bild.
    open: Cell<(Tween, f64)>,
    /// Wie weit sie der Farbwahl Platz macht
    tight: Cell<(Tween, f64)>,
    /// Versatz der Bubble-Leiste und sein Ziel
    slide: Cell<(f64, f64)>,
    pull: Cell<Option<Pull>>,
    /// Umbenennen in der Leiste: Bubble, Feld und der Name zu Beginn
    naming: RefCell<Option<(Guid, Rc<Field>, String)>>,
    shown_focus: Cell<Option<Id>>,
    grab: Cell<Option<(f64, f64)>>,
    startup: Cell<(bool, bool)>,
    acrylic: Cell<bool>,
    /// Womit der Hintergrund zuletzt eingestellt wurde: Milchglas, dunkel
    dressed: Cell<Option<(bool, bool)>>,
    frame: Cell<f64>,
    shown: Cell<bool>,
    closed: Cell<bool>,
}
/// Die Leiste wird mit gedrückter Maus gezogen.
#[derive(Clone, Copy)]
struct Pull {
    x: f64,
    from: f64,
    /// Letzte Stelle und Zeit, daraus das Tempo beim Loslassen
    last: (f64, f64),
    speed: f64,
    moved: bool,
}
/// Farbe der Auswahl in der Leiste, lesbar auf hellem wie dunklem Glas
fn mark() -> Rgba {
    let l = look();
    if l.contrast { l.accent } else { Rgba::argb(if l.ink.g > 128 { 0xFFFFA040 } else { 0xFFBF5600 }) }
}
fn stored() -> BubbleSettings {
    app().state.borrow().settings.clone()
}
/// Ändert die Einstellungen unmittelbar im Stand.
fn change(work: impl FnOnce(&mut BubbleSettings)) {
    work(&mut app().state.borrow_mut().settings);
}
/// Ändert und zeigt es sofort an Bubbles, offenem Ordner und Bühne.
fn restyle(work: impl FnOnce(&mut BubbleSettings)) {
    change(work);
    app().apply_appearance();
}
fn animate() -> bool {
    look::animations(&app().state.borrow().settings)
}
/// Kürzt einen langen Namen für eine Zeile Text.
fn shorten(name: &str) -> String {
    if name.chars().count() > 18 { format!("{} …", name.chars().take(16).collect::<String>().trim_end()) } else { name.into() }
}
fn report(r: Res<()>) {
    if let Err(e) = r {
        sys::error(&e);
    }
}
fn redraw() {
    if let Some(s) = app().settings() {
        s.kit.invalidate_all();
    }
}
/// Eine gewählte Größe gilt für diese Fassung des Fensters; danach beginnt es wieder in der üblichen.
pub fn edition() -> String {
    format!("{VERSION} B")
}

const FLAG: (f64, f64) = (21., 14.);
/// Britische oder deutsche Flagge. Gezeichnet, weil Windows Flaggen-Emojis nur als Buchstaben zeigt.
fn flag(c: &Canvas, r: Rect, british: bool) {
    let (red, blue) = (Rgba::argb(0xFFC8102E), Rgba::argb(0xFF012169));
    c.layer(r, Some(3.), 1., None, || {
        if british {
            let (x, y) = r.center();
            c.fill(r, 0., &blue.into());
            for (thickness, color) in [(3., WHITE), (1.1, red)] {
                c.line((r.x, r.y), (r.right(), r.bottom()), thickness, color);
                c.line((r.x, r.bottom()), (r.right(), r.y), thickness, color);
            }
            for (thickness, color) in [(5., WHITE), (3., red)] {
                c.fill(Rect::new(x - thickness / 2., r.y, thickness, r.height), 0., &color.into());
                c.fill(Rect::new(r.x, y - thickness / 2., r.width, thickness), 0., &color.into());
            }
        } else {
            let third = r.height / 3.;
            for (i, color) in [0xFF000000, 0xFFDD0000, 0xFFFFCE00].into_iter().enumerate() {
                c.fill(Rect::new(r.x, r.y + i as f64 * third, r.width, third), 0., &Rgba::argb(color).into());
            }
        }
    });
    // Feiner Rand, damit sich Schwarz und Weiß vom Fenster abheben
    c.stroke(r.inset(0.5), 2.5, 1., &look().ink.fade(0.28).into());
}
/// Zeile einer Karte über die ganze Breite
struct Row {
    title: String,
    note: String,
    kind: Kind,
}
enum Kind {
    Switch(Id, bool, Box<dyn Fn(bool)>),
    Button(Id, String, fn()),
}
/// Lage der Bubble-Leiste
struct Strip {
    view: Rect,
    item: f64,
    room: f64,
    new: Rect,
}

impl Settings {
    pub fn new() -> Rc<Self> {
        let kit: Rc<Kit> = Rc::default();
        let s = Rc::new(Self {
            meter: Meter::new(kit.clone(), PAGE),
            kit,
            stage: Stage::default(),
            scope: Cell::new(Scope::Bubble),
            selected: Cell::new(None),
            icons: RefCell::default(),
            panel: RefCell::default(),
            editing: Cell::new(Tint::Bubble),
            open: Cell::new((Tween::still(1.), 1.)),
            tight: Cell::new((Tween::still(0.), 0.)),
            slide: Cell::default(),
            pull: Cell::new(None),
            naming: RefCell::default(),
            shown_focus: Cell::new(None),
            grab: Cell::new(None),
            startup: Cell::default(),
            acrylic: Cell::new(false),
            dressed: Cell::new(None),
            frame: Cell::new(now()),
            shown: Cell::new(false),
            closed: Cell::new(false),
        });
        let set = stored();
        let work = sys::primary().work;
        let k = sys::monitor_scale(&sys::primary());
        let (max_w, max_h) = (work.width / k, work.height / k);
        let keep = set.settings_window_version.as_deref() == Some(edition().as_str()) && set.settings_window_width.is_some_and(|v| v > 0.) && set.settings_window_height.is_some_and(|v| v > 0.);
        let pick = |own: Option<f64>, usual: f64| if keep { own.unwrap_or(usual) } else { usual };
        let w = pick(set.settings_window_width, USUAL.0).max(LEAST.0).min(max_w);
        let h = pick(set.settings_window_height, USUAL.1).max(LEAST.1).min(max_h);
        let v = sys::virtual_screen();
        let (vl, vt, vw, vh) = (v.left as f64 / k, v.top as f64 / k, (v.right - v.left) as f64 / k, (v.bottom - v.top) as f64 / k);
        let mut place = match (set.settings_window_left, set.settings_window_top) {
            (Some(l), Some(t)) if l.is_finite() && t.is_finite() && l > vl - w + 120. && l < vl + vw - 120. && t >= vt - 8. && t < vt + vh - 80. => (l * k, t * k),
            _ => {
                let (x, y) = sys::cursor();
                let m = sys::monitor_at(x as f64, y as f64).work;
                (m.x + (m.width - w * k) / 2., m.y + (m.height - h * k) / 2.)
            }
        };
        if !keep {
            // Die gemerkte Ecke stammt von einem Fenster anderer Größe: ganz auf den Bildschirm holen.
            let m = sys::monitor_at(place.0 + w * k / 2., place.1 + h * k / 2.).work;
            place = (place.0.min(m.right() - w * k).max(m.x), place.1.min(m.bottom() - h * k).max(m.y));
        }
        let style = WS_POPUP | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_CLIPCHILDREN;
        let window = run::window(s.clone(), "DesktopBubbles", style, WS_EX_APPWINDOW, (place.0.round() as i32, place.1.round() as i32, (w * k).round() as i32, (h * k).round() as i32), None);
        s.kit.attach(window, &s);
        sys::attribute(window, 33, 2);
        super::brand(window);
        unsafe {
            let _ = SetWindowPos(window, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        }
        drag::accept_drops(window, Rc::new(Zone(Rc::downgrade(&s))));
        s.refresh_groups();
        s.refresh_page();
        s
    }
    pub fn hwnd(&self) -> HWND {
        self.kit.window.get()
    }
    pub fn kit(&self) -> &Rc<Kit> {
        &self.kit
    }
    pub fn show(self: &Rc<Self>) {
        self.backdrop();
        self.refresh_wallpaper();
        unsafe {
            let _ = ShowWindow(self.hwnd(), SW_SHOW);
        }
        self.shown.set(true);
        self.kit.invalidate_all();
    }
    /// Milchiger Hintergrund von Windows, wenn eingeschaltet
    fn backdrop(&self) {
        let h = self.hwnd();
        let wanted = stored().blur && !sys::high_contrast();
        // Nur bei einer Änderung, sonst zuckt der Hintergrund bei jedem Wechsel des Reiters.
        if self.dressed.replace(Some((wanted, look().dark))) == Some((wanted, look().dark)) {
            return;
        }
        unsafe {
            let left = if wanted { -1 } else { 0 };
            let _ = DwmExtendFrameIntoClientArea(h, &MARGINS { cxLeftWidth: left, ..Default::default() });
        }
        let done = sys::attribute(h, 38, if wanted { 3 } else { 1 });
        sys::attribute(h, 20, look().dark as i32);
        self.acrylic.set(wanted && done);
        log::write(&format!("DWM backdrop={wanted}, applied={done}"));
    }
    /// Holt das Hintergrundbild des Bildschirms, auf dem das Fenster steht, falls es sich geändert hat.
    pub fn refresh_wallpaper(&self) {
        if self.closed.get() || unsafe { IsIconic(self.hwnd()).as_bool() } {
            return;
        }
        let (x, y) = sys::bounds(self.hwnd()).center();
        wallpaper::fetch(sys::monitor_at(x, y).full, self.stage.key(), |key, picture| {
            if let Some(s) = crate::app::running().then(|| app().settings()).flatten() {
                s.stage.set_wall(key, picture);
                s.kit.invalidate(STAGE);
            }
        });
    }
    pub fn close(self: &Rc<Self>) {
        self.end_naming(true);
        if self.closed.get() {
            return;
        }
        self.cancel_colors();
        self.kit.finish_sliders();
        self.closed.set(true);
        let h = self.hwnd();
        let k = self.kit.scale();
        let at = if unsafe { IsIconic(h).as_bool() || IsZoomed(h).as_bool() } {
            let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            unsafe {
                let _ = GetWindowPlacement(h, &mut p);
            }
            let r = p.rcNormalPosition;
            PixelRect::new(r.left as f64, r.top as f64, (r.right - r.left) as f64, (r.bottom - r.top) as f64)
        } else {
            sys::bounds(h)
        };
        change(|s| {
            s.settings_window_width = Some(at.width / k);
            s.settings_window_height = Some(at.height / k);
            s.settings_window_left = Some(at.x / k);
            s.settings_window_top = Some(at.y / k);
            s.settings_window_version = Some(edition());
        });
        self.meter.stop();
        self.kit.closed.set(true);
        menu::tip::hide();
        drag::refuse_drops(h);
        let a = app();
        a.settings_closed();
        unsafe {
            let _ = DestroyWindow(h);
        }
        a.request_save();
        a.flush();
    }
    pub fn update_status(&self) {
        let title = crate::core::text::wide(&format!("DesktopBubbles · {}", app().host.get().status()));
        unsafe {
            let _ = SetWindowTextW(self.hwnd(), windows::core::PCWSTR(title.as_ptr()));
        }
    }

    // ---- Stand übernehmen
    pub fn refresh_material(self: &Rc<Self>) {
        self.refresh_draft();
        self.kit.invalidate_all();
    }
    pub fn refresh_groups(self: &Rc<Self>) {
        let ids: Vec<Guid> = app().state.borrow().groups.iter().map(|g| g.id).collect();
        if self.selected.get().is_none_or(|s| !ids.contains(&s)) {
            self.cancel_colors();
            self.selected.set(ids.first().copied());
        }
        self.icons.borrow_mut().retain(|id, _| ids.contains(id));
        for id in ids {
            self.load_icons(id);
        }
        self.update_status();
        self.kit.invalidate_all();
    }
    fn load_icons(self: &Rc<Self>, id: Guid) {
        let a = app();
        let targets: Vec<String> = a.state.borrow().group(id).map(|g| g.items.iter().map(|e| e.target.clone()).collect()).unwrap_or_default();
        // Am größten erscheinen die Symbole im Ordner auf der Bühne.
        let width = 80. * self.kit.scale();
        let list: Icons = targets
            .iter()
            .enumerate()
            .map(|(i, target)| {
                let (me, target) = (Rc::downgrade(self), target.clone());
                shell::icon(&a.resolve(&target), width, move |icon| {
                    let Some(me) = me.upgrade().filter(|m| !m.closed.get()) else { return };
                    let same = app().state.borrow().group(id).is_some_and(|g| g.items.get(i).is_some_and(|e| e.target == target));
                    if same && let Some(slot) = me.icons.borrow_mut().get_mut(&id).and_then(|l| l.get_mut(i)) {
                        *slot = icon;
                    }
                    me.kit.invalidate(STAGE | STRIP);
                })
            })
            .collect();
        self.icons.borrow_mut().insert(id, list);
    }
    pub fn refresh_page(self: &Rc<Self>) {
        self.cancel_colors();
        self.kit.drop_sliders();
        if self.scope.get() == Scope::Start {
            let a = app();
            let command = startup::registered();
            let own = startup::matches(command.as_deref(), &diagnostics::executable(), a.portable, &a.data).unwrap_or(false);
            self.startup.set((own, !own && command.is_some()));
        }
        if self.shown.get() {
            self.backdrop();
        }
        self.kit.invalidate_all();
    }
    pub fn retranslate(self: &Rc<Self>) {
        self.refresh_groups();
        self.refresh_page();
        self.appear(FADE);
    }
    pub fn page_id(&self) -> Id {
        ("seite", self.scope.get() as usize)
    }

    // ---- Maße
    /// Höhe der ganzen Bühne und die, die gerade zu sehen ist
    pub fn stage_heights(&self) -> (f64, f64) {
        let free = self.kit.size().1 - TITLE_HEIGHT - TABS_HEIGHT - STRIP_HEIGHT;
        let full = (free * 0.578).clamp(150., 460.).round();
        let tight = (free - color::HEIGHT - 66.).clamp(100., full);
        (full, ((full + (tight - full) * self.tight.get().1) * self.open.get().1).round())
    }
    fn tabs_top(&self) -> f64 {
        TITLE_HEIGHT + self.stage_heights().1
    }
    /// Fläche der Regler
    pub fn pane(&self) -> Rect {
        let (w, h) = self.kit.size();
        let top = self.tabs_top() + TABS_HEIGHT;
        Rect::new(MARGIN, top, w - 2. * MARGIN, (h - STRIP_HEIGHT - top).max(0.))
    }
    fn strip_place(&self) -> Strip {
        let (w, h) = self.kit.size();
        let count = app().state.borrow().groups.len() as f64;
        let wide = w - 2. * MARGIN;
        let item = ITEM;
        let view = Rect::new(MARGIN, h - STRIP_HEIGHT + 8., (count * item).min(wide - item), 81.);
        Strip { view, item, room: (count * item - view.width).max(0.), new: Rect::new(view.right(), view.y, item, view.height) }
    }

    // ---- Bubble und Reiter wechseln
    /// Lässt neuen Inhalt weich erscheinen.
    fn appear(self: &Rc<Self>, id: Id) {
        if animate() && self.shown.get() {
            self.kit.play(id, "o", Tween::new(0., 1., 220., ease::cubic_out));
        }
        self.kit.invalidate_all();
    }
    fn aim(self: &Rc<Self>, which: &Cell<(Tween, f64)>, to: f64) {
        let (mut t, at) = which.get();
        if animate() && self.shown.get() {
            t.aim(to, 280., ease::cubic_out);
        } else {
            t = Tween::still(to);
        }
        which.set((t, if t.done() { to } else { at }));
        self.kit.invalidate_all();
        self.kit.wake();
    }
    pub fn select(self: &Rc<Self>, g: Guid) {
        if self.selected.get() != Some(g) {
            self.cancel_colors();
            self.kit.finish_sliders();
            self.selected.set(Some(g));
            self.appear(ICONS);
        }
        // Wer eine Bubble wählt, will sie sehen.
        if !self.scope.get().staged() {
            self.select_scope(Scope::Bubble);
        }
        let index = app().state.borrow().groups.iter().position(|x| x.id == g);
        if let Some(i) = index {
            self.reveal(i);
        }
    }
    pub fn select_scope(self: &Rc<Self>, scope: Scope) {
        self.cancel_colors();
        self.kit.finish_sliders();
        let old = self.page_id();
        let before = self.scope.replace(scope);
        if before == scope {
            return self.refresh_page();
        }
        self.kit.reset_scroll(old);
        self.kit.reset_scroll(self.page_id());
        // Bubble und Ordner teilen sich diese Auswahl; sie soll nicht von der alten Seite herübergleiten.
        for i in 0..4 {
            for slot in ["x", "breite", "sheen"] {
                self.kit.forget((GLASS, i), slot);
            }
        }
        // Ebenso der Knopf zum Zurücksetzen: Er steht sofort richtig da, ohne nachzublenden.
        for i in 0..3 {
            self.kit.forget(("standard", i), "da");
        }
        self.aim(&self.open, scope.staged() as i32 as f64);
        self.refresh_page();
        // Bubble, Ordner und Fenster haben fast dieselben Karten: Sie bleiben ruhig stehen, nur die Werte wechseln.
        if !(scope.staged() && before.staged()) {
            self.appear(FADE);
        }
    }
    /// Rollt die Leiste so weit, dass die Bubble ganz zu sehen ist.
    fn reveal(self: &Rc<Self>, i: usize) {
        const EDGE: f64 = 30.;
        let p = self.strip_place();
        let x = i as f64 * p.item;
        self.slide_to(self.slide.get().1.min(x - EDGE).max(x + p.item + EDGE - p.view.width));
    }
    fn slide_to(self: &Rc<Self>, target: f64) {
        let target = target.clamp(0., self.strip_place().room);
        let at = if animate() && self.shown.get() { self.slide.get().0 } else { target };
        self.slide.set((at, target));
        self.kit.invalidate(STRIP);
        self.kit.wake();
    }
    pub fn slid(&self) -> f64 {
        self.slide.get().0
    }
    /// So weit ist die Leiste gerollt zu sehen. Der gemerkte Wert kann größer sein, wenn das Fenster breiter wurde
    /// oder Bubbles verschwunden sind.
    fn offset(&self, p: &Strip) -> f64 {
        self.slid().clamp(0., p.room)
    }
    /// Die Bubble der Leiste an einer Bildschirmstelle
    pub fn bubble_at(&self, x: i32, y: i32) -> Option<Guid> {
        let k = self.kit.scale();
        let (x, y) = menu::to_client(self.hwnd(), x, y);
        let p = self.strip_place();
        if !p.view.contains(x / k, y / k) {
            return None;
        }
        let i = ((x / k - p.view.x + self.offset(&p)) / p.item) as usize;
        app().state.borrow().groups.get(i).map(|g| g.id)
    }
    /// Ziehen der Leiste; liefert, ob das Ereignis dazu gehört und kein Klick mehr ist.
    fn pull(self: &Rc<Self>, e: Event) -> bool {
        let p = self.strip_place();
        let room = p.room;
        match (e, self.pull.get()) {
            (Event::Down(x, _), _) => {
                let at = self.offset(&p);
                self.slide.set((at, at));
                self.pull.set(Some(Pull { x, from: at, last: (x, now()), speed: 0., moved: false }));
            }
            (Event::Drag(x, _), Some(mut p)) if room > 0. && (p.moved || (x - p.x).abs() >= 6.) => {
                let (t, dt) = (now(), now() - p.last.1);
                if dt > 0. {
                    p.speed = p.speed * 0.4 + (p.last.0 - x) / dt * 0.6;
                }
                (p.moved, p.last) = (true, (x, t));
                self.pull.set(Some(p));
                let at = (p.from + p.x - x).clamp(0., room);
                self.slide.set((at, at));
                self.kit.invalidate(STRIP);
            }
            (Event::Up, Some(p)) if p.moved => {
                // Mit Schwung losgelassen läuft die Leiste noch ein Stück weiter.
                if now() - p.last.1 < 0.08 {
                    self.slide_to(self.slid() + (p.speed * 0.16).clamp(-600., 600.));
                }
                // Der Klick folgt gleich nach dem Loslassen und zählt dann nicht.
                let me = Rc::downgrade(self);
                run::post(move || {
                    if let Some(me) = me.upgrade() {
                        me.pull.set(None);
                        me.kit.invalidate(STRIP);
                    }
                });
            }
            (Event::Up, _) => self.pull.set(None),
            (Event::Click, Some(p)) => return p.moved,
            _ => {}
        }
        false
    }
    fn pulling(&self) -> bool {
        self.pull.get().is_some_and(|p| p.moved)
    }

    // ---- Umbenennen in der Leiste
    pub fn begin_naming(self: &Rc<Self>, id: Guid) {
        self.end_naming(true);
        let found = app().state.borrow().groups.iter().enumerate().find(|(_, g)| g.id == id).map(|(i, g)| (i, g.name.clone()));
        let Some((i, name)) = found else { return };
        let field = Field::new(&name, 80);
        field.select_all();
        *self.naming.borrow_mut() = Some((id, field, name));
        self.kit.set_focus(Some(NAME));
        self.reveal(i);
        self.kit.invalidate(STRIP);
    }
    /// Beendet das Umbenennen. Ein leerer oder unveränderter Name ändert nichts, auch wenn die Bubble inzwischen
    /// anderswo umbenannt wurde.
    pub fn end_naming(self: &Rc<Self>, keep: bool) {
        let Some((id, field, old)) = self.naming.borrow_mut().take() else { return };
        let found = app().state.borrow().groups.iter().enumerate().find(|(_, g)| g.id == id).map(|(i, g)| (i, g.name.clone()));
        let name = field.get();
        if self.kit.focus() == Some(NAME) {
            self.kit.set_focus(found.as_ref().map(|f| ("gruppe", f.0)));
        }
        self.kit.invalidate(STRIP);
        if keep && !name.trim().is_empty() && name != old && found.is_some_and(|f| f.1 != name) {
            app().rename_to(id, &name);
        }
    }

    // ---- Verbindung
    /// Verbindet Bubble und Ordner mit den Werten des ausgewählten Teils oder trennt sie.
    pub fn toggle_link(self: &Rc<Self>) {
        self.cancel_colors();
        self.kit.finish_sliders();
        let a = app();
        {
            let mut state = a.state.borrow_mut();
            if state.settings.link_folder {
                model::disconnect(&mut state);
            } else {
                model::connect(&mut state, if self.scope.get() == Scope::Folder { Part::Folder } else { Part::Bubble });
            }
        }
        a.apply_appearance();
        self.kit.invalidate_all();
    }

    // ---- Farbwahl
    fn stored_color(&self, tint: Tint) -> String {
        let a = app();
        let s = a.state.borrow();
        let g = self.selected.get().and_then(|g| s.group(g));
        match tint {
            Tint::Bubble => s.settings.color_of(Part::Bubble, g),
            Tint::Folder => s.settings.color_of(Part::Folder, g),
            Tint::Accent => s.settings.app_color.clone(),
            Tint::Mode => mode_color(&s.settings, look().dark),
        }
    }
    /// Gespeicherte Farbe oder die, die gerade ausprobiert wird
    fn color(&self, tint: Tint) -> String {
        let linked = app().state.borrow().settings.link_folder;
        let glass = |t: Tint| matches!(t, Tint::Bubble | Tint::Folder);
        let editing = self.editing.get();
        match &*self.panel.borrow() {
            Some(p) if editing == tint || (linked && glass(editing) && glass(tint)) => p.hex(),
            _ => self.stored_color(tint),
        }
    }
    pub fn open_colors(self: &Rc<Self>, tint: Tint) {
        if self.panel.borrow().is_some() {
            return;
        }
        self.kit.finish_sliders();
        let s = stored();
        self.editing.set(tint);
        let opacity = (tint == Tint::Mode).then_some(if look().dark { s.dark_mode_opacity } else { s.light_mode_opacity });
        let (a, b) = (Rc::downgrade(self), Rc::downgrade(self));
        let edited = move || {
            if let Some(me) = a.upgrade() {
                me.refresh_draft();
                me.kit.invalidate_all();
            }
        };
        let cancel = move || {
            if let Some(me) = b.upgrade() {
                me.cancel_colors();
            }
        };
        *self.panel.borrow_mut() = Some(ColorPanel::new(&self.stored_color(tint), opacity, edited, cancel));
        self.kit.reset_scroll(COLORS);
        self.kit.set_focus(Some(color::WHEEL));
        self.refresh_draft();
        self.aim(&self.tight, 1.);
        self.appear(FADE);
    }
    fn refresh_draft(&self) {
        let Some(p) = self.panel.borrow().clone() else { return };
        match self.editing.get() {
            Tint::Mode => look::apply(&stored(), Some(&p.hex()), Some(p.opacity())),
            Tint::Accent => look::set_accent(&p.hex()),
            _ => {}
        }
    }
    pub fn apply_colors(self: &Rc<Self>) {
        let Some(p) = self.panel.borrow().clone().filter(|p| p.valid()) else { return };
        let (color, a, tint) = (p.hex(), app(), self.editing.get());
        let dark = look().dark;
        match tint {
            Tint::Mode => change(|s| {
                if dark {
                    (s.dark_mode_color, s.dark_mode_opacity) = (Some(color), p.opacity());
                } else {
                    (s.light_mode_color, s.light_mode_opacity) = (Some(color), p.opacity());
                }
            }),
            Tint::Accent => change(|s| s.app_color = color),
            Tint::Bubble => model::set_color(&mut a.state.borrow_mut(), Part::Bubble, self.selected.get(), &color),
            Tint::Folder => model::set_color(&mut a.state.borrow_mut(), Part::Folder, self.selected.get(), &color),
        }
        self.cancel_colors();
        if tint == Tint::Mode { a.apply_settings() } else { a.apply_appearance() }
    }
    pub fn cancel_colors(self: &Rc<Self>) {
        if self.panel.borrow_mut().take().is_none() {
            return;
        }
        look::apply(&stored(), None, None);
        self.kit.drop_sliders();
        self.kit.set_focus(Some(if self.editing.get() == Tint::Mode { MODE_COLOR } else { COLOR }));
        self.aim(&self.tight, 0.);
        self.appear(FADE);
    }

    // ---- Zeichnen: Titel, Bühne, Reiter
    fn title(self: &Rc<Self>, u: &Ui, w: f64) {
        let l = look();
        u.c.icon_fine(&super::logo(), Rect::new(16., 11., 22., 22.));
        u.label("DesktopBubbles", TEXT.weight(500), Rect::new(48., 0., 200., TITLE_HEIGHT), Align::Left, l.ink);
        let h = self.hwnd();
        u.hit(("marke", 0), Rect::new(0., 0., w - 48., TITLE_HEIGHT), "", IDC_ARROW, false, move |e| {
            if let Event::Down(..) = e {
                run::post(move || unsafe {
                    let _ = ReleaseCapture();
                    run::native(|| SendMessageW(h, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(LPARAM(0))));
                });
            }
            false
        });
        // Zeigt die Sprache, zu der man wechselt.
        let (word, hint) = if english() { ("Deutsch", "Auf Deutsch umstellen") } else { ("English", "Switch to English") };
        let width = u.measure(word, NOTE).width + 24. + 8. + FLAG.0;
        let r = Rect::new(w - 46. - width, 6., width, 32.);
        u.sheen(LANGUAGE, r, 8., 0.8);
        u.label(word, NOTE, Rect::new(r.x + 12., r.y, r.width, r.height), Align::Left, l.muted);
        // Wort und Flagge gehören zusammen: beide nennen das Ziel.
        flag(u.c, Rect::new(r.right() - 12. - FLAG.0, r.center().1 - FLAG.1 / 2., FLAG.0, FLAG.1), !english());
        u.click(LANGUAGE, r, hint, || run::post(|| app().set_language(if english() { "de" } else { "en" })));
        u.means(LANGUAGE, Role::Button, hint);
        let me = Rc::downgrade(self);
        u.icon_button(("schliessen", 0), Rect::new(w - 42., 6., 34., 32.), '\u{E8BB}', false, true, true, &t("Verwaltung schließen", "Close management"), move || {
            if let Some(me) = me.upgrade() {
                me.close();
            }
        });
    }
    fn draw_stage(self: &Rc<Self>, u: &Ui, area: Rect) {
        let (full, height) = self.stage_heights();
        if height < 1. {
            return;
        }
        // Die Bühne zeigt die ausgewählte Bubble, auch in ihrer eigenen Größe.
        let mut s = stored();
        s.miniature_size = s.size_of(self.selected.get().and_then(|id| app().group(id)).as_ref());
        let icons = self.icons.borrow();
        let none = vec![];
        let list = self.selected.get().and_then(|g| icons.get(&g)).unwrap_or(&none);
        let chosen = self.scope.get();
        let show = Show { settings: &s, colors: (self.color(Tint::Bubble), self.color(Tint::Folder)), icons: list, fresh: u.running(ICONS, "o", 1.) };
        let at = u.clipped(area, || self.stage.draw(u, area, full, &show));
        let f = geometry::folder(&s);
        let targets = [
            (Scope::Bubble, at.bubble, geometry::radius(s.corner_roundness, at.bubble.width, at.bubble.height), t("Bubble bearbeiten", "Edit the bubble")),
            (Scope::Folder, at.folder, geometry::radius(s.style(Part::Folder).roundness, f.width, f.height) * at.scales.1, t("Ordner bearbeiten", "Edit the folder")),
            (Scope::Window, at.window, s.app_corner_radius * at.scales.2, t("Fenster bearbeiten", "Edit the window")),
        ];
        u.clipped(area, || {
            for (i, (scope, r, radius, name)) in targets.into_iter().enumerate() {
                let id: Id = ("buehne", i);
                let partner = s.link_folder && matches!((scope, chosen), (Scope::Bubble, Scope::Folder) | (Scope::Folder, Scope::Bubble));
                stage::frame(u, id, r, radius, scope == chosen, partner);
                let me = Rc::downgrade(self);
                u.click(id, stage::target(r), &name, move || {
                    if let Some(me) = me.upgrade().filter(|m| m.scope.get() != scope) {
                        me.select_scope(scope);
                    }
                });
                u.named(id, &name);
            }
            let me = Rc::downgrade(self);
            stage::link(u, &at, s.link_folder, move || {
                if let Some(me) = me.upgrade() {
                    me.toggle_link();
                }
            });
        });
    }
    fn tabs(self: &Rc<Self>, u: &Ui, w: f64) {
        const MARK: Id = ("strich", 0);
        let l = look();
        let y = self.tabs_top();
        let bottom = y + TABS_HEIGHT;
        u.c.fill(Rect::new(1., bottom - 1., w - 2., 1.), 0., &l.line.fade(0.7).into());
        let width = |s: Scope| u.measure(&s.label(), TEXT.weight(600)).width + 26.;
        let far: f64 = SCOPES[3..].iter().map(|s| width(*s) + 2.).sum();
        let mut x: f64 = 18.;
        for (i, scope) in SCOPES.into_iter().enumerate() {
            if i == 3 {
                x = x.max(w - 18. - far);
            }
            let id: Id = ("reiter", i);
            let r = Rect::new(x, y, width(scope), TABS_HEIGHT - 1.);
            let on = self.scope.get() == scope;
            let lit = u.toward(id, "sheen", if on || u.over(id) { 1. } else { 0. }, 150., 220., ease::linear);
            u.label(&scope.label(), TEXT.weight(if on { 600 } else { 400 }), r, Align::Center, l.muted.mix(l.ink, lit));
            if on {
                let (at, wide) = (u.toward(MARK, "x", r.x, 240., 240., ease::cubic_out), u.toward(MARK, "breite", r.width, 240., 240., ease::cubic_out));
                u.c.fill(Rect::new(at + 8., bottom - 2.5, wide - 16., 2.5), 1.25, &l.accent.into());
            }
            let me = Rc::downgrade(self);
            u.click(id, r, "", move || {
                if let Some(me) = me.upgrade().filter(|m| m.scope.get() != scope) {
                    me.select_scope(scope);
                }
            });
            u.means(id, Role::Item(on), &scope.label());
            x += r.width + 2.;
        }
    }

    // ---- Zeichnen: Bausteine der Seiten
    fn card(&self, u: &Ui, r: Rect) {
        let l = look();
        u.c.border(r, 10., 1., &l.control.into(), &l.line.fade(if l.contrast { 1. } else { 0.55 }).into());
    }
    fn rule(&self, u: &Ui, r: Rect) {
        u.c.fill(Rect::new(r.x + 1., r.y - 0.5, r.width - 2., 1.), 0., &look().line.fade(0.55).into());
    }
    /// Zwei Karten nebeneinander; liefert je Zeile das linke und das rechte Feld.
    fn pairs(&self, u: &Ui, top: f64, area: Rect, heights: &[f64]) -> Vec<(Rect, Rect)> {
        let width = (area.width - 12.) / 2.;
        let all: f64 = heights.iter().sum();
        let columns = [area.x, area.x + width + 12.];
        columns.iter().for_each(|x| self.card(u, Rect::new(*x, top, width, all)));
        let mut y = top;
        heights
            .iter()
            .enumerate()
            .map(|(i, h)| {
                let [a, b] = columns.map(|x| Rect::new(x, y, width, *h));
                if i > 0 {
                    self.rule(u, a);
                    self.rule(u, b);
                }
                y += h;
                (a, b)
            })
            .collect()
    }
    fn caption(&self, u: &Ui, r: Rect, text: &str) {
        u.label(text, TEXT, Rect::new(r.x + 16., r.y, r.width - 32., r.height), Align::Left, look().ink);
    }
    /// Beschriftung mit einer leisen zweiten Zeile
    fn caption_with(&self, u: &Ui, r: Rect, text: &str, note: &str) {
        let l = look();
        let (a, b) = (u.measure(text, TEXT).height, u.measure(note, NOTE).height);
        let y = r.y + (r.height - a - b) / 2.;
        u.text(text, TEXT, r.x + 16., y, l.ink);
        u.text(note, NOTE, r.x + 16., y + a, l.muted);
    }
    /// Regler: oben Name und Wert, darunter die Schiene. Das ganze Feld ist Griff. `usual` ist der markierte
    /// Wert mit dem Hinweis des Knopfs, der dorthin zurückführt.
    #[allow(clippy::too_many_arguments)]
    fn slider(&self, u: &Ui, id: Id, r: Rect, title: &str, range: (f64, f64), value: f64, usual: Option<(f64, String)>, unit: &str, enabled: bool, hint: &str, set: impl Fn(f64) + 'static) {
        let l = look();
        let track = Rect::new(r.x + 16., r.bottom() - 31., r.width - 32., 24.);
        let head = Rect::new(r.x + 16., r.y + 9., r.width - 32., 20.);
        let set: Rc<dyn Fn(f64)> = Rc::new(set);
        u.c.layer(r, None, if enabled { 1. } else { 0.4 }, None, || {
            u.label(title, TEXT, head, Align::Left, l.ink);
            let shown = if enabled {
                u.slider(id, r, track, false, (range.0, range.1, 1., 10.), value, usual.as_ref().map(|m| m.0), (&l.line.into(), l.accent), hint, set.clone())
            } else {
                // Sichtbar, damit die Zeilen stehen bleiben, aber ohne Griff
                let x = track.x + ((value - range.0) / (range.1 - range.0).max(1.)).clamp(0., 1.) * (track.width - 18.);
                u.c.fill(Rect::new(track.x, track.center().1 - 3., track.width, 6.), 3., &l.line.into());
                u.c.circle(x + 9., track.center().1, 8.5, WHITE, Rgba::argb(0x55787880), 1.);
                u.hit(id, r, hint, IDC_ARROW, false, |_| false);
                value
            };
            u.named(id, &format!("{title} · {}", self.scope.get().label()));
            u.label(&format!("{:.0} {unit}", shown.round()), TEXT, head, Align::Right, l.muted);
            let Some((mark, hint)) = usual else { return };
            let away = (shown - mark).abs() >= 0.5;
            let back: Id = ("standard", id.1);
            let seen = u.toward(back, "da", if away { 1. } else { 0. }, 150., 200., ease::linear);
            if seen <= 0. {
                return;
            }
            // Der Knopf steht fest, auch wenn die Zahl daneben eine Stelle verliert.
            let wide = u.measure(&format!("{:.0} {unit}", range.1), TEXT).width;
            let at = Rect::new(head.right() - wide - 34., head.y - 3., 26., 26.);
            u.c.layer(at, None, seen, None, || {
                u.sheen(back, at, 8., 0.7);
                u.shape('\u{E7A7}', 13., at.center(), u.swell(back, u.over(back), 1.1), 0., l.ink, 0.);
            });
            if away {
                let k = Rc::downgrade(&self.kit);
                u.click(back, at, &hint, move || {
                    if let Some(k) = k.upgrade() {
                        k.slide(id, (value, mark), range, PAGE, set.clone());
                    }
                });
            }
        });
    }
    /// Farbe als Kreis mit Farbwert; das ganze Feld öffnet die Farbwahl.
    fn swatch(self: &Rc<Self>, u: &Ui, id: Id, r: Rect, title: &str, tint: Tint, hint: &str) {
        let l = look();
        self.caption(u, r, title);
        let color = self.color(tint);
        let (x, y) = (r.right() - 32., r.center().1);
        let k = u.swell(id, u.over(id), 1.08);
        u.c.scaled(k, k, x, y, || u.c.circle(x, y, 15., Rgba::parse(&color), l.ink.fade(0.35), 1.5));
        u.label(&color, NOTE, Rect::new(r.x, r.y, r.width - 58., r.height), Align::Right, l.muted);
        let me = Rc::downgrade(self);
        u.click(id, r, hint, move || {
            if let Some(me) = me.upgrade() {
                me.open_colors(tint);
            }
        });
        u.named(id, &tr!("{} ändern", "Change {}", title));
    }
    /// Zwei Knöpfe mit einem Wert dazwischen, rechtsbündig an `right`
    #[allow(clippy::too_many_arguments)]
    fn steps(&self, u: &Ui, name: &'static str, right: f64, mid: f64, value: &str, spoken: &str, hints: [String; 2], able: [bool; 2], on: bool, step: impl Fn(i32) + 'static) {
        let r = Rect::new(right - 104., mid - 15., 104., 30.);
        let step = Rc::new(step);
        u.c.layer(r, None, if on { 1. } else { 0.45 }, None, || {
            for (i, hint) in hints.iter().enumerate() {
                let x = if i == 0 { r.x } else { r.right() - 30. };
                let step = step.clone();
                u.icon_button((name, i), Rect::new(x, r.y, 30., 30.), ['\u{E738}', '\u{E710}'][i], true, on && able[i], true, hint, move || step(if i == 0 { -1 } else { 1 }));
            }
            u.label(value, TEXT, r, Align::Center, look().ink);
            u.spelled(spoken);
        });
    }
    /// Karte mit Zeilen über die ganze Breite; liefert ihre Höhe.
    fn rows(&self, u: &Ui, top: f64, area: Rect, rows: Vec<Row>) -> f64 {
        let l = look();
        let control = |row: &Row| match &row.kind {
            Kind::Switch(..) => 40.,
            Kind::Button(_, label, _) => (u.measure(label, NOTE).width + 30.).max(104.),
        };
        let texts: Vec<_> = rows.iter().map(|r| u.layout(&r.note, NOTE, (area.width - 32. - control(r) - 24.).min(560.), Align::Left, true)).collect();
        let line = u.measure("X", TEXT).height;
        let blocks: Vec<f64> = rows.iter().zip(&texts).map(|(r, t)| if r.note.is_empty() { line } else { line + 2. + t.height }).collect();
        let heights: Vec<f64> = blocks.iter().map(|b| (b + 22.).max(FLAT)).collect();
        let all: f64 = heights.iter().sum();
        self.card(u, Rect::new(area.x, top, area.width, all));
        let mut y = top;
        for (i, (row, note)) in rows.into_iter().zip(texts).enumerate() {
            let r = Rect::new(area.x, y, area.width, heights[i]);
            if i > 0 {
                self.rule(u, r);
            }
            let at = r.y + (r.height - blocks[i]) / 2.;
            let width = control(&row);
            u.text(&row.title, TEXT, r.x + 16., at, l.ink);
            if !row.note.is_empty() {
                u.c.text(&note, r.x + 16., at + line + 2., l.muted);
                u.reads(&row.note, Rect::new(r.x + 16., at + line + 2., note.width, note.height));
            }
            match row.kind {
                Kind::Switch(id, on, set) => u.switch(id, Rect::new(r.x, r.y, r.width - 16., r.height), &row.title, on, true, "", set),
                Kind::Button(id, label, act) => {
                    u.button(id, Rect::new(r.right() - 16. - width, r.center().1 - 16., width, 32.), &label, Skin::Plain, true, "", move || run::post(act));
                    u.named(id, &row.title);
                }
            }
            y += r.height;
        }
        all
    }
    fn heading(&self, u: &Ui, text: &str, x: f64, y: f64) -> f64 {
        u.text(text, Font::bold(14.), x + 2., y, look().ink) + 8.
    }

    // ---- Zeichnen: Seiten
    fn page(self: &Rc<Self>, u: &Ui) {
        let p = self.pane();
        if p.height < 1. {
            return;
        }
        let s = stored();
        let fade = u.running(FADE, "o", 1.);
        u.c.layer(Rect::new(0., p.y, p.right() + MARGIN, p.height), None, fade, None, || {
            if let Some(panel) = self.panel.borrow().clone() {
                return self.colors(u, p, &panel);
            }
            u.scrolled(self.page_id(), p, 14., |top| {
                let y = top + 12.;
                let used = match self.scope.get() {
                    Scope::Bubble => self.part(u, y, p, &s, Part::Bubble),
                    Scope::Folder => self.part(u, y, p, &s, Part::Folder),
                    Scope::Window => self.window(u, y, p, &s),
                    Scope::Start => self.start(u, y, p, &s),
                    Scope::Data => self.data(u, y, p),
                };
                used + 24.
            });
            self.scroll_bar(u, p);
        });
    }
    fn scroll_bar(self: &Rc<Self>, u: &Ui, p: Rect) {
        let id = self.page_id();
        let s = self.kit.scroll(id);
        if s.room() <= 0.5 {
            return;
        }
        let length = (p.height * p.height / s.content).max(28.);
        let y = p.y + (p.height - length) * s.offset / s.room();
        let hot = u.toward(BAR, "sheen", if u.over(BAR) || u.held(BAR) { 1. } else { 0. }, 140., 260., ease::linear);
        let width = 3. + 2. * hot;
        u.c.fill(Rect::new(p.right() + 7. - width / 2., y + 3., width, length - 6.), width / 2., &look().muted.fade(0.45 + 0.35 * hot).into());
        let me = Rc::downgrade(self);
        u.hit(BAR, Rect::new(p.right() + 1., y, MARGIN - 2., length), "", IDC_ARROW, false, move |e| {
            let Some(me) = me.upgrade() else { return false };
            match e {
                Event::Down(_, y) => me.grab.set(Some((y, me.kit.scroll(id).offset))),
                Event::Drag(_, y) => {
                    if let Some((from, offset)) = me.grab.get() {
                        let room = me.kit.scroll(id).room();
                        me.kit.scroll_to(id, offset + (y - from) * room / (p.height - length).max(1.));
                    }
                }
                Event::Up => me.grab.set(None),
                _ => {}
            }
            false
        });
    }
    fn colors(self: &Rc<Self>, u: &Ui, p: Rect, panel: &Rc<ColorPanel>) {
        let l = look();
        let linked = stored().link_folder;
        let word = match self.editing.get() {
            Tint::Bubble | Tint::Folder if linked => t("Farbe von Bubble und Ordner", "Color of bubble and folder"),
            Tint::Bubble => t("Farbe der Bubble", "Bubble color"),
            Tint::Folder => t("Farbe des Ordners", "Folder color"),
            Tint::Accent => t("Akzentfarbe", "Accent color"),
            Tint::Mode if l.dark => t("Farbe des dunklen Modus", "Dark mode color"),
            Tint::Mode => t("Farbe des hellen Modus", "Light mode color"),
        };
        let width = p.width.min(640.);
        let area = Rect::new(p.x + (p.width - width) / 2., p.y, width, p.height);
        u.label(&word, Font::bold(14.), Rect::new(area.x + 2., area.y + 10., width, 32.), Align::Left, l.ink);
        let apply = t("Anwenden", "Apply");
        let wide = u.measure(&apply, Font::bold(12.)).width + 36.;
        let r = Rect::new(area.right() - wide, area.y + 10., wide, 32.);
        let lit = u.toward(COLOR_APPLY, "sheen", if u.over(COLOR_APPLY) { 0.14 } else { 0. }, 140., 220., ease::linear);
        let ink = stage::on(l.accent);
        u.c.layer(r, None, if panel.valid() { 1. } else { 0.4 }, None, || {
            u.c.fill(r, 9., &l.accent.mix(ink, lit).into());
            u.label(&apply, Font::bold(12.), r, Align::Center, ink);
        });
        let view = Rect::new(area.x, area.y + 50., width, (area.height - 58.).max(0.));
        u.ranked(1, || {
            u.scrolled(COLORS, view, 0., |y| {
                panel.draw(u, Rect::new(view.x, y, view.width, color::HEIGHT));
                color::HEIGHT
            })
        });
        let me = Rc::downgrade(self);
        u.ranked(2, || {
            u.click(COLOR_APPLY, r, &t("Farbe übernehmen · Enter", "Use this color · Enter"), move || {
                if let Some(me) = me.upgrade() {
                    me.apply_colors();
                }
            });
            u.named(COLOR_APPLY, &apply);
        });
    }
    /// Regler für Bubble oder Ordner
    fn part(self: &Rc<Self>, u: &Ui, top: f64, area: Rect, s: &BubbleSettings, part: Part) -> f64 {
        let folder = part == Part::Folder;
        let n = 1 + folder as usize;
        let style = s.style(part);
        let frosted = folder && s.frosted();
        let heights = [FLAT, TALL, TALL, FLAT];
        let rows = self.pairs(u, top, area, &heights);
        let reach = match (s.link_folder, folder) {
            (true, _) => t("Gilt für alle Bubbles und ihre Ordner, solange beide verbunden sind.", "Applies to all bubbles and their folders while the two are linked."),
            (_, false) => t("Gilt für alle Bubbles.", "Applies to all bubbles."),
            _ => t("Gilt für alle Ordner.", "Applies to all folders."),
        };
        let with = |text: String| format!("{text} {reach}");

        let hint = if s.link_bubble_colors { t("Eine Farbe für alle Bubbles. Unter „Fenster“ lässt sich das abschalten.", "One color for all bubbles. This can be turned off under “Window”.") } else { t("Farbe der ausgewählten Bubble", "Color of the selected bubble") };
        self.swatch(u, COLOR, rows[0].0, &t("Farbe", "Color"), if folder { Tint::Folder } else { Tint::Bubble }, &hint);
        // Milchglas gibt es nur am Ordner.
        let mut items = vec![t("Klar", "Clear"), t("Matt", "Matte"), "Liquid".into()];
        if folder {
            items.push(t("Milchglas", "Frosted"));
        }
        let chosen = if frosted { 3 } else if style.liquid { 2 } else { (style.glass > look::MATTE) as usize };
        let r = rows[0].1;
        self.caption(u, r, &t("Glas", "Glass"));
        let wide = u.choice_width(&items);
        let hint = with(t("Klar ist leichter, Matt dichter. Liquid bricht den Hintergrund an den Kanten wie eine Glaslinse.", "Clear is lighter, Matte denser. Liquid refracts the background at the edges like a glass lens."));
        u.choice(GLASS, Rect::new(r.right() - 11. - wide, r.center().1 - 16., wide, 32.), &items, chosen, &t("Glas", "Glass"), &hint, move |i| {
            restyle(|s| {
                if folder || s.link_folder {
                    s.frosted_folders = i == 3;
                }
                if i < 3 {
                    s.restyle(part, |x| {
                        x.liquid = i == 2;
                        if i < 2 {
                            x.glass = if i == 1 { 0.85 } else { 0.45 };
                        }
                    });
                } else if s.style(Part::Folder).liquid {
                    // Liquid hätte Vorrang vor dem Milchglas.
                    s.restyle(Part::Folder, |x| x.liquid = false);
                }
            });
        });

        let hint = if frosted { t("Milchglas hat eine feste Dichte.", "Frosted glass has a fixed density.") } else { with(t("100 % blendet Fläche und Rahmen aus, die Symbole bleiben sichtbar.", "100 % hides surface and outline, the icons stay visible.")) };
        self.slider(u, ("transparenz", n), rows[1].0, &t("Transparenz", "Transparency"), (5., 100.), (1. - s.opacity_of(part)) * 100., None, "%", !frosted, &hint, move |v| restyle(|s| s.set_transparency(part, v)));

        let hint = with(t("Rundung als Anteil der kürzeren Kante.", "Rounding as a share of the shorter edge."));
        self.slider(u, ("rundung", n), rows[1].1, &t("Eckenrundung", "Corner rounding"), (0., 50.), style.roundness, None, "%", true, &hint, move |v| restyle(|s| s.restyle(part, |x| x.roundness = v)));

        let hint = if style.liquid { with(t("Wie tief die Glaskante ist und wie stark sie den Hintergrund bricht.", "How deep the glass edge is and how strongly it refracts the background.")) } else { t("Wirkt nur mit dem Glas „Liquid“.", "Only works with the “Liquid” glass.") };
        self.slider(u, ("staerke", n), rows[2].0, &t("Liquid-Stärke", "Liquid strength"), (0., 100.), style.strength * 100., None, "%", style.liquid, &hint, move |v| restyle(|s| s.restyle(part, |x| x.strength = v / 100.)));

        let columns = s.columns as f64;
        let px = move |size: f64| if folder { columns * size + 48. } else { size };
        // Eine Bubble mit eigener Größe hängt nicht an der Kette und hat deshalb den ganzen Bereich.
        let one = self.selected.get().and_then(|id| app().group(id));
        let own = one.as_ref().filter(|_| !folder).and_then(|g| Some((g.id, g.size?)));
        let name = one.as_ref().map(|g| shorten(&g.name)).unwrap_or_default();
        let (low, high) = if own.is_some() { SIZES } else { s.size_range(part) };
        let mut hint = if folder {
            with(t("Breite bei 100 % Windows-Skalierung; die Symbole wachsen mit.", "Width at 100 % Windows scaling; the icons grow with it."))
        } else {
            let text = t("Kantenlänge bei 100 % Windows-Skalierung; die Beschriftung bleibt lesbar.", "Edge length at 100 % Windows scaling; the label stays readable.");
            if own.is_some() { format!("{text} {}", tr!("Gilt nur für „{}“.", "Applies to “{}” only.", name)) } else { with(text) }
        };
        if s.link_folder && own.is_none() {
            hint += &t(" Beide wachsen im gleichen Verhältnis; der Regler endet, wo einer von ihnen seine Grenze erreicht.", " Both grow in the same ratio; the slider ends where one of them reaches its limit.");
        }
        let usual = match (folder, own) {
            (true, _) => (px(USUAL_TILE), tr!("Zurück zur Standardgröße · {} px", "Back to the default size · {} px", px(USUAL_TILE))),
            (_, None) => (USUAL_SIZE, tr!("Zurück zur Standardgröße · {} px", "Back to the default size · {} px", USUAL_SIZE)),
            _ => (s.miniature_size.round(), tr!("Zurück zur allgemeinen Größe · {} px", "Back to the general size · {} px", s.miniature_size.round())),
        };
        // Verbunden kann der Standard außerhalb des Bereichs liegen.
        let usual = Some(usual).filter(|m| (px(low)..=px(high)).contains(&m.0));
        let title = if own.is_some() { t("Größe dieser Bubble", "Size of this bubble") } else { t("Größe", "Size") };
        let now = if folder { s.tile_size } else { own.map_or(s.miniature_size, |o| o.1) };
        self.slider(u, ("groesse", n), rows[2].1, &title, (px(low), px(high)), px(now), usual, "px", true, &hint, move |v| match own {
            Some((id, _)) => {
                if let Some(g) = app().state.borrow_mut().group_mut(id) {
                    g.set_size(v);
                }
                app().apply_appearance();
            }
            None => restyle(|s| s.set_size(part, if folder { (v - 48.) / columns } else { v })),
        });


        if folder {
            self.folder_extras(u, rows[3], s);
        } else {
            self.bubble_extras(u, rows[3], s, one.as_ref());
        }
        heights.iter().sum()
    }
    /// Was nur für die unten ausgewählte Bubble gilt; die eigene Größe steht direkt unter dem Regler, den sie umstellt.
    fn bubble_extras(self: &Rc<Self>, u: &Ui, (a, b): (Rect, Rect), s: &BubbleSettings, one: Option<&BubbleGroup>) {
        let inner = |r: Rect| Rect::new(r.x, r.y, r.width - 16., r.height);
        let id = one.map(|g| g.id);
        let name = one.map(|g| shorten(&g.name)).unwrap_or_default();
        let only = if one.is_some() { tr!("Nur für „{}“", "Only for “{}”", name) } else { t("Noch keine Bubble vorhanden", "No bubble yet") };
        let label = t("Name anzeigen", "Show name");
        self.caption_with(u, a, &label, &only);
        let hint = t("Zeigt den Namen unter der ausgewählten Bubble auf dem Desktop.", "Shows the name below the selected bubble on the desktop.");
        u.switch(SHOW_NAME, inner(a), &label, one.is_some_and(|g| g.show_name), one.is_some(), &hint, move |_| {
            if let Some(id) = id {
                app().toggle_name(id);
                redraw();
            }
        });

        let label = t("Eigene Größe", "Own size");
        let general = s.miniature_size.round();
        let own = one.is_some_and(|g| g.size.is_some());
        let note = if own { tr!("{} · alle anderen {} px", "{} · all others {} px", only, general) } else { only };
        self.caption_with(u, b, &label, &note);
        let hint = tr!("Eingeschaltet stellt der Regler darüber nur die ausgewählte Bubble ein. Ausgeschaltet hat sie wieder die allgemeine Größe von {} px.", "When on, the slider above sets only the selected bubble. When off, it has the general size of {} px again.", general);
        let me = Rc::downgrade(self);
        u.switch(OWN_SIZE, inner(b), &label, own, one.is_some(), &hint, move |on| {
            if let Some(me) = me.upgrade() {
                me.kit.finish_sliders();
            }
            {
                let a = app();
                let mut state = a.state.borrow_mut();
                let general = state.settings.miniature_size;
                if let Some(g) = id.and_then(|id| state.group_mut(id)) {
                    g.size = on.then_some(general);
                }
            }
            app().apply_appearance();
        });
    }
    fn folder_extras(&self, u: &Ui, (a, b): (Rect, Rect), s: &BubbleSettings) {
        // Seiten: gilt für neue Einträge, vorhandene bleiben immer
        self.caption_with(u, a, &t("Zusätzliche Seiten", "Extra pages"), &tr!("Platz für {} Symbole", "Room for {} icons", pages::limit(s)));
        let most = pages::most_extra(s);
        let extra = s.extra_pages.min(most);
        let hints = [t("Eine Seite weniger. Symbole, die schon in einer Bubble sind, bleiben alle erhalten.", "One page less. Icons already in a bubble all stay."), t("Eine Seite mehr", "One page more")];
        self.steps(u, EXTRA, a.right() - 16., a.center().1, &extra.to_string(), &tr!("Zusätzliche Seiten im Ordner: {}", "Extra pages in the folder: {}", extra), hints, [extra > 0, extra < most], true, move |by| {
            change(|s| s.extra_pages = extra + by);
            app().request_save();
            redraw();
        });
        let (on, seconds) = (s.auto_close_folders, s.auto_close_seconds);
        let label = t("Automatisch schließen", "Close automatically");
        self.caption(u, b, &label);
        let hint = t("Schließt einen geöffneten Ordner, wenn die Maus so lange nicht auf ihm war. Mit der Maus darauf läuft keine Zeit ab.", "Closes an open folder once the mouse has been off it for that long. While the mouse is on it, no time runs.");
        u.switch(("haken", 5), Rect::new(b.x, b.y, b.width - 16., b.height), &label, on, true, &hint, |on| {
            change(|s| s.auto_close_folders = on);
            app().apply_auto_close();
            redraw();
        });
        let hints = [t("Eine Sekunde weniger", "One second less"), t("Eine Sekunde mehr", "One second more")];
        let spoken = tr!("Ordner schließen nach {} Sekunden", "Close folders after {} seconds", seconds);
        self.steps(u, "sekunde", b.right() - 16. - 40. - 14., b.center().1, &format!("{seconds} s"), &spoken, hints, [seconds > 1, seconds < 120], on, |by| {
            change(|s| s.auto_close_seconds = (s.auto_close_seconds + by).clamp(1, 120));
            app().apply_auto_close();
            redraw();
        });
    }
    fn window(self: &Rc<Self>, u: &Ui, top: f64, area: Rect, s: &BubbleSettings) -> f64 {
        let l = look();
        let heights = [FLAT, TALL, FLAT, FLAT];
        let rows = self.pairs(u, top, area, &heights);
        let r = rows[0].0;
        self.caption(u, r, &t("Farbmodus", "Color mode"));
        let values = ["Light", "Dark", "System"];
        let items = [t("Hell", "Light"), t("Dunkel", "Dark"), "Windows".into()];
        let chosen = values.iter().position(|v| *v == s.theme).unwrap_or(2);
        let wide = u.choice_width(&items);
        u.choice(THEME, Rect::new(r.right() - 11. - wide, r.center().1 - 16., wide, 32.), &items, chosen, &t("Farbmodus", "Color mode"), &t("„Windows“ folgt der Einstellung von Windows.", "“Windows” follows the Windows setting."), move |i| {
            change(|s| s.theme = values[i].into());
            run::post(|| app().apply_settings());
        });
        self.swatch(u, COLOR, rows[0].1, &t("Akzentfarbe", "Accent color"), Tint::Accent, &t("Farbe von Reglern, Schaltern und Auswahl", "Color of sliders, switches and selection"));
        let hint = t("Wie durchsichtig dieses Fenster ist", "How transparent this window is");
        self.slider(u, ("transparenz", 0), rows[1].0, &t("Transparenz", "Transparency"), (5., 80.), (1. - s.app_opacity) * 100., None, "%", true, &hint, |v| restyle(|s| s.app_opacity = 1. - v / 100.));
        let hint = if l.dark { t("Dunkle Flächen und Bedienelemente", "Dark surfaces and controls") } else { t("Helle Flächen und Bedienelemente", "Light surfaces and controls") };
        self.swatch(u, MODE_COLOR, rows[1].1, &t("Modusfarbe", "Mode color"), Tint::Mode, &hint);

        let inner = |r: Rect| Rect::new(r.x, r.y, r.width - 16., r.height);
        let label = t("Hintergrund weichzeichnen", "Blur the background");
        self.caption(u, rows[2].0, &label);
        u.switch(("haken", 4), inner(rows[2].0), &label, s.blur, true, "", |on| {
            change(|s| s.blur = on);
            run::post(|| app().apply_settings());
        });
        let label = t("Eine Farbe für alle Bubbles", "One color for all bubbles");
        self.caption(u, rows[2].1, &label);
        let selected = self.selected.get();
        let hint = t("Übernimmt die Farbe der ausgewählten Bubble für alle. Danach gilt jede Farbänderung für alle. Die Akzentfarbe bleibt separat.", "Applies the color of the selected bubble to all. From then on every color change applies to all. The accent color stays separate.");
        u.switch(("haken", 6), inner(rows[2].1), &label, s.link_bubble_colors, true, &hint, move |on| {
            model::link_colors(&mut app().state.borrow_mut(), selected, on);
            app().apply_appearance();
        });
        let r = rows[3].0;
        self.caption(u, r, &t("Alle Farben", "All colors"));
        let reset = t("Zurücksetzen", "Reset");
        let wide = u.measure(&reset, NOTE).width + 30.;
        let hint = t("Setzt Akzent-, Modus- und alle Bubble-Farben zurück. Transparenz, Größe und Rundung bleiben erhalten.", "Resets the accent, mode and all bubble colors. Transparency, size and rounding stay as they are.");
        u.button(("zuruecksetzen", 0), Rect::new(r.right() - 16. - wide, r.center().1 - 16., wide, 32.), &reset, Skin::Reset, true, &hint, || {
            model::reset_colors(&mut app().state.borrow_mut());
            run::post(|| app().apply_settings());
        });
        u.named(("zuruecksetzen", 0), &t("Farben zurücksetzen", "Reset colors"));
        self.caption_with(u, rows[3].1, "DesktopBubbles", &tr!("Version {}", "Version {}", VERSION));
        heights.iter().sum()
    }
    fn start(self: &Rc<Self>, u: &Ui, top: f64, area: Rect, s: &BubbleSettings) -> f64 {
        let (auto, other) = self.startup.get();
        let me = Rc::downgrade(self);
        let set = move |on| {
            let a = app();
            let done = startup::set(on, &diagnostics::executable(), a.portable, &a.data);
            if let Some(me) = me.upgrade().filter(|_| done.is_ok()) {
                me.startup.set((on, false));
                me.kit.invalidate(PAGE);
            }
            report(done);
        };
        fn simple(work: fn(&mut BubbleSettings, bool), then: fn(bool)) -> Box<dyn Fn(bool)> {
            Box::new(move |on| {
                change(|s| work(s, on));
                then(on);
                redraw();
            })
        }
        let mut y = top;
        y += self.heading(u, &t("Start", "Startup"), area.x, y);
        let list = vec![
            Row {
                title: t("Mit Windows starten", "Start with Windows"),
                note: if other {
                    t("Gerade ist eine andere Ausgabe oder ein anderer Datenordner eingetragen. Einschalten trägt stattdessen diese Ausgabe ein.", "Another copy or another data folder is registered right now. Turning this on registers this copy instead.")
                } else {
                    t("Startet diese Ausgabe mit ihrem aktuellen Datenordner.", "Starts this copy with its current data folder.")
                },
                kind: Kind::Switch(("haken", 0), auto, Box::new(set)),
            },
            Row { title: t("Desktop-Zuordnung verwenden", "Attach to the desktop"), note: String::new(), kind: Kind::Switch(("haken", 3), s.desktop_integration, simple(|s, on| s.desktop_integration = on, |_| app().changed(true))) },
            Row {
                title: t("Desktop-Bubbles neu verbinden", "Reconnect desktop bubbles"),
                note: t("Baut die Bubbles neu auf, zum Beispiel nach einem Neustart des Explorers. Inhalte und Positionen bleiben erhalten.", "Rebuilds the bubbles, for example after an Explorer restart. Contents and positions stay as they are."),
                kind: Kind::Button(("werkzeug", 6), t("Verbinden", "Reconnect"), || app().reconnect()),
            },
        ];
        y += self.rows(u, y, area, list) + 18.;
        y += self.heading(u, &t("Verknüpfungen", "Shortcuts"), area.x, y);
        let list = vec![
            Row { title: t("Desktop-Originale nach Übernahme entfernen", "Remove desktop originals after adopting them"), note: String::new(), kind: Kind::Switch(("haken", 1), s.move_desktop_shortcuts, simple(|s, on| s.move_desktop_shortcuts = on, |_| app().request_save())) },
            Row {
                title: t("Von Updates neu angelegte Verknüpfungen einsammeln", "Collect shortcuts recreated by updates"),
                note: t("Legt ein Update eine Verknüpfung wieder auf den Desktop, wandert sie zurück in ihre Bubble. Wirkt nur, wenn Originale entfernt werden.", "If an update puts a shortcut back on the desktop, it returns to its bubble. Only works while originals are removed."),
                kind: Kind::Switch(("haken", 2), s.collect_desktop_duplicates, simple(
                    |s, on| s.collect_desktop_duplicates = on,
                    |on| {
                        app().request_save();
                        let duplicates = app().duplicates.borrow().clone();
                        if let Some(d) = duplicates.filter(|_| on) {
                            d.scan();
                        }
                    },
                )),
            },
            Row {
                title: t("Verknüpfungen auf Desktop zurücklegen", "Put shortcuts back on the desktop"),
                note: t("Legt die gesicherten Verknüpfungen zusätzlich auf den Desktop. Die Einträge bleiben in ihren Bubbles. Hilfreich vor dem Entfernen der App.", "Places the saved shortcuts on the desktop as well. The entries stay in their bubbles. Useful before uninstalling the app."),
                kind: Kind::Button(("werkzeug", 3), t("Zurücklegen", "Put back"), || app().restore_all()),
            },
            Row {
                title: t("Doppelte vom öffentlichen Desktop entfernen", "Remove duplicates from the public desktop"),
                note: t("Zeigt Verknüpfungen, deren Programm schon in einer Bubble ist, und entfernt sie nach Bestätigung. Windows fragt nach Administratorrechten.", "Shows shortcuts whose program is already in a bubble and removes them after confirmation. Windows asks for administrator rights."),
                kind: Kind::Button(("werkzeug", 2), t("Anzeigen …", "Show …"), || app().remove_shared_duplicates()),
            },
        ];
        y += self.rows(u, y, area, list);
        y - top
    }
    fn data(self: &Rc<Self>, u: &Ui, top: f64, area: Rect) -> f64 {
        let mut y = top;
        y += self.heading(u, &t("Sicherung", "Backup"), area.x, y);
        let list = vec![
            Row {
                title: t("Sicherung exportieren", "Export a backup"),
                note: t("Speichert Bubbles, Einstellungen und verwaltete Verknüpfungen als .bubbles-Datei. Programme werden nicht mitkopiert.", "Saves bubbles, settings and managed shortcuts as a .bubbles file. Programs are not copied."),
                kind: Kind::Button(("werkzeug", 0), t("Exportieren …", "Export …"), || app().export()),
            },
            Row {
                title: t("Sicherung importieren", "Import a backup"),
                note: t("Lädt eine Sicherung nach Rückfrage. Der bisherige Zustand wird zusätzlich gesichert.", "Loads a backup after asking. The current state is backed up as well."),
                kind: Kind::Button(("werkzeug", 1), t("Importieren …", "Import …"), || app().import()),
            },
        ];
        y += self.rows(u, y, area, list) + 18.;
        y += self.heading(u, &t("Ordner und Diagnose", "Folders and diagnostics"), area.x, y);
        let list = vec![
            Row {
                title: t("Programmordner öffnen", "Open program folder"),
                note: String::new(),
                kind: Kind::Button(("werkzeug", 4), t("Öffnen", "Open"), || report(shell::open(crate::core::text::directory(&diagnostics::executable()).unwrap_or(".")))),
            },
            Row { title: t("Datenordner öffnen", "Open data folder"), note: app().data.clone(), kind: Kind::Button(("werkzeug", 5), t("Öffnen", "Open"), || report(shell::open(&app().data))) },
            Row {
                title: t("Diagnosebericht speichern", "Save a diagnostic report"),
                note: t("Misst diesen Prozess zehn Sekunden lang und speichert einen lokalen Bericht. Es wird nichts hochgeladen.", "Measures this process for ten seconds and saves a local report. Nothing is uploaded."),
                kind: Kind::Button(("werkzeug", 7), t("Speichern", "Save"), || diagnostics::measure(10., |r| report(r.map(|_| ())))),
            },
        ];
        y += self.rows(u, y, area, list) + 12.;
        let r = Rect::new(area.x, y, area.width, 66.);
        self.card(u, r);
        self.caption_with(u, Rect::new(r.x, r.y, 220., r.height), &t("Verbrauch messen", "Measure usage"), &t("CPU und RAM dieser App", "CPU and RAM of this app"));
        self.meter.draw(u, Rect::new(r.x + 220., r.y, r.width - 230., r.height));
        y + r.height - top
    }

    // ---- Zeichnen: Bubble-Leiste
    fn strip(self: &Rc<Self>, u: &Ui, w: f64, h: f64) {
        let l = look();
        u.c.fill(Rect::new(1., h - STRIP_HEIGHT, w - 2., 1.), 0., &l.line.fade(0.7).into());
        let p = self.strip_place();
        let offset = self.offset(&p);
        // Mit der Tastatur ausgewählt, aber außer Sicht: hinrollen. Unter der gedrückten Maus bleibt die Leiste
        // stehen, sonst läge beim Loslassen eine andere Bubble unter dem Zeiger.
        let focus = self.kit.focus();
        if self.shown_focus.replace(focus) != focus && self.pull.get().is_none() && let Some(("gruppe", i)) = focus {
            let me = self.clone();
            run::post(move || me.reveal(i));
        }
        // Wer woanders hinklickt oder weiterspringt, ist mit dem Namen fertig.
        if focus != Some(NAME) && self.naming.borrow().is_some() {
            let me = self.clone();
            run::post(move || {
                if me.kit.focus() != Some(NAME) {
                    me.end_naming(true);
                }
            });
        }
        let a = app();
        let state = a.state.borrow();
        let icons = self.icons.borrow();
        let naming = self.naming.borrow();
        let orange = mark();
        let none = vec![];
        let solid = Rgba::argb(0xFF000000);
        let soft = |distance: f64| solid.fade(1. - (distance / 40.).clamp(0., 1.));
        let edge = (40. / p.view.width.max(1.)).min(0.4);
        let mask = (p.room > 0.).then(|| Paint::linear((0., 0.), (1., 0.), &[(0., soft(offset)), (edge, solid), (1. - edge, solid), (1., soft(p.room - offset))]));
        let tile_in = |r: Rect| Rect::new(r.center().0 - 23., r.y + 6.5, 46., 46.);
        u.clipped(p.view, || {
            u.c.layer(p.view, None, 1., mask.as_ref(), || {
                for (i, g) in state.groups.iter().enumerate() {
                    let r = Rect::new(p.view.x + i as f64 * p.item - offset, p.view.y, p.item, p.view.height).inset(1.5);
                    let pen: Id = ("stift", i);
                    let me: Id = ("gruppe", i);
                    let field = naming.as_ref().filter(|n| n.0 == g.id).map(|n| &n.1);
                    let over = (u.over(me) || u.over(pen)) && !self.pulling();
                    let mut pen_at = Rect::default();
                    // Was außer Sicht liegt, bleibt für Tastatur und Bildschirmleser erreichbar.
                    let seen = r.right() > p.view.x && r.x < p.view.right();
                    if seen {
                        let chosen = self.selected.get() == Some(g.id);
                        let on = u.toward(me, "wahl", if chosen { 1. } else { 0. }, 160., 200., ease::linear);
                        let sheen = u.toward(me, "sheen", if over || chosen { 1. } else { 0. }, 140., 240., ease::linear);
                        u.c.fill(r, 10., &l.hover.fade(0.7 * sheen).into());
                        let tile = tile_in(r);
                        u.c.border(tile, geometry::radius(state.settings.corner_roundness, 46., 46.), 1., &look::bubble_glass(&state.settings, Some(g)), &look::rim());
                        let list = icons.get(&g.id).unwrap_or(&none);
                        draw_grid(u.c, tile, Grid { pad: 5., border: 0., inset: 1. }, list, list.is_empty());
                        if let Some(size) = g.size {
                            // Kleines Schild an der Ecke: Diese Bubble hat ihre eigene Größe.
                            let text = format!("{size:.0}");
                            let wide = u.measure(&text, BADGE).width + 9.;
                            let plate = Rect::new(tile.right() + 8. - wide, tile.y - 4., wide, 15.);
                            u.c.border(plate, 7.5, 1., &l.accent.into(), &l.surface.fade(0.8).into());
                            u.label(&text, BADGE, plate, Align::Center, stage::on(l.accent));
                        }
                        let shown = u.toward(pen, "da", if over && field.is_none() { 1. } else { 0. }, 130., 180., ease::linear);
                        if field.is_none() {
                            let room = r.width - 38.;
                            let name = u.elided(&g.name, NOTE.weight(if chosen { 600 } else { 400 }), room);
                            let (wide, y) = (name.width.min(room), tile.bottom() + 4.);
                            let x = r.center().0 - wide / 2.;
                            u.c.text(&name, x, y, l.muted.mix(orange, on));
                            // Der Strich wächst aus der Mitte.
                            u.c.fill(Rect::new(r.center().0 - wide * on / 2., y + name.height + 0.5, wide * on, 2.), 1., &orange.fade(on).into());
                            pen_at = Rect::new(x + wide + 1., y - 2., 18., name.height + 4.);
                            if shown > 0. {
                                u.shape('\u{E70F}', 11.5, pen_at.center(), u.swell(pen, u.over(pen), 1.2), 0., orange.fade(shown), 0.);
                            }
                        }
                    }
                    self.bubble_hit(u, i, r, g);
                    if let Some(field) = field {
                        let style = FieldLook { font: NOTE, pad: (3., 2.), fill: l.control, line: orange, ink: l.ink, glow: (orange, orange), radius: 5. };
                        let height = Field::height(u, &style);
                        let me = Rc::downgrade(self);
                        field.draw(u, NAME, Rect::new(r.x + 2., r.y + 54., r.width - 4., height), &style, "", move || {
                            if let Some(me) = me.upgrade() {
                                me.kit.invalidate(STRIP);
                            }
                        });
                        u.named(NAME, &t("Name der Bubble", "Bubble name"));
                    } else if seen && over {
                        let (weak, id) = (Rc::downgrade(self), g.id);
                        let hint = t("Umbenennen · F2", "Rename · F2");
                        u.hit(pen, pen_at, &hint, IDC_HAND, false, move |e| {
                            if let (Event::Click, Some(s)) = (e, weak.upgrade()) {
                                s.begin_naming(id);
                            }
                            e == Event::Click
                        });
                        u.means(pen, Role::Button, &hint);
                    }
                }
            })
        });
        // Die Pfeile kommen erst mit der Maus, sonst stört nichts die weichen Ränder.
        let near = matches!(self.kit.hovered(), Some(("gruppe" | "stift" | "leiste", _))) && !self.pulling();
        for (i, visible) in [offset > 1., p.room - offset > 1.].into_iter().enumerate() {
            let shown = u.toward(("leiste", i), "da", if near && visible { 1. } else { 0. }, 140., 200., ease::linear);
            if shown > 0. {
                let r = Rect::new(if i == 0 { p.view.x - 6. } else { p.view.right() - 20. }, p.view.y + 16., 26., 28.);
                let me = Rc::downgrade(self);
                let hint = if i == 0 { t("Weiter links", "Further left") } else { t("Weiter rechts", "Further right") };
                u.c.layer(r, None, shown, None, || {
                    u.c.border(r, 9., 1., &Rgba { a: 235, ..l.control }.into(), &l.line.into());
                    u.icon_button(("leiste", i), r, ['\u{E76B}', '\u{E76C}'][i], false, true, false, &hint, move || {
                        if let Some(me) = me.upgrade() {
                            me.slide_to(me.slide.get().1 + p.view.width * [-0.8, 0.8][i]);
                        }
                    });
                });
            }
        }
        let r = p.new.inset(1.5);
        let word = t("Neu", "New");
        u.c.layer(r, None, if u.held(NEW_BUTTON) { 0.75 } else { 1. }, None, || {
            u.sheen(NEW_BUTTON, r, 10., 0.7);
            let tile = tile_in(r);
            u.c.dashes(tile.inset(0.75), 12., 1.5, l.muted.fade(0.8), &[3., 2.5], 0.);
            u.label("\u{E710}", Font::icon(15.), tile, Align::Center, l.ink);
            u.label(&word, NOTE, Rect::new(r.x, tile.bottom() + 4., r.width, 16.), Align::Center, l.muted);
        });
        u.ranked(1, || {
            u.click(NEW_BUTTON, r, &t("Neue Bubble · Strg+N", "New bubble · Ctrl+N"), || app().create_group());
            u.named(NEW_BUTTON, &word);
        });
    }
    fn bubble_hit(self: &Rc<Self>, u: &Ui, i: usize, r: Rect, g: &BubbleGroup) {
        let (me, id, name): (Id, _, _) = (("gruppe", i), g.id, &g.name);
        let size = g.size.map(|s| tr!(" · eigene Größe {} px", " · own size {} px", s.round())).unwrap_or_default();
        let weak = Rc::downgrade(self);
        u.hit(me, r, &tr!("{}{} · Rechtsklick für Aktionen", "{}{} · right-click for actions", name, size), IDC_HAND, true, move |e| {
            match (e, weak.upgrade()) {
                (e, Some(s)) if s.pull(e) => {}
                (Event::Click, Some(s)) => s.select(id),
                (Event::Key(VK_F2), Some(s)) => s.begin_naming(id),
                (Event::Right, _) => run::post(move || menu::show(actions(id, false))),
                _ => return false,
            }
            true
        });
        u.means(me, Role::Button, name);
    }
}

impl Owner for Settings {
    fn sections(&self) -> u8 {
        TITLE | STAGE | TABS | PAGE | STRIP
    }
    fn area(&self, section: u8, w: f64, h: f64) -> Rect {
        let tabs = self.tabs_top();
        match section {
            TITLE => Rect::new(0., 0., w, TITLE_HEIGHT),
            STAGE => Rect::new(0., TITLE_HEIGHT, w, tabs - TITLE_HEIGHT),
            TABS => Rect::new(0., tabs, w, TABS_HEIGHT),
            PAGE => Rect::new(0., tabs + TABS_HEIGHT, w, (h - STRIP_HEIGHT - tabs - TABS_HEIGHT).max(0.)),
            _ => Rect::new(0., h - STRIP_HEIGHT, w, STRIP_HEIGHT),
        }
    }
    fn background(&self, c: &Canvas, w: f64, h: f64) {
        let r = Rect::new(0., 0., w, h);
        let a = app();
        let s = a.state.borrow();
        if !self.acrylic.get() {
            c.fill(r, 0., &look().surface.into());
        }
        c.border(r, s.settings.app_corner_radius, 1., &look::app_glass(&s.settings), &look::rim());
    }
    fn draw(self: Rc<Self>, u: &Ui, section: u8, w: f64, h: f64) {
        match section {
            TITLE => self.title(u, w),
            STAGE => self.draw_stage(u, Rect::new(1., TITLE_HEIGHT, w - 2., self.stage_heights().1)),
            TABS => self.tabs(u, w),
            PAGE => self.page(u),
            _ => self.strip(u, w, h),
        }
    }
    fn step(self: Rc<Self>) -> bool {
        let t = now();
        let dt = t - self.frame.replace(t);
        let mut more = self.meter.step(dt);
        for which in [&self.open, &self.tight] {
            let (tween, at) = which.get();
            if at != tween.value() {
                which.set((tween, tween.value()));
                self.kit.invalidate_all();
            }
            more |= !tween.done();
        }
        let (at, target) = self.slide.get();
        if at != target {
            let next = at + (target - at) * (1. - (-dt.min(0.05) / 0.08).exp());
            self.slide.set((if (target - next).abs() < 0.5 { target } else { next }, target));
            self.kit.invalidate(STRIP);
            more = true;
        }
        more
    }
    fn wheel(self: Rc<Self>, delta: f64, _: f64, y: f64) -> bool {
        let p = self.strip_place();
        let over = y >= p.view.y && p.room > 0.;
        if over {
            self.slide_to(self.slide.get().1 - delta * 0.6);
        }
        over
    }
    fn key(self: Rc<Self>, vk: VIRTUAL_KEY) -> bool {
        let editing = self.panel.borrow().is_some();
        let naming = self.naming.borrow().is_some();
        match vk {
            VK_ESCAPE | VK_RETURN if naming => self.end_naming(vk == VK_RETURN),
            VK_ESCAPE if editing => self.cancel_colors(),
            VK_ESCAPE => self.close(),
            VK_N if sys::key(VK_CONTROL) => app().create_group(),
            VK_RETURN if editing && self.kit.focus().is_none_or(|f| matches!(f.0, "farbkreis" | "saettigung" | "helligkeit" | "deckkraft" | "hex")) => self.apply_colors(),
            _ => return false,
        }
        true
    }
}
impl Window for Settings {
    fn message(self: Rc<Self>, h: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        match message {
            WM_NCCALCSIZE if wp.0 != 0 => {
                if unsafe { IsZoomed(h).as_bool() } {
                    let r = unsafe { &mut *(lp.0 as *mut RECT) };
                    let edge = unsafe { GetSystemMetrics(SM_CXSIZEFRAME) + GetSystemMetrics(SM_CXPADDEDBORDER) };
                    (r.left, r.top, r.right, r.bottom) = (r.left + edge, r.top + edge, r.right - edge, r.bottom - edge);
                }
                return Some(LRESULT(0));
            }
            WM_NCHITTEST => {
                if unsafe { IsZoomed(h).as_bool() } {
                    return Some(LRESULT(HTCLIENT as isize));
                }
                let ((x, y), r) = (sys::signed_point(lp), sys::rect(h));
                let edge = 6. * self.kit.scale();
                let side = |v: f64, a: i32, b: i32| if v < a as f64 + edge { 0 } else if v >= b as f64 - edge { 2 } else { 1 };
                let hit = [[HTTOPLEFT, HTTOP, HTTOPRIGHT], [HTLEFT, HTCLIENT, HTRIGHT], [HTBOTTOMLEFT, HTBOTTOM, HTBOTTOMRIGHT]][side(y, r.top, r.bottom)][side(x, r.left, r.right)];
                return Some(LRESULT(hit as isize));
            }
            WM_NCACTIVATE => return Some(unsafe { DefWindowProcW(h, message, wp, LPARAM(-1)) }),
            WM_GETMINMAXINFO => unsafe {
                let k = sys::scale(h);
                let m = &mut *(lp.0 as *mut MINMAXINFO);
                let work = sys::primary().work;
                // Auf kleinen Bildschirmen muss das Fenster in die Arbeitsfläche passen.
                (m.ptMinTrackSize.x, m.ptMinTrackSize.y) = ((LEAST.0 * k).min(work.width) as i32, (LEAST.1 * k).min(work.height) as i32);
                (m.ptMaxTrackSize.x, m.ptMaxTrackSize.y) = (m.ptMaxTrackSize.x.min(work.width as i32 + 16), m.ptMaxTrackSize.y.min(work.height as i32 + 16));
                return Some(LRESULT(0));
            },
            WM_SIZE => {
                if wp.0 as u32 == SIZE_MINIMIZED {
                    self.kit.release();
                    self.stage.forget();
                } else {
                    self.kit.invalidate_all();
                    self.kit.paint();
                }
                self.meter.refresh();
                return Some(LRESULT(0));
            }
            WM_SHOWWINDOW => {
                let me = self.clone();
                run::post(move || {
                    if !me.closed.get() {
                        me.meter.refresh();
                    }
                });
                return None;
            }
            // Vielleicht steht das Fenster jetzt auf einem Bildschirm mit anderem Hintergrund.
            WM_EXITSIZEMOVE => {
                self.refresh_wallpaper();
                return None;
            }
            WM_DPICHANGED => unsafe {
                let r = &*(lp.0 as *const RECT);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                self.kit.release();
                self.stage.forget();
                self.kit.invalidate_all();
            },
            WM_CLOSE => self.close(),
            WM_LBUTTONDOWN if self.naming.borrow().is_some() => {
                let done = self.kit.message(h, message, wp, lp);
                if self.kit.hovered() != Some(NAME) {
                    self.end_naming(true);
                }
                return done;
            }
            _ => return self.kit.message(h, message, wp, lp),
        }
        Some(LRESULT(0))
    }
    fn source(self: Rc<Self>, _: HWND) -> Option<Rc<dyn Source>> {
        self.kit.source()
    }
}
/// Ablegen auf einer Bubble der Leiste
struct Zone(Weak<Settings>);
impl Zone {
    fn group(&self, x: i32, y: i32) -> Option<Guid> {
        self.0.upgrade()?.bubble_at(x, y)
    }
}
impl DropZone for Zone {
    fn over(&self, data: &IDataObject, x: i32, y: i32) -> u32 {
        self.group(x, y).map_or(0, |g| app().drop_effect(data, g))
    }
    fn dropped(&self, data: &IDataObject, x: i32, y: i32) {
        if let Some(g) = self.group(x, y) {
            app().receive_drop(g, data, true, None);
        }
    }
}
