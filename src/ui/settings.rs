//! Verwaltungsfenster: Gruppenliste, Aussehen, Einstellungen, Messleiste.
use crate::win::access::{Role, Source};
use super::bubble::{actions, fit};
use super::color::{self, ColorPanel};
use super::kit::{EMPTY, Event, Id, Kit, Owner, Skin, Ui};
use super::look::{self, Tween, look, now};
use super::menu;
use super::meter::Meter;
use crate::app::{VERSION, app};
use crate::core::loc::{english, t};
use crate::core::spring::ease;
use crate::core::theme::mode_color;
use crate::core::{BubbleSettings, Guid, PixelRect, Res, Spring, geometry, model, pages};
use crate::diagnostics;
use crate::infra::{log, startup};
use crate::win::drag::{self, DropZone};
use crate::win::gfx::{Align, BLACK, Canvas, Font, Icon, Paint, Pixels, Rect, Rgba, WHITE};
use crate::win::run::{self, Window};
use crate::win::{shell, sys};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::DwmExtendFrameIntoClientArea;
use windows::Win32::System::Com::IDataObject;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Scope {
    App,
    Bubbles,
    Window,
}
const TITLE: u8 = 1;
const RAIL: u8 = 2;
const PAGE: u8 = 4;
const DIVIDER: u8 = 8;
const NEW: u8 = 16;
const BAR: u8 = 32;
const GEAR: u8 = 64;

pub const LIST: Id = ("gruppen", 0);
const PILL: Id = ("wahl", 0);
const PREVIEW: Id = ("vorschau", 0);
pub const FOLDER: Id = ("ordnerbild", 0);
const COLORS: Id = ("farben", 0);
pub const COLOR: Id = ("farbe", 0);
pub const MODE_COLOR: Id = ("modusfarbe", 0);
pub const MODE_APPLY: Id = ("modusfarbe", 1);
pub const GLASS: Id = ("glas", 0);
pub const THEME: Id = ("farbmodus", 0);
const TABS: Id = ("reiter", 0);
pub const SCALE: Id = ("massstab", 0);
pub const SETTINGS: Id = ("zahnrad", 0);
pub const LANGUAGE: Id = ("sprache", 0);
/// Schritte für „Zusätzliche Seiten im Ordner“
pub const EXTRA: &str = "seiten";
const THUMB: Id = ("trennlinie", 0);
pub const NEW_BUTTON: Id = ("neu", 0);
const PAGE_OUT: f64 = 0.22;
const PAGE_IN: f64 = 0.3;
const ROW: f64 = 85.;
const SMALL: Font = Font::ui(12.);
const APPLY: Rgba = Rgba::argb(0xFF087F4B);

/// Bild der alten Seite, solange sie ausblendet
pub struct Ghost {
    picture: Pixels,
    at: Rect,
    /// Nur der Teil unter dem Umschalter wechselt.
    body: bool,
    start: f64,
}
/// Übergabe zwischen Reglern und Farbwahl
#[derive(Clone, Copy)]
struct Hand {
    start: f64,
    to_colors: bool,
}
#[derive(Clone, Copy, Default)]
struct Glide {
    from: PixelRect,
    to: PixelRect,
    start: f64,
    running: bool,
}
#[derive(Clone, Copy, Default)]
pub struct Line {
    pub active: Option<Id>,
    pub top: f64,
    pub length: f64,
    goal: (f64, f64),
    from: (f64, f64),
    morph: Option<f64>,
    grab: Option<(f64, f64)>,
    idle: u64,
}
type Icons = Vec<Option<Rc<Icon>>>;
pub struct Settings {
    kit: Rc<Kit>,
    pub meter: Rc<Meter>,
    pub scope: Cell<Scope>,
    last_tab: Cell<Scope>,
    pub selected: Cell<Option<Guid>>,
    incoming: Cell<Option<Guid>>,
    pub whole: Cell<bool>,
    scale_label: Cell<bool>,
    switching: Cell<bool>,
    speaking: Cell<bool>,
    speech: Cell<Option<f64>>,
    icons: RefCell<HashMap<Guid, Icons>>,
    pub panel: RefCell<Option<Rc<ColorPanel>>>,
    leaving: RefCell<Option<Rc<ColorPanel>>>,
    editing_mode: Cell<bool>,
    editing_dark: Cell<bool>,
    hand: Cell<Option<Hand>>,
    pub ghost: RefCell<Option<Ghost>>,
    glide: Cell<Glide>,
    rest: Cell<Option<PixelRect>>,
    grown: Cell<Option<PixelRect>>,
    room_for: Cell<Option<&'static str>>,
    pub line: Cell<Line>,
    seen: RefCell<HashMap<Id, f64>>,
    startup: Cell<(bool, bool)>,
    acrylic: Cell<bool>,
    linger: Cell<u64>,
    drift: Cell<u64>,
    sideways: Cell<f64>,
    frame: Cell<f64>,
    shown: Cell<bool>,
    closed: Cell<bool>,
}
fn stored() -> BubbleSettings {
    app().state.borrow().settings.clone()
}
/// Ändert die Einstellungen unmittelbar im Stand.
fn change(work: impl FnOnce(&mut BubbleSettings)) {
    work(&mut app().state.borrow_mut().settings);
}
fn animate() -> bool {
    look::animations(&app().state.borrow().settings)
}
fn report(r: Res<()>) {
    if let Err(e) = r {
        sys::error(&e);
    }
}
fn spring_pill(t: f64) -> f64 {
    const S: Spring = Spring::new(0.4, 0.86);
    if t >= 1. { 1. } else { S.value(t * S.settle_time()) }
}
fn spring_tab(t: f64) -> f64 {
    const S: Spring = Spring::new(0.38, 0.86);
    if t >= 1. { 1. } else { S.value(t * S.settle_time()) }
}
fn scope_label(s: Scope) -> String {
    match s {
        Scope::Bubbles => t("Miniatur", "Miniature"),
        Scope::Window => t("Ordner", "Folder"),
        Scope::App => t("Einstellungen", "Settings"),
    }
}

impl Settings {
    pub fn new() -> Rc<Self> {
        let kit: Rc<Kit> = Rc::default();
        let s = Rc::new(Self {
            meter: Meter::new(kit.clone(), BAR),
            kit,
            scope: Cell::new(Scope::Bubbles),
            last_tab: Cell::new(Scope::Bubbles),
            selected: Cell::new(None),
            incoming: Cell::new(None),
            whole: Cell::new(false),
            scale_label: Cell::new(false),
            switching: Cell::new(false),
            speaking: Cell::new(false),
            speech: Cell::new(None),
            icons: RefCell::default(),
            panel: RefCell::default(),
            leaving: RefCell::default(),
            editing_mode: Cell::new(false),
            editing_dark: Cell::new(false),
            hand: Cell::new(None),
            ghost: RefCell::default(),
            glide: Cell::default(),
            rest: Cell::new(None),
            grown: Cell::new(None),
            room_for: Cell::new(None),
            line: Cell::default(),
            seen: RefCell::default(),
            startup: Cell::default(),
            acrylic: Cell::new(false),
            linger: Cell::new(0),
            drift: Cell::new(0),
            sideways: Cell::new(0.),
            frame: Cell::new(now()),
            shown: Cell::new(false),
            closed: Cell::new(false),
        });
        let set = stored();
        // Höher als nötig nur im Auslieferungszustand; eine gewählte Größe bleibt bis zur nächsten Version.
        let work = sys::primary().work;
        let k = sys::monitor_scale(&sys::primary());
        let (max_w, max_h) = (work.width / k, work.height / k);
        let keep = set.settings_window_version.as_deref() == Some(VERSION) && set.settings_window_width.is_some_and(|v| v > 0.) && set.settings_window_height.is_some_and(|v| v > 0.);
        let pick = |own: Option<f64>, usual: f64| if keep { own.unwrap_or(usual) } else { usual };
        let w = pick(set.settings_window_width, 660.).min(max_w).max(600.);
        let h = pick(set.settings_window_height, 760.).min(max_h).max(510.);
        let v = sys::virtual_screen();
        let (vl, vt, vw, vh) = (v.left as f64 / k, v.top as f64 / k, (v.right - v.left) as f64 / k, (v.bottom - v.top) as f64 / k);
        let place = match (set.settings_window_left, set.settings_window_top) {
            (Some(l), Some(t)) if l.is_finite() && t.is_finite() && l > vl - w + 120. && l < vl + vw - 120. && t >= vt - 8. && t < vt + vh - 80. => (l * k, t * k),
            _ => {
                let (x, y) = sys::cursor();
                let m = sys::monitor_at(x as f64, y as f64).work;
                (m.x + (m.width - w * k) / 2., m.y + (m.height - h * k) / 2.)
            }
        };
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
        unsafe {
            let _ = ShowWindow(self.hwnd(), SW_SHOW);
        }
        self.shown.set(true);
        self.kit.invalidate_all();
        self.drift();
    }
    /// Milchiger Hintergrund von Windows, wenn eingeschaltet
    fn backdrop(&self) {
        let h = self.hwnd();
        let wanted = stored().blur && !sys::high_contrast();
        unsafe {
            let left = if wanted { -1 } else { 0 };
            let _ = DwmExtendFrameIntoClientArea(h, &MARGINS { cxLeftWidth: left, ..Default::default() });
        }
        let done = sys::attribute(h, 38, if wanted { 3 } else { 1 });
        sys::attribute(h, 20, look().dark as i32);
        self.acrylic.set(wanted && done);
        log::write(&format!("DWM backdrop={wanted}, applied={done}"));
    }
    pub fn close(self: &Rc<Self>) {
        if self.closed.replace(true) {
            return;
        }
        // Platz für 1:1 oder die Farbwahl ist geliehen: gemerkt wird die Größe davor.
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
            let g = self.glide.get();
            self.rest.get().or(g.running.then_some(g.to)).unwrap_or_else(|| sys::bounds(h))
        };
        change(|s| {
            s.settings_window_width = Some(at.width / k);
            s.settings_window_height = Some(at.height / k);
            s.settings_window_left = Some(at.x / k);
            s.settings_window_top = Some(at.y / k);
            s.settings_window_version = Some(VERSION.into());
        });
        self.drop_colors();
        self.meter.stop();
        run::cancel(self.linger.replace(0));
        run::cancel(self.drift.replace(0));
        run::cancel(self.line.get().idle);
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
        let gone = self.selected.get().is_none_or(|s| !ids.contains(&s));
        if gone {
            self.selected.set(ids.first().copied());
        }
        self.icons.borrow_mut().retain(|id, _| ids.contains(id));
        for id in ids {
            self.load_icons(id);
        }
        if gone && self.shown.get() {
            self.refresh_page();
        }
        self.update_status();
        self.place_pill();
        self.kit.invalidate_all();
    }
    fn load_icons(self: &Rc<Self>, id: Guid) {
        let a = app();
        let targets: Vec<String> = a.state.borrow().group(id).map(|g| g.items.iter().map(|e| e.target.clone()).collect()).unwrap_or_default();
        let list: Icons = targets
            .iter()
            .enumerate()
            .map(|(i, target)| {
                let (me, target) = (Rc::downgrade(self), target.clone());
                shell::icon(&a.resolve(&target), move |icon| {
                    let Some(me) = me.upgrade().filter(|m| !m.closed.get()) else { return };
                    let same = app().state.borrow().group(id).is_some_and(|g| g.items.get(i).is_some_and(|e| e.target == target));
                    if same && let Some(slot) = me.icons.borrow_mut().get_mut(&id).and_then(|l| l.get_mut(i)) {
                        *slot = icon;
                    }
                    me.kit.invalidate(RAIL | PAGE);
                })
            })
            .collect();
        self.icons.borrow_mut().insert(id, list);
    }
    pub fn refresh_page(self: &Rc<Self>) {
        self.drop_colors();
        self.switching.set(false);
        self.scale_label.set(self.whole.get());
        self.kit.drop_sliders();
        self.kit.close_list(false);
        self.kit.reset_scroll(self.page_id());
        self.seen.borrow_mut().remove(&self.page_id());
        if self.scope.get() == Scope::App {
            self.last_tab.set(Scope::Bubbles);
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
        self.drop_colors();
        self.speaking.set(false);
        self.speech.set(None);
        // Der Stand ist schon umgestellt; das alte Bild steht noch auf der Fläche.
        self.keep_picture(false);
        self.refresh_groups();
        self.refresh_page();
    }
    pub fn page_id(&self) -> Id {
        ("seite", self.scope.get() as usize)
    }

    // ---- Maße
    pub fn pane(&self) -> Rect {
        let (w, h) = self.kit.size();
        Rect::new(205., 63., w - 1. - 26. - 205., h - 101. - 63.)
    }
    pub fn body_top(&self) -> f64 {
        if self.scope.get() == Scope::App { 127. } else { 177. }
    }
    pub fn footprint(&self) -> PixelRect {
        let a = app();
        let s = a.state.borrow();
        geometry::folder(&s.settings, self.selected.get().and_then(|g| s.group(g)).map_or(0, |g| g.items.len()))
    }
    pub fn preview_scale(&self) -> f64 {
        if self.whole.get() { 1. } else { 1. / 3. }
    }
    /// Bühne um die Vorschau: 8 px Rand und 8 px Abstand darüber
    pub fn stage(&self, scale: f64) -> (f64, f64) {
        let f = self.footprint();
        (f.width * scale + 8., f.height * scale + 16.)
    }
    pub fn folder_view(&self) -> Rect {
        let p = self.pane();
        let s = stored();
        let sliders = !s.frosted() as i32 + s.liquid_glass as i32 + 1;
        let top = self.body_top() + sliders as f64 * (24. + 13. + 13. * 1.330078125) + 48.;
        Rect::new(p.x, top, p.width, (p.bottom() - top).max(0.))
    }

    // ---- Platz schaffen und zurückgeben
    fn normal(&self) -> bool {
        self.shown.get() && self.kit.visible() && !unsafe { IsZoomed(self.hwnd()).as_bool() }
    }
    fn bounds(&self) -> PixelRect {
        sys::bounds(self.hwnd())
    }
    fn glide_to(self: &Rc<Self>, to: PixelRect) {
        let on = animate();
        self.glide.set(Glide { from: self.bounds(), to, start: now(), running: on });
        if on { self.kit.wake() } else { self.move_to(to) }
    }
    fn move_to(&self, r: PixelRect) {
        let (l, t, right, bottom) = (r.x.round_ties_even(), r.y.round_ties_even(), r.right().round_ties_even(), r.bottom().round_ties_even());
        unsafe {
            let _ = SetWindowPos(self.hwnd(), None, l as i32, t as i32, (right - l) as i32, (bottom - t) as i32, SWP_NOACTIVATE | SWP_NOZORDER);
        }
    }
    fn make_room(self: &Rc<Self>, reason: &'static str, wider: f64, taller: f64, grow_only: bool) {
        if !self.normal() {
            return;
        }
        let k = self.kit.scale();
        let g = self.glide.get();
        let now = self.bounds();
        let rest = self.rest.get().unwrap_or(if g.running { g.to } else { now });
        let work = sys::monitor_at(now.center().0, now.center().1).work;
        let least = |rest: f64, now: f64| if grow_only { rest.max(now) } else { rest };
        let width = (now.width + wider * k).ceil().max(least(rest.width, now.width)).min(work.width);
        let height = (now.height + taller * k).ceil().max(least(rest.height, now.height)).min(work.height);
        if (width - rest.width).abs() < 1. && (height - rest.height).abs() < 1. {
            return self.give_back(reason);
        }
        let to = PixelRect::new(now.x.min(work.right() - width).max(work.x), now.y.min(work.bottom() - height).max(work.y), width, height);
        if self.rest.get().is_none() {
            self.rest.set(Some(rest));
        }
        self.grown.set(Some(to));
        self.room_for.set(Some(reason));
        self.glide_to(to);
    }
    fn give_back(self: &Rc<Self>, reason: &'static str) {
        if self.room_for.get() != Some(reason) {
            return;
        }
        let Some(rest) = self.rest.take() else { return };
        let grown = self.grown.take();
        self.room_for.set(None);
        if !self.normal() {
            return;
        }
        // Wurde das Fenster inzwischen verschoben, bleibt es dort.
        let g = self.glide.get();
        let now = if g.running { g.to } else { self.bounds() };
        let (dx, dy) = grown.map_or((0., 0.), |g| (now.x - g.x, now.y - g.y));
        self.glide_to(PixelRect::new(rest.x + dx, rest.y + dy, rest.width, rest.height));
    }
    fn fit_preview(self: &Rc<Self>, grow_only: bool) {
        if self.scope.get() != Scope::Window {
            return;
        }
        if !self.whole.get() {
            return self.give_back("vorschau");
        }
        let ((w, h), v) = (self.stage(1.), self.folder_view());
        self.make_room("vorschau", w - v.width + 2., h - v.height + 2., grow_only);
    }
    /// Passt die 1:3-Vorschau nicht ganz, wird das Fenster dauerhaft höher.
    fn fit_folder_tab(self: &Rc<Self>) {
        if self.scope.get() != Scope::Window || self.rest.get().is_some() || !self.normal() {
            return;
        }
        let taller = self.stage(self.preview_scale()).1 - self.folder_view().height + 2.;
        if taller <= 1. {
            return;
        }
        let g = self.glide.get();
        let now = if g.running { g.to } else { self.bounds() };
        let work = sys::monitor_at(now.center().0, now.center().1).work;
        let height = (now.height + taller * self.kit.scale()).ceil().min(work.height);
        self.glide_to(PixelRect::new(now.x, now.y.min(work.bottom() - height).max(work.y), now.width, height));
    }
    /// 1:3 ↔ 1:1: altes Bild ganz aus, Fenster gleitet, neues Bild ein. Klicks dazwischen verfallen.
    fn switch_scale(self: &Rc<Self>) {
        if self.switching.get() {
            return;
        }
        self.whole.set(!self.whole.get());
        let whole = self.whole.get();
        if !animate() {
            self.scale_label.set(whole);
            self.fit_preview(false);
            return self.kit.invalidate_all();
        }
        self.switching.set(true);
        let tilt = if whole { 14. } else { -14. };
        self.kit.play(SCALE, "turn", Tween::new(1., 0., 140., ease::sine_in));
        self.kit.play(SCALE, "lean", Tween::new(0., tilt, 140., ease::sine_in));
        let me = self.clone();
        run::after(140., move || {
            me.scale_label.set(whole);
            me.kit.play(SCALE, "turn", Tween::new(0., 1., 180., ease::sine_out));
            me.kit.play(SCALE, "lean", Tween::new(-tilt, 0., 180., ease::sine_out));
        });
        self.fade_preview(0., 200., ease::cubic_in);
        let me = self.clone();
        run::after(200., move || {
            if me.closed.get() || !me.switching.get() {
                return;
            }
            me.kit.invalidate_all();
            me.fit_preview(false);
            me.finish_scale();
        });
    }
    fn finish_scale(self: &Rc<Self>) {
        let me = self.clone();
        run::after(15., move || {
            if me.closed.get() {
            } else if me.glide.get().running {
                me.finish_scale();
            } else {
                me.fade_preview(1., 340., ease::cubic_out);
                run::after(340., move || me.switching.set(false));
            }
        });
    }
    fn fade_preview(self: &Rc<Self>, to: f64, ms: f64, curve: fn(f64) -> f64) {
        self.kit.play(PREVIEW, "o", Tween::new(1. - to, to, ms, curve));
        self.kit.invalidate(PAGE);
    }

    // ---- Gruppe und Seite wechseln
    fn index(&self, g: Guid) -> Option<usize> {
        app().state.borrow().groups.iter().position(|x| x.id == g)
    }
    fn place_pill(self: &Rc<Self>) {
        let Some(i) = self.selected.get().and_then(|g| self.index(g)) else { return self.kit.forget(PILL, "y") };
        let y = i as f64 * ROW;
        match self.kit.tween(PILL, "y") {
            Some(t) if (t.to - y).abs() <= 0.5 => {}
            Some(t) if animate() && self.shown.get() => self.kit.play(PILL, "y", Tween::new(t.value(), y, Spring::new(0.4, 0.86).settle_time() * 1000., spring_pill)),
            _ => self.kit.play(PILL, "y", Tween::still(y)),
        }
    }
    fn glide_pill(self: &Rc<Self>, g: Guid) {
        if let (Some(i), Some(t)) = (self.index(g), self.kit.tween(PILL, "y")) {
            self.kit.play(PILL, "y", Tween::new(t.value(), i as f64 * ROW, (PAGE_OUT + PAGE_IN) * 1000., ease::cubic_in_out));
            self.kit.invalidate(RAIL);
        }
    }
    pub fn select(self: &Rc<Self>, g: Guid) {
        if self.incoming.get().is_some() {
            self.incoming.set(Some(g));
            return self.glide_pill(g);
        }
        let from_app = self.scope.get() == Scope::App;
        if self.selected.get() == Some(g) && !from_app {
            return;
        }
        self.cancel_colors();
        if from_app || !animate() {
            if animate() {
                self.keep_picture(false);
            }
            return self.show_group(g);
        }
        self.incoming.set(Some(g));
        self.glide_pill(g);
        self.fade_preview(0., PAGE_OUT * 1000., ease::cubic_in);
        let me = self.clone();
        run::after(PAGE_OUT * 1000., move || {
            if let Some(next) = me.incoming.take().filter(|_| !me.closed.get()) {
                me.show_group(next);
                me.fade_preview(1., PAGE_IN * 1000., ease::cubic_out);
            }
        });
    }
    fn show_group(self: &Rc<Self>, g: Guid) {
        self.selected.set(Some(g));
        if self.scope.get() == Scope::App {
            self.scope.set(Scope::Bubbles);
        }
        self.refresh_groups();
        self.refresh_page();
        if self.scope.get() == Scope::Window {
            if self.whole.get() { self.fit_preview(true) } else { self.fit_folder_tab() }
        }
    }
    pub fn select_scope(self: &Rc<Self>, scope: Scope) {
        self.cancel_colors();
        let old = self.scope.get();
        let animated = scope != old && animate();
        let page = (scope == Scope::App) != (old == Scope::App);
        if animated {
            self.keep_picture(!page);
        }
        if old == Scope::Window && scope != Scope::Window && self.whole.get() {
            self.whole.set(false);
            self.give_back("vorschau");
        }
        if scope != Scope::App {
            let at = |s| if s == Scope::Window { 1. } else { 0. };
            let from = if page { 0. } else { self.kit.tween(TABS, "x").map_or(at(old), |t| t.value()) };
            let t = if animated && from != at(scope) { Tween::new(from, at(scope), Spring::new(0.38, 0.86).settle_time() * 1000., spring_tab) } else { Tween::still(at(scope)) };
            self.kit.play(TABS, "x", t);
            self.last_tab.set(scope);
        }
        self.scope.set(scope);
        self.refresh_page();
        self.fit_folder_tab();
    }
    /// Hält das Bild der jetzigen Seite für den Wechsel fest: aus der fertigen Fläche, der Grund wird abgezogen.
    fn keep_picture(self: &Rc<Self>, body: bool) {
        if !animate() || !self.kit.visible() {
            return;
        }
        let p = self.pane();
        let at = if body { Rect::new(p.x, self.body_top(), p.width, p.bottom() - self.body_top()) } else { p };
        let at = Rect::new(at.x - 28., at.y, at.width + 28., at.height);
        let picture = self.kit.picture(at, |u| if body { self.body(u) } else { self.page(u) });
        *self.ghost.borrow_mut() = Some(Ghost { picture, at, body, start: now() });
        self.kit.wake();
    }

    // ---- Farbwahl
    fn current_color(&self) -> String {
        let a = app();
        let s = a.state.borrow();
        if self.scope.get() == Scope::App { s.settings.app_color.clone() } else { s.settings.color(self.selected.get().and_then(|g| s.group(g))) }
    }
    pub fn open_colors(self: &Rc<Self>, mode: bool) {
        if self.panel.borrow().is_some() || self.scope.get() == Scope::Window {
            return;
        }
        let s = stored();
        let dark = look().dark;
        self.editing_mode.set(mode);
        self.editing_dark.set(dark);
        let (color, opacity) = if mode { (mode_color(&s, dark), Some(if dark { s.dark_mode_opacity } else { s.light_mode_opacity })) } else { (self.current_color(), None) };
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
        *self.panel.borrow_mut() = Some(ColorPanel::new(&color, opacity, edited, cancel));
        self.leaving.borrow_mut().take();
        self.kit.reset_scroll(COLORS);
        self.kit.drop_sliders();
        if animate() {
            self.hand.set(Some(Hand { start: now(), to_colors: true }));
            self.kit.play(if mode { MODE_APPLY } else { COLOR }, "text", Tween::new(0., 1., 260., ease::cubic_out));
        }
        self.kit.set_focus(Some(color::WHEEL));
        self.refresh_draft();
        let view = self.pane().bottom() - self.details_top() - 8.;
        if color::HEIGHT - view > 0.5 {
            self.make_room("farbwahl", 0., color::HEIGHT - view + 4., false);
        }
        self.kit.invalidate_all();
    }
    fn refresh_draft(&self) {
        let Some(p) = self.panel.borrow().clone() else { return };
        if self.editing_mode.get() {
            look::apply(&stored(), Some(&p.hex()), Some(p.opacity()));
        } else if self.scope.get() == Scope::App {
            look::set_accent(&p.hex());
        }
    }
    pub fn apply_colors(self: &Rc<Self>) {
        let Some(p) = self.panel.borrow().clone().filter(|p| p.valid()) else { return };
        let (color, a) = (p.hex(), app());
        if self.editing_mode.get() {
            let dark = self.editing_dark.get();
            change(|s| {
                if dark {
                    (s.dark_mode_color, s.dark_mode_opacity) = (Some(color), p.opacity());
                } else {
                    (s.light_mode_color, s.light_mode_opacity) = (Some(color), p.opacity());
                }
            });
            self.cancel_colors();
            return a.apply_settings();
        }
        if self.scope.get() == Scope::App {
            change(|s| s.app_color = color);
        } else {
            model::set_color(&mut a.state.borrow_mut(), self.selected.get(), &color);
        }
        self.cancel_colors();
        a.apply_appearance();
    }
    pub fn cancel_colors(self: &Rc<Self>) {
        let Some(p) = self.panel.borrow_mut().take() else { return };
        let mode = self.editing_mode.replace(false);
        let s = stored();
        if mode { look::apply(&s, None, None) } else { look::set_accent(&s.app_color) }
        self.kit.drop_sliders();
        if animate() && self.kit.visible() {
            *self.leaving.borrow_mut() = Some(p);
            self.hand.set(Some(Hand { start: now(), to_colors: false }));
            if !mode {
                self.kit.play(COLOR, "text", Tween::new(0., 1., 260., ease::cubic_out));
            }
            self.kit.wake();
        }
        self.kit.set_focus(Some(COLOR));
        self.give_back("farbwahl");
        self.kit.invalidate_all();
    }
    /// Ohne Übergang, wenn die Seite ohnehin neu entsteht
    fn drop_colors(self: &Rc<Self>) {
        if self.panel.borrow().is_some() {
            self.cancel_colors();
        }
        self.leaving.borrow_mut().take();
        self.hand.set(None);
    }

    // ---- Trennlinie
    fn drift(self: &Rc<Self>) {
        if self.drift.get() != 0 || self.closed.get() || !self.kit.visible() || !animate() {
            return;
        }
        let me = Rc::downgrade(self);
        self.drift.set(run::after(50., move || {
            if let Some(me) = me.upgrade() {
                me.drift.set(0);
                me.kit.invalidate(NEW);
                me.drift();
            }
        }));
    }
    fn show_thumb(self: &Rc<Self>, visible: bool) {
        if visible && self.line.get().length <= 0. {
            return;
        }
        let at = self.kit.tween(THUMB, "o").map_or(0., |t| t.value());
        let goal = visible as i32 as f64;
        if self.kit.tween(THUMB, "o").is_none_or(|t| t.to != goal) {
            self.kit.play(THUMB, "o", Tween::new(at, goal, if visible { 160. } else { 450. }, ease::cubic_out));
            self.kit.invalidate(DIVIDER);
        }
    }
    fn rest_thumb(self: &Rc<Self>) {
        let mut l = self.line.get();
        run::cancel(l.idle);
        let me = Rc::downgrade(self);
        l.idle = run::after(1100., move || {
            let Some(me) = me.upgrade().filter(|m| !m.closed.get()) else { return };
            if me.line.get().grab.is_some() || me.kit.hovered() == Some(THUMB) { me.rest_thumb() } else { me.show_thumb(false) }
        });
        self.line.set(l);
    }
    fn place_thumb(&self) {
        let mut l = self.line.get();
        let s = l.active.map(|id| self.kit.scroll(id)).unwrap_or_default();
        if s.room() <= 0. {
            l.goal.1 = 0.;
            (l.top, l.length, l.morph) = (l.goal.0, 0., None);
        } else {
            let length = (s.view.height * s.view.height / s.content).max(28.);
            l.goal = (s.view.y + (s.view.height - length) * s.offset / s.room(), length);
            let p = l.morph.map_or(1., |start| ((now() - start) / 0.42).clamp(0., 1.));
            if p >= 1. {
                l.morph = None;
            }
            let p = ease::smootherstep(p);
            l.top = l.from.0 + (l.goal.0 - l.from.0) * p;
            l.length = l.from.1 + (l.goal.1 - l.from.1) * p;
            if l.morph.is_none() {
                (l.top, l.length) = l.goal;
            }
        }
        self.line.set(l);
    }

    // ---- Zeichnen: Teile
    fn thumb(&self, u: &Ui, g: Guid, r: Rect, icons: &Icons, inner: f64, material: bool) {
        let a = app();
        let state = a.state.borrow();
        if material {
            u.c.fill(r, geometry::radius(state.settings.corner_roundness, r.width, r.height), &look::bubble_glass(&state.settings, state.group(g)));
        }
        let cell = (r.width - 2. * inner) / 3.;
        let at = |i: usize, inset: f64| Rect::new(r.x + inner + (i % 3) as f64 * cell + inset, r.y + inner + (i / 3) as f64 * cell + inset, cell - 2. * inset, cell - 2. * inset);
        if icons.is_empty() {
            for i in 0..9 {
                u.c.fill(at(i, 3.), 3., &look().muted.fade(0.16).into());
            }
        }
        for (i, icon) in icons.iter().take(9).enumerate() {
            if let Some(icon) = icon {
                u.c.icon(icon, fit(at(i, 2.), icon.aspect()), 1.);
            }
        }
    }
    fn rail(self: &Rc<Self>, u: &Ui, h: f64) {
        let l = look();
        let view = Rect::new(13., 59., 154., h - 1. - 72. - 59.);
        let groups: Vec<(Guid, String)> = app().state.borrow().groups.iter().map(|g| (g.id, g.name.clone())).collect();
        u.scrolled(LIST, view, 26., |top| {
            if groups.is_empty() {
                let text = u.text(&t("Noch keine Bubbles", "No bubbles yet"), SMALL, view.x + 8., top + 10., l.muted);
                return text + 10.;
            }
            if self.selected.get().is_some() {
                u.c.fill(Rect::new(view.x, top + u.running(PILL, "y", 0.), view.width, 76.), 12., &l.hover.into());
            }
            let icons = self.icons.borrow();
            let none = vec![];
            for (i, (id, name)) in groups.iter().enumerate() {
                let r = Rect::new(view.x, top + i as f64 * ROW, view.width, 76.);
                let me = ("gruppe", i);
                let chosen = self.selected.get() == Some(*id);
                let sheen = u.toward(me, "sheen", if u.over(me) && !chosen { 0.55 } else { 0. }, 180., 300., ease::cubic_out);
                u.c.fill(r, 12., &l.hover.fade(sheen).into());
                self.thumb(u, *id, Rect::new(r.x + 8., r.y + 10., 56., 56.), icons.get(id).unwrap_or(&none), 7., true);
                // Lange Namen schrumpfen, statt mitten im Wort umzubrechen.
                let label = u.measure(name, SMALL.weight(500));
                let k = (72. / label.width.max(1.)).min(1.);
                let mid = r.center().1;
                u.c.scaled(k, k, r.x + 74., mid, || u.c.text(&label, r.x + 74., mid - label.height / 2., l.ink));
                let hint = tr!("{} · Rechtsklick für Aktionen", "{} · right-click for actions", name);
                let (weak, id) = (Rc::downgrade(self), *id);
                u.hit(me, r, &hint, IDC_HAND, true, move |e| {
                    match (e, weak.upgrade()) {
                        (Event::Click, Some(s)) => s.select(id),
                        (Event::Right, _) => run::post(move || menu::show(actions(id, false))),
                        _ => return false,
                    }
                    true
                });
                u.means(me, Role::Button, name);
            }
            groups.len() as f64 * ROW
        });
    }
    fn new_button(self: &Rc<Self>, u: &Ui, h: f64) {
        let l = look();
        let r = Rect::new(21., h - 69., 136., 50.);
        u.c.layer(r, None, if u.held(NEW_BUTTON) { 0.75 } else { 1. }, None, || {
            u.c.fill(r, 12., &l.line.fade(0.55).into());
            u.c.dashes(r.inset(0.7), 12., 1.4, l.muted.fade(0.7), &[4., 3.], if animate() { -(now() / 1.6 * 7. % 7.) } else { 0. });
            u.sheen(NEW_BUTTON, r, 12., 0.45);
            u.label(&t("Neu", "New"), SMALL, r, Align::Center, l.ink);
        });
        u.click(NEW_BUTTON, r, &t("Neue Bubble", "New bubble"), || app().create_group());
        u.named(NEW_BUTTON, &t("Neu", "New"));
    }
    fn title(self: &Rc<Self>, u: &Ui, w: f64) {
        let l = look();
        u.c.icon_fine(&super::logo(), Rect::new(19., 10., 26., 26.));
        let name = u.measure("DesktopBubbles", Font::ui(14.));
        u.c.text(&name, 55., 10., l.ink);
        u.reads("DesktopBubbles", Rect::new(55., 10., name.width, name.height));
        let h = self.hwnd();
        u.hit(("marke", 0), Rect::new(19., 6., w - 1. - 8. - 34. - 19., 34.), "", IDC_ARROW, false, move |e| {
            if let Event::Down(..) = e {
                run::post(move || unsafe {
                    let _ = ReleaseCapture();
                    run::native(|| SendMessageW(h, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(LPARAM(0))));
                });
            }
            false
        });
        let me = Rc::downgrade(self);
        u.icon_button(("schliessen", 0), Rect::new(w - 43., 6., 34., 34.), '\u{E8BB}', false, true, true, &t("Verwaltung schließen", "Close management"), move || {
            if let Some(me) = me.upgrade() {
                me.close();
            }
        });
    }
    fn gear(self: &Rc<Self>, u: &Ui, w: f64, h: f64) {
        let l = look();
        let open = self.scope.get() == Scope::App;
        let ms = |v: f64| if animate() && self.shown.get() { v } else { 0. };
        let turn = u.toward(SETTINGS, "drehung", if open { -135. } else { 0. }, ms(600.), ms(600.), |t| ease::back_in_out(t, 0.3));
        let lit = u.toward(SETTINGS, "licht", if open { 1. } else { 0. }, ms(320.), ms(320.), ease::linear);
        let swell = u.swell(SETTINGS, u.over(SETTINGS), 1.2);
        let r = Rect::new(w - 51., h - 62., 36., 36.);
        u.shape('\u{E713}', 20., r.center(), swell, turn, l.ink.mix(Rgba::argb(0xFFF2B11B), lit), 0.);
        let me = Rc::downgrade(self);
        u.click(SETTINGS, r, &t("Anwendung und allgemeine Einstellungen", "App and general settings"), move || {
            if let Some(me) = me.upgrade() {
                me.select_scope(if me.scope.get() == Scope::App { Scope::Bubbles } else { Scope::App });
            }
        });
        u.named(SETTINGS, &t("Einstellungen", "Settings"));
    }
    fn divider(self: &Rc<Self>, u: &Ui, h: f64) {
        let l = look();
        u.c.fill(Rect::new(176.5, 45., 1., h - 1. - 18. - 45.), 0., &l.line.into());
        self.place_thumb();
        let d = self.line.get();
        if d.morph.is_some() {
            u.moving();
        }
        let shown = u.running(THUMB, "o", 0.);
        if d.length <= 0. {
            return;
        }
        u.c.fill(Rect::new(174.5, d.top, 4., d.length), 2., &l.muted.fade(shown).into());
        // Nur beim Betreten; jedes Bild neu anzustoßen, ließe das Fenster ohne Ende zeichnen.
        if u.over(THUMB) && self.kit.tween(THUMB, "o").is_none_or(|t| t.to != 1.) {
            let me = self.clone();
            run::post(move || {
                me.show_thumb(true);
                me.rest_thumb();
            });
        }
        let me = Rc::downgrade(self);
        u.hit(THUMB, Rect::new(169.5, d.top - 6., 14., d.length + 12.), "", IDC_ARROW, false, move |e| {
            let Some(me) = me.upgrade() else { return false };
            let mut l = me.line.get();
            let Some(id) = l.active else { return false };
            match e {
                Event::Down(_, y) => l.grab = Some((y, me.kit.scroll(id).offset)),
                Event::Drag(_, y) => {
                    if let Some((from, offset)) = l.grab {
                        let s = me.kit.scroll(id);
                        me.kit.scroll_to(id, offset + (y - from) * s.content / s.view.height.max(1.));
                    }
                    return false;
                }
                Event::Up => l.grab = None,
                _ => return false,
            }
            me.line.set(l);
            if e == Event::Up {
                me.rest_thumb();
            }
            false
        });
    }

    // ---- Zeichnen: Seite
    fn page(self: &Rc<Self>, u: &Ui) {
        self.heading(u);
        u.ranked(2, || self.body(u));
    }
    fn heading(self: &Rc<Self>, u: &Ui) {
        let l = look();
        let p = self.pane();
        let open = self.scope.get() == Scope::App;
        let font = Font::bold(27.);
        let word = if open { t("Einstellungen", "Settings") } else { t("Aussehen", "Appearance") };
        let title = u.measure(&word, font);
        let read = |x: f64, y: f64| u.reads(&word, Rect::new(x, y, title.width, title.height));
        let row = Rect::new(p.x, p.y, p.width, 40.);
        let y = row.y + (40. - title.height) / 2.;
        if !open {
            u.c.text(&title, row.x + (row.width - title.width) / 2., y, l.ink);
            read(row.x + (row.width - title.width) / 2., y);
            return self.tabs(u, Rect::new(p.x, p.y + 56., p.width, 40.));
        }
        let x = row.x + (row.width - (20. + title.width + 120.)) / 2.;
        let back: Id = ("zurueck", 0);
        let r = Rect::new(x - 26., row.y, 46., 40.);
        let k = u.swell(back, u.over(back), 1.18);
        let arrow = Rect::new(r.x + 14., r.y + 10., 20., 20.);
        u.c.scaled(k, k, arrow.center().0, arrow.center().1, || u.label("\u{E72B}", Font::icon(20.), arrow, Align::Center, l.ink));
        let me = Rc::downgrade(self);
        u.click(back, r, &t("Zurück", "Back"), move || {
            if let Some(me) = me.upgrade() {
                me.select_scope(Scope::Bubbles);
            }
        });
        u.named(back, &t("Zurück zur Miniaturansicht", "Back to the miniature view"));
        u.c.text(&title, x + 20., y, l.ink);
        read(x + 20., y);
        self.language(u, Rect::new(x + 20. + title.width + 16., row.y + 4.5, 104., 33.));
    }
    /// Zeigt die Sprache, zu der man wechselt; Klick, Ziehen um 8 px oder Pfeiltasten schalten um.
    fn language(self: &Rc<Self>, u: &Ui, r: Rect) {
        let l = look();
        let english = english();
        let p = u.running(LANGUAGE, "x", 0.);
        let line = if u.over(LANGUAGE) { l.accent } else { l.line };
        u.c.border(r, r.height / 2., 1., &l.control.into(), &line.into());
        let (from, to) = if english { (0., 71.) } else { (71., 0.) };
        let (a, b) = if english { (37., 13.) } else { (13., 37.) };
        let fade = u.running(LANGUAGE, "text", 1.);
        u.label(if english { "Deutsch" } else { "English" }, Font::bold(12.5), Rect::new(r.x + 1. + a + (b - a) * p, r.y, 80., r.height), Align::Left, l.ink.fade(fade));
        let knob = Rect::new(r.x + 3. + from + (to - from) * p, r.y + 3., 27., 27.);
        for i in 0..5 {
            let d = i as f64;
            u.c.fill(knob.shift(0., 2.).inset(d - 2.5), 20., &Rgba { a: 14, ..BLACK }.into());
        }
        let face = knob.inset(2.);
        u.c.layer(face, Some(face.width / 2.), 1., None, || flag(u.c, face, !english));
        u.c.stroke(knob.inset(1.), 13.5, 2., &l.accent.into());
        let me = Rc::downgrade(self);
        let hint = if english { "Auf Deutsch umstellen" } else { "Switch to English" };
        u.hit(LANGUAGE, r, hint, IDC_HAND, true, move |e| {
            let Some(me) = me.upgrade() else { return false };
            match e {
                Event::Down(x, _) => me.speech.set(Some(x)),
                Event::Drag(x, _) if me.speech.get().is_some_and(|s| (x - s).abs() >= 8.) => {
                    me.speech.set(None);
                    me.speak();
                }
                Event::Click | Event::Key(VK_LEFT | VK_RIGHT) => me.speak(),
                _ => return false,
            }
            true
        });
        u.means(LANGUAGE, Role::Button, hint);
    }
    fn speak(self: &Rc<Self>) {
        if self.speaking.replace(true) {
            return;
        }
        let target = if english() { "de" } else { "en" };
        if !animate() {
            return run::post(move || app().set_language(target));
        }
        self.kit.play(LANGUAGE, "x", Tween::new(0., 1., 280., ease::cubic_out));
        self.kit.play(LANGUAGE, "text", Tween::new(1., 0., 140., ease::cubic_out));
        self.kit.invalidate(PAGE);
        let me = self.clone();
        run::after(280., move || {
            if !me.closed.get() {
                app().set_language(target);
            }
            me.kit.forget(LANGUAGE, "x");
            me.kit.forget(LANGUAGE, "text");
            me.kit.invalidate(PAGE);
        });
    }
    fn tabs(self: &Rc<Self>, u: &Ui, r: Rect) {
        let l = look();
        u.c.border(r, 14., 1., &l.control.into(), &l.line.into());
        let chosen = if self.scope.get() == Scope::Window { 1. } else { 0. };
        let width = (r.width - 8.) / 2.;
        let pill = Rect::new(r.x + 4. + width * u.running(TABS, "x", chosen), r.y + 4., width, r.height - 8.);
        let scopes = [Scope::Bubbles, Scope::Window];
        let label = |i: usize, ink: Rgba| u.label(&scope_label(scopes[i]), SMALL, Rect::new(r.x + i as f64 * r.width / 2., r.y, r.width / 2., r.height), Align::Center, ink);
        for i in 0..4 {
            u.c.fill(pill.shift(0.7, 0.7).inset(i as f64 - 2.), 12., &Rgba { a: 11, ..BLACK }.into());
        }
        u.c.fill(pill, 11., &l.accent.into());
        (0..2).for_each(|i| label(i, l.ink));
        // Die weiße Fassung liegt nur im Umriss der Kapsel und wandert mit ihr.
        u.c.layer(pill, Some(11.), 1., None, || (0..2).for_each(|i| label(i, WHITE)));
        let hints = [t("Mini-Bubbles auf dem Desktop", "Mini bubbles on the desktop"), t("Geöffnetes App-Raster", "Opened app grid")];
        for i in 0..2 {
            let me = Rc::downgrade(self);
            u.click(("reiter", 1 + i), Rect::new(r.x + i as f64 * r.width / 2., r.y, r.width / 2., r.height), &hints[i], move || {
                if let Some(me) = me.upgrade().filter(|m| m.scope.get() != scopes[i]) {
                    me.select_scope(scopes[i]);
                }
            });
            u.named(("reiter", 1 + i), &scope_label(scopes[i]));
        }
    }
    fn details_top(&self) -> f64 {
        self.body_top() + match self.scope.get() {
            Scope::App => 80.,
            Scope::Bubbles => 108.,
            Scope::Window => 0.,
        }
    }
    fn body(self: &Rc<Self>, u: &Ui) {
        let p = self.pane();
        let s = stored();
        let scope = self.scope.get();
        let top = self.details_top();
        let area = Rect::new(p.x, top, p.width, (p.bottom() - top).max(0.));
        if scope == Scope::Window {
            return self.folder(u, area, &s);
        }
        // Regler und Farbwahl lösen sich ab: erst ganz aus, dann ein.
        let panel = self.panel.borrow().clone();
        let old = self.leaving.borrow().clone();
        let (mut details, mut colors) = if panel.is_some() { (0., 1.) } else { (1., 0.) };
        if let Some(h) = self.hand.get().filter(|_| u.live()) {
            let t = now() - h.start;
            let (out, into) = (1. - ease::cubic_in((t / PAGE_OUT).min(1.)), ease::cubic_out(((t - PAGE_OUT) / PAGE_IN).clamp(0., 1.)));
            (details, colors) = if h.to_colors { (out, into) } else { (into, out) };
            u.moving();
        }
        u.c.layer(area, None, details, None, || {
            u.scrolled(self.page_id(), area, 18., |y| if scope == Scope::App { self.general(u, y, area, &s) } else { self.sliders(u, y, area, &s) });
        });
        if let Some(c) = panel.or(old) {
            let view = Rect::new(area.x, area.y + 8., area.width, (area.height - 8.).max(0.));
            u.c.layer(view, None, colors, None, || {
                u.scrolled(COLORS, view, 0., |y| {
                    let r = Rect::new(view.x, y, view.width, view.height.max(color::HEIGHT));
                    c.draw(u, r);
                    r.height
                })
            });
        }
        // Zuletzt, damit die aufgeklappte Liste über den Reglern liegt
        let row = Rect::new(p.x, self.body_top(), p.width, top - self.body_top());
        u.ranked(1, || self.color_row(u, row, &s));
    }
    /// Kreis mit einer Kapsel daneben; beim Bearbeiten wird sie grün.
    fn color_pill(self: &Rc<Self>, u: &Ui, x: f64, y: f64, s: &BubbleSettings) {
        let l = look();
        let panel = self.panel.borrow().clone();
        let editing = panel.is_some() && !self.editing_mode.get();
        let ms = if animate() { 240. } else { 0. };
        let tint = u.toward(COLOR, "tint", if editing { 1. } else { 0. }, ms, ms, ease::linear);
        let r = Rect::new(x, y, 134., 36.);
        u.c.border(r, 18., 1., &l.control.mix(APPLY, tint).into(), &if editing { APPLY } else { l.line }.into());
        let color = match &panel {
            Some(p) if editing => p.hex(),
            _ if self.scope.get() == Scope::App => s.app_color.clone(),
            _ => self.current_color(),
        };
        u.c.border(Rect::new(x + 1., y + 1., 34., 34.), 17., 1., &Rgba::parse(&color).into(), &WHITE.into());
        let enabled = panel.as_ref().is_none_or(|p| editing && p.valid());
        let me = Rc::downgrade(self);
        u.segment(COLOR, Rect::new(x + 35., y + 1., 98., 34.), &if editing { t("Anwenden", "Apply") } else { t("Ändern", "Change") }, EMPTY, if editing { WHITE } else { l.ink }, enabled, "", move || {
            if let Some(me) = me.upgrade() {
                if me.panel.borrow().is_none() { me.open_colors(false) } else { me.apply_colors() }
            }
        });
    }
    fn color_row(self: &Rc<Self>, u: &Ui, r: Rect, s: &BubbleSettings) {
        let l = look();
        let scope = self.scope.get();
        let head = Font::bold(15.);
        let h = u.text(&if scope == Scope::App { t("Akzentfarbe", "Accent color") } else { t("Farbe", "Color") }, head, r.x, r.y, l.ink);
        let y = r.y + h + 12.;
        self.color_pill(u, r.x, y, s);
        if scope == Scope::App {
            return self.mode_pill(u, r.x + 204., r.y, y, s);
        }
        let x = r.x + r.width - 224.;
        u.text(&t("Glas", "Glass"), head, x, r.y, l.ink);
        let font = Font::ui(14.);
        let field = Rect::new(x, y, 104., u.measure("X", font).height + 16.);
        u.field(field, 12., u.squared(GLASS), l.control, l.line);
        // Vorschau rechts
        let tile = Rect::new(r.right() - 108., r.y, 108., 108.);
        let panel = self.panel.borrow().clone();
        u.c.layer(tile, None, u.running(PREVIEW, "o", 1.), None, || {
            let a = app();
            let g = self.selected.get().and_then(|g| a.group(g));
            let fill = panel.map_or_else(|| look::bubble_glass(s, g.as_ref()), |p| look::color_draft(s, &p.hex()));
            u.c.border(tile, geometry::radius(s.corner_roundness, 108., 108.).clamp(0., 54.), 1., &fill, &look::bubble_rim(s));
            let none = vec![];
            let icons = self.icons.borrow();
            let list = self.selected.get().and_then(|g| icons.get(&g)).unwrap_or(&none);
            self.thumb(u, Guid::EMPTY, tile.inset(13.), list, 0., false);
        });
        let me = Rc::downgrade(self);
        let items = [t("Klar", "Clear"), t("Matt", "Matte"), "Liquid".into()];
        let chosen = if s.liquid_glass { 2 } else if s.glass > 0.65 { 1 } else { 0 };
        let hint = t("Gemeinsamer Glasstil: Klar ist leichter, Matt dichter. Liquid bricht den echten Hintergrund an den Kanten wie eine Glaslinse und gilt für Miniaturen und Ordner.", "Shared glass style: Clear is lighter, Matte denser. Liquid refracts the real background at the edges like a glass lens and applies to miniatures and folders.");
        u.combo(GLASS, field, 12., field, font, false, &items, chosen, &hint, animate(), move |i| {
            let toggled = (i == 2) != stored().liquid_glass;
            change(|s| {
                s.liquid_glass = i == 2;
                if i < 2 {
                    s.glass = if i == 1 { 0.85 } else { 0.45 };
                }
            });
            app().apply_appearance();
            if let Some(me) = me.upgrade().filter(|_| toggled) {
                // Der Regler für die Stärke erscheint oder verschwindet.
                run::post(move || me.refresh_page());
            }
        });
        u.named(GLASS, &t("Glas", "Glass"));
    }
    fn mode_pill(self: &Rc<Self>, u: &Ui, x: f64, top: f64, y: f64, s: &BubbleSettings) {
        let l = look();
        u.text(&t("Farbmodus", "Color mode"), Font::bold(15.), x, top, l.ink);
        let panel = self.panel.borrow().clone();
        let editing = panel.is_some() && self.editing_mode.get();
        let ms = if animate() { 240. } else { 0. };
        let tint = u.toward(MODE_COLOR, "tint", if editing { 1. } else { 0. }, ms, ms, ease::linear);
        let r = Rect::new(x, y, 208., 36.);
        u.field(r, 18., u.squared(THEME), l.control.mix(APPLY, tint), if editing { APPLY } else { l.line });
        let color = match &panel {
            Some(p) if editing => p.hex(),
            _ => mode_color(s, l.dark),
        };
        let circle = Rect::new(x + 1., y + 1., 34., 34.);
        let k = u.swell(MODE_COLOR, u.over(MODE_COLOR), 1.08);
        u.c.scaled(k, k, circle.center().0, circle.center().1, || u.c.border(circle, 17., 1., &Rgba::parse(&color).into(), &WHITE.into()));
        let me = Rc::downgrade(self);
        let hint = if l.dark { t("Dunkle Modusfarbe ändern · Flächen und Steuerelemente", "Change the dark mode color · surfaces and controls") } else { t("Helle Modusfarbe ändern · Flächen und Steuerelemente", "Change the light mode color · surfaces and controls") };
        u.click(MODE_COLOR, circle, &hint, move || {
            if let Some(me) = me.upgrade().filter(|m| !(m.editing_mode.get() && m.panel.borrow().is_some())) {
                me.cancel_colors();
                me.open_colors(true);
            }
        });
        u.named(MODE_COLOR, &t("Modusfarbe ändern", "Change mode color"));
        let field = Rect::new(x + 35., y + 1., 172., 34.);
        if editing {
            let me = Rc::downgrade(self);
            return u.segment(MODE_APPLY, field, &t("Anwenden", "Apply"), EMPTY, WHITE, panel.is_some_and(|p| p.valid()), "", move || {
                if let Some(me) = me.upgrade() {
                    me.apply_colors();
                }
            });
        }
        let values = ["Light", "Dark", "System"];
        let items = [t("Hell", "Light"), t("Dunkel", "Dark"), t("Windows-Standard", "Windows default")];
        let chosen = values.iter().position(|v| *v == s.theme).unwrap_or(2);
        u.combo(THEME, r, 18., field, SMALL, true, &items, chosen, "", animate(), move |i| {
            change(|s| s.theme = values[i].into());
            run::post(|| app().apply_settings());
        });
        u.named(THEME, &t("Farbmodus der Anwendung", "App color mode"));
    }

    /// Regler mit Titel; liefert die Höhe der Zeile.
    #[allow(clippy::too_many_arguments)]
    fn slider(self: &Rc<Self>, u: &Ui, id: Id, y: f64, area: Rect, title: &str, range: (f64, f64), value: f64, unit: &str, quiet: bool, hint: &str, set: impl Fn(f64) + 'static) -> f64 {
        let l = look();
        let name = u.measure(title, Font::bold(13.));
        u.c.text(&name, area.x, y + 8., l.ink);
        u.reads(title, Rect::new(area.x, y + 8., name.width, name.height));
        let height = 8. + name.height + 5. + 24.;
        let track = Rect::new(area.x, y + height - 24., area.width - if quiet { 0. } else { 58. }, 24.);
        let me = Rc::downgrade(self);
        let line = l.line.into();
        let changed: Rc<dyn Fn(f64)> = Rc::new(move |v| {
            set(v);
            if let Some(me) = me.upgrade().filter(|_| quiet) {
                me.show_value(id);
            }
        });
        let shown = u.slider(id, Rect::new(area.x, y, area.width, height), track, false, (range.0, range.1, 1., 10.), value, (&line, l.accent), hint, changed);
        // Transparenz und Stärke gibt es je Bereich, deshalb nennt der Name ihn mit.
        u.named(id, &if matches!(id.0, "transparenz" | "staerke") { format!("{title} · {}", scope_label(self.scope.get())) } else { title.into() });
        let text = format!("{:.0} {unit}", round_away(shown));
        if quiet {
            u.text(&text, SMALL, area.x + name.width + 10., y + 8., l.ink.fade(u.running(id, "wert", 0.)));
        } else {
            u.label(&text, SMALL, Rect::new(track.right(), track.y, 58., 24.), Align::Right, l.ink);
        }
        height
    }
    /// Der Wert erscheint beim Ziehen und verschwindet kurz nach dem Loslassen.
    fn show_value(self: &Rc<Self>, id: Id) {
        let at = self.kit.tween(id, "wert").unwrap_or(Tween::still(0.));
        if at.to != 1. {
            self.kit.play(id, "wert", Tween::new(at.value(), 1., 150., ease::cubic_out));
        }
        run::cancel(self.linger.replace(0));
        let me = Rc::downgrade(self);
        self.linger.set(run::after(900., move || {
            let Some(me) = me.upgrade().filter(|m| !m.closed.get()) else { return };
            me.linger.set(0);
            if me.kit.holding(id) {
                return me.show_value(id);
            }
            me.kit.play(id, "wert", Tween::new(1., 0., 350., ease::cubic_out));
            me.kit.invalidate(PAGE);
        }));
    }
    fn strength(self: &Rc<Self>, u: &Ui, y: f64, area: Rect, s: &BubbleSettings) -> f64 {
        if !s.liquid_glass {
            return 0.;
        }
        let hint = t("Wie tief die Glaskante ist und wie stark sie den Hintergrund bricht. Gilt gemeinsam für Miniaturen und Ordner; Ordner übernehmen sie beim nächsten Öffnen.", "How deep the glass edge is and how strongly it refracts the background. Shared by miniatures and folders; folders take it on when next opened.");
        self.slider(u, ("staerke", 0), y, area, &t("Liquid-Stärke", "Liquid strength"), (0., 100.), s.liquid_strength * 100., "%", false, &hint, |v| {
            change(|s| s.liquid_strength = v / 100.);
            app().apply_appearance();
        })
    }
    fn sliders(self: &Rc<Self>, u: &Ui, top: f64, area: Rect, s: &BubbleSettings) -> f64 {
        let mut y = top;
        let hint = t("Gilt für alle Miniaturen. 100 % blendet Fläche und Rahmen aus. App-Symbole bleiben sichtbar.", "Applies to all miniatures. 100 % hides surface and outline. App icons stay visible.");
        y += self.slider(u, ("transparenz", 1), y, area, &t("Transparenz", "Transparency"), (5., 100.), (1. - s.opacity) * 100., "%", false, &hint, |v| {
            change(|s| s.opacity = 1. - v / 100.);
            app().apply_appearance();
        });
        y += self.strength(u, y, area, s);
        let hint = t("Kantenlänge der Miniatur bei 100 % Windows-Skalierung. Gilt für alle Miniaturen; die Beschriftung bleibt lesbar.", "Edge length of the miniature at 100 % Windows scaling. Applies to all miniatures; the label stays readable.");
        y += self.slider(u, ("groesse", 1), y, area, &t("Größe", "Size"), (48., 144.), s.miniature_size, "px", false, &hint, |v| {
            change(|s| s.miniature_size = v);
            app().apply_appearance();
        });
        let hint = t("Gemeinsame Rundung als Anteil der kürzeren Kante. Miniatur und Ordner bleiben proportional gleich gerundet.", "Shared rounding as a share of the shorter edge. Miniature and folder stay proportionally equally rounded.");
        y += self.slider(u, ("rundung", 0), y, area, &t("Eckenrundung", "Corner rounding"), (0., 50.), s.corner_roundness, "%", false, &hint, |v| {
            change(|s| s.corner_roundness = v);
            app().apply_appearance();
        });
        y - top
    }

    fn folder(self: &Rc<Self>, u: &Ui, area: Rect, s: &BubbleSettings) {
        let l = look();
        let mut y = area.y;
        let frosted = s.frosted();
        if !frosted {
            let hint = t("Gilt für alle Ordner. 100 % blendet Fläche und Rahmen aus. App-Symbole bleiben sichtbar.", "Applies to all folders. 100 % hides surface and outline. App icons stay visible.");
            y += self.slider(u, ("transparenz", 2), y, area, &t("Transparenz", "Transparency"), (5., 100.), (1. - s.folder_opacity()) * 100., "%", false, &hint, |v| {
                change(|s| s.set_folder_transparency(v));
                app().apply_appearance();
            });
        }
        y += self.strength(u, y, area, s);
        let columns = s.columns as f64;
        let hint = t("Breite bei 100 % Windows-Skalierung. Symbole und Kontur wachsen mit. Gilt für alle Ordner.", "Width at 100 % Windows scaling. Icons and outline grow with it. Applies to all folders.");
        y += self.slider(u, ("groesse", 2), y, area, &t("Größe", "Size"), (columns * 76. + 48., columns * 160. + 48.), columns * s.tile_size + 48., "px", false, &hint, move |v| {
            change(|s| s.tile_size = (v - 48.) / columns);
            app().apply_appearance();
        });
        y += 12.;
        let f = self.footprint();
        let (w, h) = (round_away(f.width), round_away(f.height));
        u.label(&tr!("{} × {} px · Vorschau", "{} × {} px · preview", w, h), SMALL, Rect::new(area.x, y, area.width, 36.), Align::Left, l.muted);
        // Kapsel: „Milchglas“ und rechts der runde Maßstabsknopf
        let label = t("Milchglas", "Frosted");
        let width = u.measure(&label, SMALL).width + 26.;
        let r = Rect::new(area.right() - width - 36., y, width + 36., 36.);
        u.c.border(r, 18., 1., &l.control.into(), &l.line.into());
        let hint = match (s.liquid_glass, frosted) {
            (true, _) => t("Liquid ist aktiv und hat Vorrang vor Milchglas. Unter Miniaturen → Glas umstellen.", "Liquid is active and takes precedence over frosted glass. Change it under Miniature → Glass."),
            (_, true) => t("Milchglas ausschalten · normale Farbe und Transparenz wieder verwenden", "Turn frosted glass off · use the normal color and transparency again"),
            _ => t("Milchglas für Ordner einschalten", "Turn on frosted glass for folders"),
        };
        let me = Rc::downgrade(self);
        u.segment(("milchglas", 0), Rect::new(r.x + 1., y + 1., width, 34.), &label, if frosted { APPLY } else { EMPTY }, if frosted { WHITE } else { l.ink }, !s.liquid_glass, &hint, move || {
            change(|s| s.frosted_folders = !s.frosted_folders);
            app().apply_appearance();
            if let Some(me) = me.upgrade() {
                me.refresh_page();
            }
        });
        u.named(("milchglas", 0), &if frosted { t("Milchglas für Ordner ausschalten", "Turn off frosted glass for folders") } else { t("Milchglas für Ordner einschalten", "Turn on frosted glass for folders") });
        let circle = Rect::new(r.right() - 35., y + 1., 34., 34.);
        u.c.fill(circle, 17., &l.hover.into());
        let me = Rc::downgrade(self);
        let hint = t("Zwischen verkleinerter Vorschau und Originalgröße wechseln. 1:1 entspricht der aktuellen Windows-Skalierung.", "Switch between the reduced preview and the original size. 1:1 matches the current Windows scaling.");
        u.segment(SCALE, circle, if self.scale_label.get() { "1:1" } else { "1:3" }, EMPTY, l.ink, true, &hint, move || {
            if let Some(me) = me.upgrade() {
                me.switch_scale();
            }
        });
        y += 36.;
        self.folder_preview(u, Rect::new(area.x, y, area.width, (area.bottom() - y).max(0.)), s, f);
    }
    fn folder_preview(self: &Rc<Self>, u: &Ui, view: Rect, s: &BubbleSettings, f: PixelRect) {
        let k = self.preview_scale();
        let (w, h) = (f.width * k, f.height * k);
        let content = h + 16.;
        let too_wide = (w + 8. - view.width).max(0.);
        self.sideways.set(self.sideways.get().clamp(0., too_wide));
        u.scrolled(FOLDER, view, 0., |top| {
            let x = if too_wide > 0. { view.x + 4. - self.sideways.get() } else { view.x + (view.width - w) / 2. };
            let y = top + ((view.height - content) / 2.).max(0.) + 12.;
            let r = Rect::new(x, y, w, h);
            u.c.layer(r, None, u.running(PREVIEW, "o", 1.), None, || {
                let a = app();
                let g = self.selected.get().and_then(|g| a.group(g));
                let line = if !look().contrast && s.folder_opacity() <= 0. { Paint::NONE } else { look::rim() };
                u.c.border(r, geometry::radius(s.corner_roundness, f.width, f.height) * k, k, &look::folder_glass(s, g.as_ref()), &line);
                // Der Inhalt liegt innerhalb des Randes und wird auf diese Fläche gestreckt.
                let inner = r.inset(k);
                let (sx, sy) = (inner.width / f.width, inner.height / f.height);
                let icon = (s.tile_size * 72. / 116.).min(112.);
                let icons = self.icons.borrow();
                let none = vec![];
                let list = self.selected.get().and_then(|g| icons.get(&g)).unwrap_or(&none);
                // Gezeigt wird die erste Seite, darunter wie im Ordner die Punkte.
                let per_page = pages::size(s);
                for (i, image) in list.iter().take(per_page).enumerate() {
                    let (column, row) = (i as i32 % s.columns, i as i32 / s.columns);
                    let at = |n: i32| 22. + n as f64 * s.tile_size + (s.tile_size - icon) / 2.;
                    if let Some(image) = image {
                        u.c.icon(image, fit(Rect::new(inner.x + at(column) * sx, inner.y + at(row) * sy, icon * sx, icon * sy), image.aspect()), 1.);
                    }
                }
                let radius = geometry::radius(s.corner_roundness, f.width, f.height);
                let tint = if s.frosted() { WHITE } else { Rgba::parse(&s.color(g.as_ref())) };
                let ground = look().surface.mix(tint, s.folder_opacity());
                let bright = 0.299 * ground.r as f64 + 0.587 * ground.g as f64 + 0.114 * ground.b as f64 > 145.;
                u.c.moved(r.x, r.y, || u.c.scaled(k, k, 0., 0., || super::flyout::draw_dots(u.c, f.width, f.height, radius, pages::count(list.len(), per_page), 0., bright)));
            });
            content
        });
        self.bars(u, view, content, w + 8., too_wide);
    }
    /// Leisten der Vorschau, sichtbar nur unter der Maus
    fn bars(self: &Rc<Self>, u: &Ui, view: Rect, content: f64, wide: f64, too_wide: f64) {
        let id: Id = ("leisten", 0);
        let (x, y) = sys::cursor();
        let (cx, cy) = menu::to_client(self.hwnd(), x, y);
        let k = self.kit.scale();
        let inside = u.live() && view.contains(cx / k, cy / k) && self.kit.hovered().is_some();
        let shown = u.toward(id, "o", if inside { 1. } else { 0. }, 180., 350., ease::cubic_out);
        u.hit(("vorschaubereich", 0), view, "", IDC_ARROW, false, |_| false);
        let muted = look().muted.fade(0.45 * shown);
        let s = self.kit.scroll(FOLDER);
        let room = (content - view.height).max(0.);
        if room > 0. {
            let length = (view.height * view.height / content).max(28.);
            let at = view.y + (view.height - length) * s.offset / room;
            u.c.fill(Rect::new(view.right() - 7., at, 4., length), 3., &muted.into());
            let me = Rc::downgrade(self);
            u.hit(("leisten", 1), Rect::new(view.right() - 10., view.y, 10., view.height), "", IDC_ARROW, false, move |e| {
                if let (Event::Down(_, y) | Event::Drag(_, y), Some(me)) = (e, me.upgrade()) {
                    me.kit.scroll_to(FOLDER, (y - view.y - length / 2.) / (view.height - length).max(1.) * room);
                }
                false
            });
        }
        if too_wide > 0. {
            let length = (view.width * view.width / wide).max(28.);
            let at = view.x + (view.width - length) * self.sideways.get() / too_wide;
            u.c.fill(Rect::new(at, view.bottom() - 7., length, 4.), 3., &muted.into());
            let me = Rc::downgrade(self);
            u.hit(("leisten", 2), Rect::new(view.x, view.bottom() - 10., view.width, 10.), "", IDC_ARROW, false, move |e| {
                if let (Event::Down(x, _) | Event::Drag(x, _), Some(me)) = (e, me.upgrade()) {
                    me.sideways.set(((x - view.x - length / 2.) / (view.width - length).max(1.) * too_wide).clamp(0., too_wide));
                    me.kit.invalidate(PAGE);
                }
                false
            });
        }
    }

    fn general(self: &Rc<Self>, u: &Ui, top: f64, area: Rect, s: &BubbleSettings) -> f64 {
        let l = look();
        let head = Font::bold(17.);
        let mut y = top + 6.;
        y += u.text(&t("Allgemein", "General"), head, area.x, y, l.ink) + 4.;
        let (auto, other) = self.startup.get();
        let mut check = |n: usize, text: String, on: bool, hint: &str, set: Box<dyn Fn(bool)>| {
            y += 9.;
            y += u.check(("haken", n), area.x, y, area.width, &text, on, hint, set) + 9.;
        };
        let hint = if other {
            t("Eine andere DesktopBubbles-Ausgabe oder ein anderer Datenordner ist für den Windows-Start eingetragen. Aktiviere diese Option, um stattdessen diese Ausgabe mit ihren aktuellen Gruppen zu starten.", "Another DesktopBubbles copy or another data folder is registered to start with Windows. Turn this on to start this copy with its current groups instead.")
        } else {
            t("Startet diese Ausgabe von DesktopBubbles mit genau ihrem aktuellen Datenordner.", "Starts this copy of DesktopBubbles with exactly its current data folder.")
        };
        let me = Rc::downgrade(self);
        check(0, t("Mit Windows starten", "Start with Windows"), auto, &hint, Box::new(move |on| {
            let a = app();
            let done = startup::set(on, &diagnostics::executable(), a.portable, &a.data);
            if let Some(me) = me.upgrade().filter(|_| done.is_ok()) {
                me.startup.set((on, false));
                me.kit.invalidate(PAGE);
            }
            report(done);
        }));
        fn simple(work: fn(&mut BubbleSettings, bool), then: fn(bool)) -> Box<dyn Fn(bool)> {
            Box::new(move |on| {
                change(|s| work(s, on));
                then(on);
                if let Some(s) = app().settings() {
                    s.kit.invalidate(PAGE);
                }
            })
        }
        check(1, t("Desktop-Originale nach Übernahme entfernen", "Remove desktop originals after adopting them"), s.move_desktop_shortcuts, "", simple(|s, on| s.move_desktop_shortcuts = on, |_| app().request_save()));
        let hint = t("Legt ein Programm-Update eine Desktop-Verknüpfung neu an, obwohl das Programm schon in einer Bubble ist, wandert sie automatisch zurück in die Bubble. Andere Verknüpfungen bleiben unberührt. Wirkt nur, wenn Desktop-Originale entfernt werden.", "If a program update puts a desktop shortcut back although the program is already in a bubble, it moves back into the bubble automatically. Other shortcuts stay untouched. Only works while desktop originals are removed.");
        check(2, t("Von Updates neu angelegte Verknüpfungen einsammeln", "Collect shortcuts recreated by updates"), s.collect_desktop_duplicates, &hint, simple(
            |s, on| s.collect_desktop_duplicates = on,
            |on| {
                app().request_save();
                let duplicates = app().duplicates.borrow().clone();
                if let Some(d) = duplicates.filter(|_| on) {
                    d.scan();
                }
            },
        ));
        check(3, t("Desktop-Zuordnung verwenden", "Attach to the desktop"), s.desktop_integration, "", simple(|s, on| s.desktop_integration = on, |_| app().changed(true)));
        check(4, t("Hintergrund weichzeichnen", "Blur the background"), s.blur, "", simple(|s, on| s.blur = on, |_| run::post(|| app().apply_settings())));

        // Zwei Zeilen mit gleich breiter rechter Spalte: Sekunden und „Farben zurücksetzen“
        let reset = t("Farben zurücksetzen", "Reset colors");
        let right = (u.measure(&reset, SMALL).width + 22.).max(116.);
        let left = area.width - right - 12.;
        y += 4.4;
        let label = t("Bubble automatisch schließen", "Close bubbles automatically");
        let h = (u.layout(&label, SMALL, left - 20., Align::Left, true).height - 1.).max(15.);
        let row = h.max(32.);
        let hint = t("Schließt einen geöffneten Ordner, wenn die Maus so lange nicht auf ihm war. Mit der Maus darauf läuft keine Zeit ab.", "Closes an open folder once the mouse has been off it for that long. While the mouse is on it, no time runs.");
        u.check(("haken", 5), area.x, y + (row - h) / 2., left, &label, s.auto_close_folders, &hint, simple(|s, on| s.auto_close_folders = on, |_| app().apply_auto_close()));
        let x = area.right() - right;
        let steps = Rect::new(x, y + (row - 32.) / 2., right, 32.);
        let (on, seconds) = (s.auto_close_folders, s.auto_close_seconds);
        u.c.layer(steps, None, if on { 1. } else { 0.45 }, None, || {
            let step = |n: usize, x: f64, glyph: char, hint: String, by: i32, enabled: bool| {
                u.icon_button(("sekunde", n), Rect::new(x, steps.y, 32., 32.), glyph, true, enabled, false, &hint, move || {
                    change(|s| s.auto_close_seconds = (s.auto_close_seconds + by).clamp(1, 120));
                    app().apply_auto_close();
                    if let Some(s) = app().settings() {
                        s.kit.invalidate(PAGE);
                    }
                });
            };
            step(0, steps.x, '\u{E738}', t("Eine Sekunde weniger", "One second less"), -1, on && seconds > 1);
            step(1, steps.right() - 32., '\u{E710}', t("Eine Sekunde mehr", "One second more"), 1, on && seconds < 120);
            u.label(&format!("{seconds} s"), Font::ui(13.), steps, Align::Center, l.ink.fade(if on { 1. } else { 0.45 }));
            u.spelled(&tr!("Ordner schließen nach {} Sekunden", "Close folders after {} seconds", seconds));
        });
        y += row + 8.;
        // Seiten: gilt für neue Einträge, vorhandene bleiben immer
        let label = t("Zusätzliche Seiten im Ordner", "Extra pages in the folder");
        let room = tr!("Platz für {} Symbole", "Room for {} icons", pages::limit(s));
        let (title, note) = (u.layout(&label, SMALL, left, Align::Left, true), u.layout(&room, Font::ui(11.), left, Align::Left, true));
        let row = (title.height + note.height).max(32.);
        let top_of = y + (row - title.height - note.height) / 2.;
        u.label(&label, SMALL, Rect::new(area.x, top_of, left, title.height), Align::Left, l.ink);
        u.label(&room, Font::ui(11.), Rect::new(area.x, top_of + title.height, left, note.height), Align::Left, l.muted);
        let steps = Rect::new(x, y + (row - 32.) / 2., right, 32.);
        let (extra, most) = (s.extra_pages.min(pages::most_extra(s)), pages::most_extra(s));
        let step = |n: usize, x: f64, glyph: char, hint: String, to: i32, enabled: bool| {
            u.icon_button((EXTRA, n), Rect::new(x, steps.y, 32., 32.), glyph, true, enabled, false, &hint, move || {
                change(|s| s.extra_pages = to);
                app().request_save();
                if let Some(s) = app().settings() {
                    s.kit.invalidate(PAGE);
                }
            });
        };
        let hint = t("Eine Seite weniger. Symbole, die schon in einer Bubble sind, bleiben alle erhalten.", "One page less. Icons already in a bubble all stay.");
        step(0, steps.x, '\u{E738}', hint, extra - 1, extra > 0);
        step(1, steps.right() - 32., '\u{E710}', t("Eine Seite mehr", "One page more"), extra + 1, extra < most);
        u.label(&extra.to_string(), Font::ui(13.), steps, Align::Center, l.ink);
        u.spelled(&tr!("Zusätzliche Seiten im Ordner: {}", "Extra pages in the folder: {}", extra));
        y += row + 8.;
        let label = t("Bubble-Farben für alle übernehmen", "Use the bubble colors for all");
        let h = (u.layout(&label, SMALL, left - 20., Align::Left, true).height - 1.).max(15.);
        let button = u.measure(&reset, SMALL).height + 16.;
        let row = h.max(button);
        let hint = t("Übernimmt die Farbe der ausgewählten Bubble für alle Miniaturen und Ordner. Danach gilt jede Farbänderung für alle. Die Akzentfarbe bleibt separat.", "Applies the color of the selected bubble to all miniatures and folders. From then on every color change applies to all. The accent color stays separate.");
        let selected = self.selected.get();
        u.check(("haken", 6), area.x, y + (row - h) / 2., left, &label, s.link_bubble_colors, &hint, move |on| {
            model::link_colors(&mut app().state.borrow_mut(), selected, on);
            app().apply_appearance();
        });
        let hint = t("Setzt Akzent- und alle Bubble-Farben zurück. Transparenz, Größe und Rundung bleiben erhalten.", "Resets the accent color and all bubble colors. Transparency, size and rounding stay as they are.");
        u.button(("zuruecksetzen", 0), Rect::new(x, y + (row - button) / 2., right, button), &reset, None, Skin::Reset, true, &hint, || {
            model::reset_colors(&mut app().state.borrow_mut());
            run::post(|| app().apply_settings());
        });
        y += row;
        y += self.slider(u, ("transparenz", 0), y, area, &t("Transparenz", "Transparency"), (5., 80.), (1. - s.app_opacity) * 100., "%", true, "", |v| {
            change(|s| s.app_opacity = 1. - v / 100.);
            app().apply_appearance();
        });
        y += 20.;
        y += u.text(&t("Daten & Werkzeuge", "Data & tools"), head, area.x, y, l.ink) + 10.;
        for (i, (label, hint, act)) in tools().into_iter().enumerate() {
            let r = Rect::new(area.x, y, area.width, u.measure(&label, SMALL).height + 20.);
            u.button(("werkzeug", i), r, &label, Some(15.), Skin::Plain, true, &hint, move || run::post(act));
            y += r.height + 8.;
        }
        y - top
    }
}
/// Wie das Zahlenformat des Originals: halbe Werte weg von null
fn round_away(v: f64) -> f64 {
    v.round()
}
type Tool = (String, String, fn());
fn tools() -> Vec<Tool> {
    vec![
        (t("Sicherung exportieren …", "Export backup …"), t("Speichert Gruppen, Einstellungen und verwaltete Verknüpfungen als .bubbles-Datei. Programme werden nicht mitkopiert.", "Saves groups, settings and managed shortcuts as a .bubbles file. Programs are not copied."), || app().export()),
        (t("Sicherung importieren …", "Import backup …"), t("Lädt eine Sicherung nach Rückfrage. Der bisherige Zustand wird zusätzlich gesichert.", "Loads a backup after asking. The current state is backed up as well."), || app().import()),
        (
            t("Doppelte Verknüpfungen vom öffentlichen Desktop entfernen …", "Remove duplicate shortcuts from the public desktop …"),
            t("Zeigt Verknüpfungen auf dem öffentlichen Desktop, deren Programm schon in einer Bubble ist, und entfernt sie nach Bestätigung. Windows fragt dafür nach Administratorrechten.", "Shows shortcuts on the public desktop whose program is already in a bubble and removes them after confirmation. Windows asks for administrator rights."),
            || app().remove_shared_duplicates(),
        ),
        (
            t("Verknüpfungen auf Desktop zurücklegen", "Put shortcuts back on the desktop"),
            t("Legt gesicherte Desktop-Verknüpfungen zusätzlich auf den Desktop. Die Einträge bleiben in ihren Gruppen. Hilfreich vor dem Entfernen der App.", "Places the saved desktop shortcuts on the desktop again. The entries stay in their groups. Useful before uninstalling the app."),
            || app().restore_all(),
        ),
        (t("Programmordner öffnen", "Open program folder"), t("Öffnet den Ordner mit DesktopBubbles.exe.", "Opens the folder containing DesktopBubbles.exe."), || report(shell::open(crate::core::text::directory(&diagnostics::executable()).unwrap_or(".")))),
        (t("Datenordner öffnen", "Open data folder"), t("Öffnet den tatsächlich verwendeten Speicher für Gruppen, Einstellungen und interne Verknüpfungen: ", "Opens the storage actually used for groups, settings and internal shortcuts: ") + &app().data, || report(shell::open(&app().data))),
        (t("Desktop-Bubbles neu verbinden", "Reconnect desktop bubbles"), t("Baut die Desktop-Fenster neu auf, zum Beispiel nach einem Explorer-Neustart. Inhalte und Positionen bleiben erhalten.", "Rebuilds the desktop windows, for example after an Explorer restart. Contents and positions stay as they are."), || app().reconnect()),
        (t("Diagnosebericht speichern", "Save diagnostic report"), t("Misst diesen Prozess zehn Sekunden lang und speichert einen lokalen Bericht. Es wird nichts hochgeladen.", "Measures this process for ten seconds and saves a local report. Nothing is uploaded."), || diagnostics::measure(10., |r| report(r.map(|_| ())))),
    ]
}
/// Runde Flagge: Deutschland oder Vereinigtes Königreich
fn flag(c: &Canvas, r: Rect, english: bool) {
    let s = r.width;
    let fill = |r: Rect, color: u32| c.fill(r, 0., &Rgba::argb(0xFF000000 | color).into());
    if !english {
        for (i, color) in [0x000000, 0xDD0000, 0xFFCE00].into_iter().enumerate() {
            fill(Rect::new(r.x, r.y + i as f64 * s / 3., s, s / 3. + 0.5), color);
        }
        return;
    }
    fill(r, 0x012169);
    for (a, b) in [((r.x, r.y), (r.right(), r.bottom())), ((r.right(), r.y), (r.x, r.bottom()))] {
        c.line(a, b, s * 0.2, WHITE);
        c.line(a, b, s * 0.07, Rgba::argb(0xFFC8102E));
    }
    let bar = |share: f64, color: u32| {
        let d = s * share;
        fill(Rect::new(r.x, r.y + (s - d) / 2., s, d), color);
        fill(Rect::new(r.x + (s - d) / 2., r.y, d, s), color);
    };
    bar(1. / 3., 0xFFFFFF);
    bar(0.2, 0xC8102E);
}

impl Owner for Settings {
    fn sections(&self) -> u8 {
        TITLE | RAIL | NEW | DIVIDER | PAGE | BAR | GEAR
    }
    fn area(&self, section: u8, w: f64, h: f64) -> Rect {
        match section {
            TITLE => Rect::new(0., 0., w, 45.),
            RAIL => Rect::new(0., 45., 169., h - 73. - 45.),
            NEW => Rect::new(0., h - 73., 169., 73.),
            DIVIDER => Rect::new(169., 45., 15., h - 45.),
            PAGE => Rect::new(184., 45., w - 184., h - 87. - 45.),
            BAR => Rect::new(184., h - 87., w - 53. - 184., 87.),
            _ => Rect::new(w - 53., h - 87., 53., 87.),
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
            RAIL => self.rail(u, h),
            NEW => self.new_button(u, h),
            DIVIDER => self.divider(u, h),
            BAR => self.meter.draw(u, Rect::new(187., h - 77., w - 53. - 6. - 187., 66.)),
            GEAR => self.gear(u, w, h),
            _ => {
                let ghost = self.ghost.borrow();
                let Some(g) = &*ghost else { return self.page(u) };
                let t = now() - g.start;
                let into = ease::cubic_out(((t - PAGE_OUT) / PAGE_IN).clamp(0., 1.));
                let area = self.area(PAGE, w, h);
                if g.body {
                    self.heading(u);
                    u.c.layer(area, None, into, None, || self.body(u));
                } else {
                    u.c.layer(area, None, into, None, || self.page(u));
                }
                if t < PAGE_OUT {
                    u.c.clip(area, || u.c.image(&g.picture, Rect::new(g.at.x, g.at.y, g.picture.width as f64 / self.kit.scale(), g.picture.height as f64 / self.kit.scale()), 1. - ease::cubic_in_out(t / PAGE_OUT)));
                }
                u.moving();
            }
        }
    }
    fn step(self: Rc<Self>) -> bool {
        let t = now();
        let dt = t - self.frame.replace(t);
        let mut more = self.meter.step(dt);
        let mut g = self.glide.get();
        if g.running {
            let p = ((t - g.start) / 0.52).clamp(0., 1.);
            let k = ease::smootherstep(p);
            let at = |a: f64, b: f64| a + (b - a) * k;
            self.move_to(PixelRect::new(at(g.from.x, g.to.x), at(g.from.y, g.to.y), at(g.from.width, g.to.width), at(g.from.height, g.to.height)));
            g.running = p < 1.;
            self.glide.set(g);
            more |= g.running;
        }
        let ghost_over = self.ghost.borrow().as_ref().is_some_and(|g| t - g.start >= PAGE_OUT + PAGE_IN);
        if ghost_over {
            self.ghost.borrow_mut().take();
            self.kit.invalidate(PAGE);
        }
        if self.hand.get().is_some_and(|h| t - h.start >= PAGE_OUT + PAGE_IN) {
            self.hand.set(None);
            self.leaving.borrow_mut().take();
            self.kit.invalidate(PAGE);
        }
        more | self.ghost.borrow().is_some() | self.hand.get().is_some()
    }
    fn scrolled(self: Rc<Self>, id: Id) {
        if id != LIST && id != self.page_id() {
            return;
        }
        let offset = self.kit.scroll(id).offset;
        let before = self.seen.borrow_mut().insert(id, offset);
        let moved = before.is_some_and(|b| b != offset);
        let mut l = self.line.get();
        let other = l.active.is_some_and(|a| a != id && (a == LIST || a == self.page_id()));
        if !moved && other {
            return;
        }
        if other && l.length > 0. && self.kit.tween(THUMB, "o").is_some_and(|t| t.value() > 0.02) {
            (l.morph, l.from) = (Some(now()), (l.top, l.length));
        }
        l.active = Some(id);
        self.line.set(l);
        self.place_thumb();
        if moved {
            self.show_thumb(true);
            self.rest_thumb();
        }
        self.kit.invalidate(DIVIDER);
    }
    fn key(self: Rc<Self>, vk: VIRTUAL_KEY) -> bool {
        match vk {
            VK_ESCAPE if self.panel.borrow().is_some() => self.cancel_colors(),
            VK_ESCAPE => self.close(),
            VK_N if sys::key(VK_CONTROL) => app().create_group(),
            VK_RETURN if self.panel.borrow().is_some() && self.kit.focus().is_none_or(|f| !matches!(f.0, "pipette" | "verwerfen" | "schliessen" | "gruppe" | "zahnrad" | "neu")) => self.apply_colors(),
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
                (m.ptMinTrackSize.x, m.ptMinTrackSize.y) = ((600. * k) as i32, (510. * k) as i32);
                let work = sys::primary().work;
                (m.ptMaxTrackSize.x, m.ptMaxTrackSize.y) = (m.ptMaxTrackSize.x.min(work.width as i32 + 16), m.ptMaxTrackSize.y.min(work.height as i32 + 16));
                return Some(LRESULT(0));
            },
            WM_SIZE => {
                if wp.0 as u32 == SIZE_MINIMIZED {
                    self.kit.release();
                } else {
                    self.kit.invalidate_all();
                    self.kit.paint();
                    self.drift();
                }
                self.meter.refresh();
                return Some(LRESULT(0));
            }
            WM_SHOWWINDOW => {
                let me = self.clone();
                run::post(move || {
                    if !me.closed.get() {
                        me.meter.refresh();
                        me.drift();
                    }
                });
                return None;
            }
            WM_DPICHANGED => unsafe {
                let r = &*(lp.0 as *const RECT);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                self.kit.release();
                self.kit.invalidate_all();
            },
            WM_CLOSE => self.close(),
            WM_SETFOCUS | WM_KILLFOCUS => {
                if message == WM_KILLFOCUS {
                    self.kit.close_list(animate());
                }
                self.kit.invalidate(PAGE);
                return None;
            }
            WM_ENTERSIZEMOVE => {
                let mut g = self.glide.get();
                g.running = false;
                self.glide.set(g);
                return None;
            }
            _ => return self.kit.message(h, message, wp, lp),
        }
        Some(LRESULT(0))
    }
    fn source(self: Rc<Self>, _: HWND) -> Option<Rc<dyn Source>> {
        self.kit.source()
    }
}
struct Zone(Weak<Settings>);
impl Zone {
    fn group(&self, x: i32, y: i32) -> Option<Guid> {
        let s = self.0.upgrade()?;
        let k = s.kit.scale();
        let (x, y) = menu::to_client(s.hwnd(), x, y);
        let list = s.kit.scroll(LIST);
        if !list.view.contains(x / k, y / k) {
            return None;
        }
        let at = y / k - list.view.y + list.offset;
        let i = (at / ROW) as usize;
        (at - i as f64 * ROW <= 76.).then(|| app().state.borrow().groups.get(i).map(|g| g.id))?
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
