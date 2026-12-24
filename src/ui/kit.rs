//! Bedienelemente der eigenen Fenster. Jedes Zeichnen legt alles neu aus dem Zustand aus; dabei merkt sich
//! das Fenster, was wo liegt. Neu gezeichnet wird nur bei Eingaben und solange sich etwas bewegt.
use super::look::{Tween, look, now};
use super::menu::tip;
use crate::core::spring::ease;
use crate::win::gfx::{Align, CLEAR, Canvas, Font, Paint, Rect, Rgba, Shape, Surface, Text, WHITE};
use crate::win::access::{self, Deed, Part, Role, Source};
use crate::win::{run, sys};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

pub use crate::win::access::Id;
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Click,
    Double,
    Down(f64, f64),
    Drag(f64, f64),
    Up,
    Right,
    Key(VIRTUAL_KEY),
    Char(char),
    /// Regler unmittelbar auf einen Wert stellen
    Set(f64),
    /// Textfeld neu füllen; der Text liegt in `Kit::filling`.
    Filled,
}
type Act = Rc<dyn Fn(Event) -> bool>;
struct Hit {
    section: u8,
    id: Id,
    r: Rect,
    clip: Rect,
    tip: String,
    cursor: PCWSTR,
    focus: bool,
    /// Liegt über allem anderen (offene Liste)
    top: bool,
    scroll: Option<Id>,
    /// Was es für Bildschirmleser ist
    role: Role,
    name: String,
    enabled: bool,
    /// Steht nur für Bildschirmleser da, die Maus trifft es nicht.
    ghost: bool,
    /// Platz in der Reihenfolge der Tabulatortaste, falls die Zeichenfolge eine andere ist
    rank: u8,
    act: Act,
}
#[derive(Clone, Copy, Default, Debug)]
pub struct Scroll {
    pub offset: f64,
    target: f64,
    gliding: bool,
    pub content: f64,
    pub view: Rect,
    section: u8,
}
impl Scroll {
    pub fn room(&self) -> f64 {
        (self.content - self.view.height).max(0.)
    }
}
#[derive(Clone)]
struct Smooth {
    target: f64,
    value: f64,
    dragging: bool,
    min: f64,
    max: f64,
    step: f64,
    section: u8,
    changed: Rc<dyn Fn(f64)>,
}
#[derive(Clone, Copy)]
struct Open {
    id: Id,
    at: Tween,
    chosen: usize,
    closing: bool,
}
/// Das Fenster, dem die Bedienelemente gehören
pub trait Owner {
    /// Alle Abschnitte als Bits
    fn sections(&self) -> u8;
    fn area(&self, section: u8, w: f64, h: f64) -> Rect;
    fn background(&self, c: &Canvas, w: f64, h: f64);
    fn draw(self: Rc<Self>, u: &Ui, section: u8, w: f64, h: f64);
    /// Eigene Bewegungen je Bild; liefert, ob es weitergeht.
    fn step(self: Rc<Self>) -> bool {
        false
    }
    /// Taste, die kein Bedienelement genommen hat
    fn key(self: Rc<Self>, _: VIRTUAL_KEY) -> bool {
        false
    }
    fn scrolled(self: Rc<Self>, _: Id) {}
}
#[derive(PartialEq, Eq, Hash)]
struct TextKey(String, &'static str, u64, i32, u64, u8, bool);
type Glyph = Rc<(Shape, f64, f64)>;
#[derive(Default)]
pub struct Kit {
    pub window: Cell<HWND>,
    owner: RefCell<Option<Weak<dyn Owner>>>,
    surface: RefCell<Option<Surface>>,
    hits: RefCell<Vec<Hit>>,
    fresh: RefCell<Vec<Hit>>,
    hover: Cell<Option<Id>>,
    pressed: Cell<Option<Id>>,
    focus: Cell<Option<Id>>,
    tweens: RefCell<HashMap<(Id, &'static str), Tween>>,
    scrolls: RefCell<HashMap<Id, Scroll>>,
    smooth: RefCell<HashMap<Id, Smooth>>,
    open: Cell<Option<Open>>,
    dirty: Cell<u8>,
    moving: Cell<u8>,
    section: Cell<u8>,
    looping: Cell<bool>,
    painting: Cell<bool>,
    last: Cell<f64>,
    blink: Cell<u64>,
    texts: RefCell<HashMap<TextKey, Text>>,
    glyphs: RefCell<HashMap<(char, u64), Glyph>>,
    filling: RefCell<String>,
    asked: Cell<bool>,
    pub closed: Cell<bool>,
}
impl Kit {
    pub fn attach(&self, h: HWND, owner: &Rc<impl Owner + 'static>) {
        self.window.set(h);
        let weak: Weak<dyn Owner> = Rc::downgrade(&(owner.clone() as Rc<dyn Owner>));
        *self.owner.borrow_mut() = Some(weak);
    }
    fn owner(&self) -> Option<Rc<dyn Owner>> {
        self.owner.borrow().as_ref()?.upgrade()
    }
    pub fn scale(&self) -> f64 {
        sys::scale(self.window.get())
    }
    /// Innenmaß in geräteunabhängigen Einheiten
    pub fn size(&self) -> (f64, f64) {
        let mut r = Default::default();
        unsafe {
            let _ = GetClientRect(self.window.get(), &mut r);
        }
        let k = self.scale();
        (r.right as f64 / k, r.bottom as f64 / k)
    }
    pub fn visible(&self) -> bool {
        let h = self.window.get();
        !self.closed.get() && unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() }
    }

    // ---- Neu zeichnen
    pub fn invalidate(self: &Rc<Self>, sections: u8) {
        self.dirty.set(self.dirty.get() | sections);
        if !self.looping.get() && !self.painting.get() {
            unsafe {
                let _ = InvalidateRect(Some(self.window.get()), None, false);
            }
        }
    }
    pub fn invalidate_all(self: &Rc<Self>) {
        self.invalidate(0xFF);
    }
    /// Hält die Bildfolge am Laufen, solange etwas in Bewegung ist.
    pub fn wake(self: &Rc<Self>) {
        if self.looping.get() || self.closed.get() {
            return;
        }
        self.looping.set(true);
        self.last.set(now());
        let me = self.clone();
        run::animate(move || {
            let more = me.frame();
            me.looping.set(more);
            more
        });
    }
    fn frame(self: &Rc<Self>) -> bool {
        let Some(owner) = self.owner().filter(|_| !self.closed.get()) else { return false };
        let t = now();
        let dt = (t - self.last.replace(t)).clamp(0., 0.05);
        let mut more = self.glide(dt, &owner) | self.follow(dt);
        more |= owner.step();
        if self.closed.get() {
            return false;
        }
        self.dirty.set(self.dirty.get() | self.moving.get());
        self.paint();
        more | (self.moving.get() != 0)
    }
    pub fn paint(self: &Rc<Self>) {
        if self.painting.get() || !self.visible() {
            if !self.visible() {
                self.moving.set(0);
            }
            return;
        }
        let Some(owner) = self.owner() else { return };
        self.painting.set(true);
        let k = self.scale();
        let (w, h) = self.size();
        let (pw, ph) = ((w * k).round() as i32, (h * k).round() as i32);
        let mut surface = self.surface.borrow_mut().take();
        if surface.as_ref().is_none_or(|s| s.width != pw.max(1) || s.height != ph.max(1)) {
            surface = Some(Surface::new(pw, ph));
            self.dirty.set(0xFF);
        }
        let s = surface.unwrap();
        let dirty = self.dirty.replace(0) & owner.sections();
        self.moving.set(self.moving.get() & !dirty);
        let sections: Vec<(u8, Rect)> = (0..8).map(|b| 1u8 << b).filter(|b| dirty & b != 0).map(|b| (b, owner.area(b, w, h))).collect();
        let snap = |v: f64| (v * k).round();
        let bounds: Vec<Rect> = sections
            .iter()
            .map(|(_, r)| {
                let (x, y) = (snap(r.x), snap(r.y));
                Rect::new(x, y, snap(r.right()) - x, snap(r.bottom()) - y)
            })
            .collect();
        s.draw(k, false, |c| {
            for ((bit, _), px) in sections.iter().zip(&bounds) {
                self.section.set(*bit);
                let clip = Rect::new(px.x / k, px.y / k, px.width / k, px.height / k);
                c.clip(clip, || {
                    c.clear();
                    owner.background(c, w, h);
                    let u = Ui { c, k: self, clip: Cell::new(clip), live: true, top: Cell::new(false), rank: Cell::new(0), scroll: Cell::new(None) };
                    owner.clone().draw(&u, *bit, w, h);
                });
            }
        });
        unsafe {
            let dc = GetDC(Some(self.window.get()));
            for r in &bounds {
                let _ = BitBlt(dc, r.x as i32, r.y as i32, r.width as i32, r.height as i32, Some(s.dc), r.x as i32, r.y as i32, SRCCOPY);
            }
            ReleaseDC(Some(self.window.get()), dc);
        }
        *self.surface.borrow_mut() = Some(s);
        let fresh = std::mem::take(&mut *self.fresh.borrow_mut());
        {
            let mut hits = self.hits.borrow_mut();
            hits.retain(|h| dirty & h.section == 0);
            hits.extend(fresh);
            // Feste Reihenfolge für die Tabulatortaste, gleich welcher Abschnitt zuletzt neu gezeichnet wurde
            hits.sort_by_key(|h| (h.section, h.rank));
        }
        self.painting.set(false);
        self.track();
        if self.moving.get() != 0 {
            self.wake();
        }
        if self.dirty.get() != 0 {
            self.invalidate(0);
        }
        access::notice(self.clone());
    }
    /// Zeichnet einen Teil ohne Bedienung auf eine eigene Fläche, für weiche Seitenwechsel.
    pub fn picture(self: &Rc<Self>, r: Rect, body: impl FnOnce(&Ui)) -> crate::win::gfx::Pixels {
        let k = self.scale();
        let s = Surface::new((r.width * k).ceil() as i32, (r.height * k).ceil() as i32);
        let (section, moving) = (self.section.replace(0), self.moving.get());
        s.draw(k, true, |c| c.moved(-r.x, -r.y, || body(&Ui { c, k: self, clip: Cell::new(r), live: false, top: Cell::new(false), rank: Cell::new(0), scroll: Cell::new(None) })));
        self.section.set(section);
        self.moving.set(moving);
        s.pixels()
    }
    /// Gibt die Fläche frei, etwa solange das Fenster verkleinert ist.
    pub fn release(&self) {
        self.surface.borrow_mut().take();
        self.texts.borrow_mut().clear();
    }
    pub fn pixels(&self) -> Option<crate::win::gfx::Pixels> {
        self.surface.borrow().as_ref().map(Surface::pixels)
    }

    // ---- Verläufe
    pub fn play(self: &Rc<Self>, id: Id, slot: &'static str, t: Tween) {
        self.tweens.borrow_mut().insert((id, slot), t);
        self.wake();
    }
    pub fn tween(&self, id: Id, slot: &'static str) -> Option<Tween> {
        self.tweens.borrow().get(&(id, slot)).copied()
    }
    pub fn forget(&self, id: Id, slot: &'static str) {
        self.tweens.borrow_mut().remove(&(id, slot));
    }

    // ---- Rollen
    pub fn scroll(&self, id: Id) -> Scroll {
        self.scrolls.borrow().get(&id).copied().unwrap_or_default()
    }
    pub fn scroll_to(self: &Rc<Self>, id: Id, offset: f64) {
        let section = {
            let mut all = self.scrolls.borrow_mut();
            let Some(s) = all.get_mut(&id) else { return };
            s.offset = offset.clamp(0., s.room());
            s.gliding = false;
            s.section
        };
        if let Some(o) = self.owner() {
            o.scrolled(id);
        }
        self.invalidate(section);
    }
    pub fn reset_scroll(&self, id: Id) {
        self.scrolls.borrow_mut().remove(&id);
    }
    fn glide(self: &Rc<Self>, dt: f64, owner: &Rc<dyn Owner>) -> bool {
        let mut moved = vec![];
        let mut more = false;
        for (id, s) in self.scrolls.borrow_mut().iter_mut().filter(|(_, s)| s.gliding) {
            s.target = s.target.clamp(0., s.room());
            let next = s.offset + (s.target - s.offset) * (1. - (-dt / 0.09).exp());
            s.gliding = (s.target - next).abs() >= 0.5;
            s.offset = if s.gliding { next } else { s.target };
            more |= s.gliding;
            self.dirty.set(self.dirty.get() | s.section);
            moved.push(*id);
        }
        for id in moved {
            owner.clone().scrolled(id);
        }
        more
    }
    fn wheel(self: &Rc<Self>, delta: f64, x: f64, y: f64) {
        let found = {
            let mut all = self.scrolls.borrow_mut();
            let live = |s: &Scroll| s.view.contains(x, y) && s.room() > 0.;
            all.iter_mut().filter(|(_, s)| live(s)).min_by(|a, b| a.1.view.height.total_cmp(&b.1.view.height)).map(|(_, s)| {
                if !s.gliding {
                    s.target = s.offset;
                }
                s.target = (s.target - delta * 0.6).clamp(0., s.room());
                s.gliding = true;
            })
        };
        if found.is_some() {
            self.wake();
        }
    }

    // ---- Regler
    fn follow(self: &Rc<Self>, dt: f64) -> bool {
        let all: Vec<Id> = self.smooth.borrow().keys().copied().collect();
        for id in all {
            let Some(mut s) = self.smooth.borrow().get(&id).cloned() else { continue };
            let next = s.value + (s.target - s.value) * (1. - (-dt / 0.075).exp());
            let end = !s.dragging && (s.target - next).abs() < (s.max - s.min) * 0.0002;
            s.value = if end { ((s.target / s.step).round_ties_even() * s.step).clamp(s.min, s.max) } else { next };
            self.dirty.set(self.dirty.get() | s.section);
            if end {
                self.smooth.borrow_mut().remove(&id);
            } else if let Some(x) = self.smooth.borrow_mut().get_mut(&id) {
                x.value = s.value;
            }
            (s.changed)(s.value);
        }
        !self.smooth.borrow().is_empty()
    }
    pub fn drop_sliders(&self) {
        self.smooth.borrow_mut().clear();
    }
    pub fn holding(&self, id: Id) -> bool {
        self.smooth.borrow().get(&id).is_some_and(|s| s.dragging)
    }

    // ---- Auswahllisten
    pub fn list_open(&self) -> bool {
        self.open.get().is_some_and(|o| !o.closing)
    }
    pub fn close_list(self: &Rc<Self>, animate: bool) {
        if let Some(o) = self.open.get().filter(|o| !o.closing) {
            let from = o.at.value();
            self.open.set(animate.then(|| Open { closing: true, at: Tween::new(from, 0., 280., ease::cubic_in_out), ..o }));
            self.invalidate(0xFF);
            self.wake();
        }
    }

    // ---- Eingaben
    pub fn focus(&self) -> Option<Id> {
        self.focus.get()
    }
    pub fn set_focus(self: &Rc<Self>, id: Option<Id>) {
        if self.focus.replace(id) != id {
            self.invalidate_all();
        }
    }
    pub fn hovered(&self) -> Option<Id> {
        self.hover.get()
    }
    pub fn press(self: &Rc<Self>, id: Id) -> bool {
        self.send(id, Event::Click)
    }
    pub fn send(self: &Rc<Self>, id: Id, e: Event) -> bool {
        let act = self.hits.borrow().iter().rev().find(|h| h.id == id).map(|h| h.act.clone());
        act.is_some_and(|a| a(e))
    }
    /// Lage eines Bedienelements
    pub fn place(&self, id: Id) -> Option<Rect> {
        self.hits.borrow().iter().rev().find(|h| h.id == id).map(|h| h.r)
    }
    fn point(&self, lp: LPARAM) -> (f64, f64) {
        let (x, y) = sys::signed_point(lp);
        let k = self.scale();
        (x / k, y / k)
    }
    fn at(&self, x: f64, y: f64) -> Option<(Id, PCWSTR, String)> {
        let hits = self.hits.borrow();
        let inside = |h: &&Hit| !h.ghost && h.r.contains(x, y) && h.clip.contains(x, y);
        let hit = hits.iter().rev().filter(|h| h.top).find(inside).or_else(|| hits.iter().rev().find(inside))?;
        Some((hit.id, hit.cursor, hit.tip.clone()))
    }
    /// Was liegt unter dem Zeiger? Auch nach dem Zeichnen, denn der Inhalt kann sich bewegt haben.
    fn track(self: &Rc<Self>) {
        let h = self.window.get();
        let (x, y) = sys::cursor();
        let own = unsafe { WindowFromPoint(windows::Win32::Foundation::POINT { x, y }) == h };
        let (cx, cy) = super::menu::to_client(h, x, y);
        let k = self.scale();
        let hit = if own || self.pressed.get().is_some() { self.at(cx / k, cy / k) } else { None };
        let id = hit.as_ref().map(|h| h.0);
        if self.hover.replace(id) != id {
            self.invalidate(0xFF);
        }
        if own && self.pressed.get().is_none() {
            tip::track(hit.as_ref().map_or("", |h| &h.2));
        }
    }
    fn tab(self: &Rc<Self>, back: bool) {
        let stops: Vec<(Id, Rect)> = self.hits.borrow().iter().filter(|h| h.focus).map(|h| (h.id, h.r)).collect();
        if stops.is_empty() {
            return;
        }
        let n = stops.len();
        let at = stops.iter().position(|s| Some(s.0) == self.focus.get());
        let next = match (at, back) {
            (None, false) => 0,
            (None, true) => n - 1,
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
        };
        self.set_focus(Some(stops[next].0));
        self.reveal(stops[next].0);
    }
    /// Rollt ein Bedienelement in seinen sichtbaren Bereich.
    fn reveal(self: &Rc<Self>, id: Id) {
        let found = self.hits.borrow().iter().find(|h| h.id == id).map(|h| (h.r, h.scroll));
        if let Some((r, Some(area))) = found {
            let s = self.scroll(area);
            let by = if r.y < s.view.y { r.y - s.view.y } else { (r.bottom() - s.view.bottom()).max(0.) };
            if by != 0. {
                self.scroll_to(area, s.offset + by);
            }
        }
    }
    /// Für `Window::source`. Beschriftungen merkt sich das Fenster erst ab der ersten Frage.
    pub fn source(self: &Rc<Self>) -> Option<Rc<dyn Source>> {
        if !self.asked.replace(true) {
            self.dirty.set(0xFF);
            self.paint();
        }
        Some(self.clone())
    }
    pub fn message(self: &Rc<Self>, h: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        match message {
            WM_PAINT => {
                unsafe {
                    let mut p = PAINTSTRUCT::default();
                    BeginPaint(h, &mut p);
                    let _ = EndPaint(h, &p);
                }
                if self.dirty.get() == 0 {
                    // Windows will den Inhalt zurück: aus der vorhandenen Fläche
                    if let Some(s) = &*self.surface.borrow() {
                        unsafe {
                            let dc = GetDC(Some(h));
                            let _ = BitBlt(dc, 0, 0, s.width, s.height, Some(s.dc), 0, 0, SRCCOPY);
                            ReleaseDC(Some(h), dc);
                        }
                        return Some(LRESULT(0));
                    }
                    self.dirty.set(0xFF);
                }
                self.paint();
            }
            WM_ERASEBKGND => return Some(LRESULT(1)),
            WM_SETCURSOR if lp.0 & 0xFFFF == HTCLIENT as isize => unsafe {
                let (x, y) = sys::cursor();
                let (cx, cy) = super::menu::to_client(h, x, y);
                let k = self.scale();
                let cursor = self.at(cx / k, cy / k).map_or(IDC_ARROW, |h| h.1);
                SetCursor(LoadCursorW(None, cursor).ok());
                return Some(LRESULT(1));
            },
            WM_MOUSEMOVE => {
                let (x, y) = self.point(lp);
                self.track();
                super::bubble::track_leave(h);
                if let Some(id) = self.pressed.get() {
                    self.send(id, Event::Drag(x, y));
                }
            }
            WM_MOUSELEAVE => {
                tip::hide();
                if self.pressed.get().is_none() && self.hover.replace(None).is_some() {
                    self.invalidate(0xFF);
                }
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                tip::hide();
                let (x, y) = self.point(lp);
                self.track();
                let id = self.at(x, y).map(|h| h.0);
                self.pressed.set(id);
                if let Some(id) = id {
                    unsafe {
                        SetCapture(h);
                    }
                    let focus = self.hits.borrow().iter().any(|h| h.id == id && h.focus);
                    if focus {
                        self.set_focus(Some(id));
                    }
                    self.send(id, Event::Down(x, y));
                    if message == WM_LBUTTONDBLCLK {
                        self.send(id, Event::Double);
                    }
                    self.invalidate(0xFF);
                }
            }
            WM_LBUTTONUP => {
                let id = self.pressed.take();
                unsafe {
                    let _ = ReleaseCapture();
                }
                if let Some(id) = id {
                    self.invalidate(0xFF);
                    self.send(id, Event::Up);
                    let (x, y) = self.point(lp);
                    if self.at(x, y).is_some_and(|h| h.0 == id) {
                        self.send(id, Event::Click);
                    }
                    if !self.closed.get() {
                        self.track();
                    }
                }
            }
            WM_CAPTURECHANGED => {
                if let Some(id) = self.pressed.take() {
                    self.send(id, Event::Up);
                    self.invalidate(0xFF);
                }
            }
            WM_RBUTTONUP => {
                let (x, y) = self.point(lp);
                if let Some((id, ..)) = self.at(x, y) {
                    self.send(id, Event::Right);
                }
            }
            WM_MOUSEWHEEL => {
                let (x, y) = sys::signed_point(lp);
                let (cx, cy) = super::menu::to_client(h, x as i32, y as i32);
                let k = self.scale();
                let delta = (wp.0 >> 16) as u16 as i16 as f64;
                self.wheel(delta, cx / k, cy / k);
            }
            WM_KEYDOWN => {
                let vk = VIRTUAL_KEY(wp.0 as u16);
                if vk == VK_TAB && !sys::key(VK_CONTROL) {
                    self.tab(sys::key(VK_SHIFT));
                    return Some(LRESULT(0));
                }
                let taken = self.focus.get().is_some_and(|id| self.send(id, Event::Key(vk)));
                if taken {
                    return Some(LRESULT(0));
                }
                if self.owner().is_some_and(|o| o.key(vk)) {
                    return Some(LRESULT(0));
                }
                if matches!(vk, VK_RETURN | VK_SPACE) && lp.0 & (1 << 30) == 0 {
                    self.focus.get().map(|id| self.send(id, Event::Click));
                }
            }
            WM_CHAR => {
                if let (Some(id), Some(c)) = (self.focus.get(), char::from_u32(wp.0 as u32)) {
                    self.send(id, Event::Char(c));
                }
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }
}

impl Kit {
    /// Eintrag einer offenen Auswahlliste: zu welchem Feld gehört er?
    fn parent(hit: &Hit, all: &[Hit]) -> Option<Id> {
        matches!(hit.role, Role::Item(_)).then(|| all.iter().find(|h| matches!(h.role, Role::List | Role::Combo { .. }) && (h.role == Role::List || h.id.0 == hit.id.0 && h.id.1 == (hit.id.1.max(1000) - 1000) / 100)).map(|h| h.id)).flatten()
    }
}
impl Source for Kit {
    fn window(&self) -> HWND {
        self.window.get()
    }
    fn parts(&self) -> Vec<Part> {
        let Ok(hits) = self.hits.try_borrow() else { return vec![] };
        let (k, h) = (self.scale(), self.window.get());
        let (ox, oy) = super::menu::to_client(h, 0, 0);
        let within = |t: &Hit| {
            let (x, y) = t.r.center();
            hits.iter().any(|h| h.section == t.section && matches!(h.role, Role::Button | Role::Check(_) | Role::Combo { .. } | Role::Item(_) | Role::Edit(_)) && h.r.contains(x, y))
        };
        hits.iter()
            .filter(|h| h.role != Role::None && !(h.role == Role::Text && within(h)))
            .map(|h| {
                let seen = h.r.intersect(h.clip);
                // Eine Liste nimmt den ganzen Rollbereich ein.
                let r = if h.role == Role::List { self.scroll(h.id).view } else { h.r };
                Part {
                    id: h.id,
                    parent: Self::parent(h, &hits),
                    role: h.role.clone(),
                    name: h.name.clone(),
                    help: h.tip.clone(),
                    r: Rect::new(r.x * k - ox, r.y * k - oy, r.width * k, r.height * k),
                    hidden: h.role != Role::List && (seen.width <= 0. || seen.height <= 0.),
                    enabled: h.enabled,
                    focus: h.focus,
                }
            })
            .collect()
    }
    fn focused(&self) -> Option<Id> {
        let id = self.focus.get()?;
        let hits = self.hits.try_borrow().ok()?;
        let own = hits.iter().find(|h| h.id == id && h.role != Role::None)?;
        let lists = matches!(own.role, Role::List | Role::Combo { open: true, .. });
        // In einer Liste steht der Zeiger auf dem gewählten Eintrag.
        let item = lists.then(|| hits.iter().find(|h| h.role == Role::Item(true) && Self::parent(h, &hits) == Some(id)).map(|h| h.id)).flatten();
        Some(item.unwrap_or(id))
    }
    fn aim(self: Rc<Self>, id: Id) {
        self.set_focus(Some(id));
        self.reveal(id);
    }
    fn perform(self: Rc<Self>, id: Id, deed: Deed) {
        let Some((role, at)) = self.hits.borrow().iter().find(|h| h.id == id).map(|h| (h.role.clone(), h.r.center())) else { return };
        match (deed, role) {
            (Deed::Set(v), _) => {
                self.send(id, Event::Set(v));
                self.paint();
            }
            (Deed::Fill(text), _) => {
                *self.filling.borrow_mut() = text;
                self.send(id, Event::Filled);
                self.paint();
            }
            (Deed::Expand(want), Role::Combo { open, .. }) => {
                if open != want {
                    self.send(id, Event::Key(VK_F4));
                    self.paint();
                }
            }
            (Deed::Press, role) => run::post(move || {
                if matches!(role, Role::Item(_)) {
                    self.send(id, Event::Down(at.0, at.1));
                }
                self.send(id, Event::Click);
                self.invalidate_all();
            }),
            _ => {}
        }
    }
}

/// Zeichenfläche eines Abschnitts samt Bedienung
pub struct Ui<'a> {
    pub c: &'a Canvas<'a>,
    pub k: &'a Rc<Kit>,
    clip: Cell<Rect>,
    live: bool,
    top: Cell<bool>,
    rank: Cell<u8>,
    scroll: Cell<Option<Id>>,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Skin {
    Plain,
    Reset,
}
impl Ui<'_> {
    pub fn live(&self) -> bool {
        self.live
    }
    pub fn hit(&self, id: Id, r: Rect, hint: &str, cursor: PCWSTR, focus: bool, act: impl Fn(Event) -> bool + 'static) {
        if self.live {
            self.k.fresh.borrow_mut().push(Hit { section: self.k.section.get(), id, r, clip: self.clip.get(), tip: hint.into(), cursor, focus, top: self.top.get(), scroll: self.scroll.get(), role: Role::None, name: String::new(), enabled: true, ghost: false, rank: self.rank.get(), act: Rc::new(act) });
        }
    }
    /// Art und Name des eben angelegten Bedienelements für Bildschirmleser
    pub fn means(&self, id: Id, role: Role, name: &str) {
        if self.live && let Some(h) = self.k.fresh.borrow_mut().last_mut().filter(|h| h.id == id) {
            (h.role, h.name) = (role, name.into());
        }
    }
    /// Eigener Name, wenn er vom Sichtbaren abweicht
    pub fn named(&self, id: Id, name: &str) {
        if self.live && let Some(h) = self.k.fresh.borrow_mut().iter_mut().rev().find(|h| h.id == id && h.role != Role::None) {
            h.name = name.into();
        }
    }
    fn ghost(&self, id: Id, r: Rect, hint: &str, role: Role, name: &str) {
        if self.live && access::heard() {
            self.hit(id, r, hint, IDC_ARROW, false, |_| false);
            self.means(id, role, name);
            if let Some(h) = self.k.fresh.borrow_mut().last_mut() {
                (h.ghost, h.enabled) = (true, h.role == Role::Text);
            }
        }
    }
    /// Beschriftung für Bildschirmleser; Symbolzeichen zählen nicht.
    pub fn reads(&self, text: &str, r: Rect) {
        if self.live && access::heard() && text.chars().any(|c| !c.is_whitespace() && !('\u{E000}'..='\u{F8FF}').contains(&c)) {
            let n = self.k.fresh.borrow().len();
            self.ghost(("text", self.k.section.get() as usize * 1000 + n), r, "", Role::Text, text);
        }
    }
    /// Ausführlicher Wortlaut für die zuletzt gezeichnete Beschriftung
    pub fn spelled(&self, text: &str) {
        if self.live && let Some(h) = self.k.fresh.borrow_mut().last_mut().filter(|h| h.role == Role::Text) {
            h.name = text.into();
        }
    }
    /// Reiht alles aus `body` in der Reihenfolge der Tabulatortaste an dieser Stelle des Abschnitts ein.
    pub fn ranked(&self, rank: u8, body: impl FnOnce()) {
        let old = self.rank.replace(rank);
        body();
        self.rank.set(old);
    }
    /// Einfacher Knopf ohne eigenes Aussehen
    pub fn click(&self, id: Id, r: Rect, hint: &str, act: impl Fn() + 'static) {
        self.hit(id, r, hint, IDC_HAND, true, move |e| {
            if e == Event::Click {
                act();
            }
            e == Event::Click
        });
        self.means(id, Role::Button, hint);
    }
    pub fn over(&self, id: Id) -> bool {
        self.live && self.k.hover.get() == Some(id)
    }
    pub fn held(&self, id: Id) -> bool {
        self.over(id) && self.k.pressed.get() == Some(id)
    }
    /// Wert, der seinem Ziel weich folgt; beim ersten Mal steht er gleich dort.
    pub fn toward(&self, id: Id, slot: &'static str, to: f64, up_ms: f64, down_ms: f64, curve: fn(f64) -> f64) -> f64 {
        let mut all = self.k.tweens.borrow_mut();
        let t = all.entry((id, slot)).or_insert_with(|| Tween::still(to));
        let ms = if to > t.to { up_ms } else { down_ms };
        t.aim(to, ms, curve);
        if !t.done() {
            self.moving();
        }
        t.value()
    }
    /// Laufender Verlauf oder der Ruhewert
    pub fn running(&self, id: Id, slot: &'static str, rest: f64) -> f64 {
        match self.k.tween(id, slot) {
            Some(t) if !t.done() => {
                self.moving();
                t.value()
            }
            Some(t) => t.value(),
            None => rest,
        }
    }
    pub fn moving(&self) {
        self.k.moving.set(self.k.moving.get() | self.k.section.get());
    }
    pub fn swell(&self, id: Id, on: bool, factor: f64) -> f64 {
        self.toward(id, "swell", if on { factor } else { 1. }, 180., 260., ease::cubic_out)
    }
    pub fn layout(&self, text: &str, font: Font, width: f64, align: Align, wrap: bool) -> Text {
        let key = TextKey(text.into(), font.family, font.size.to_bits(), font.weight, width.to_bits(), align as u8, wrap);
        let mut all = self.k.texts.borrow_mut();
        if all.len() > 400 {
            all.clear();
        }
        all.entry(key).or_insert_with(|| Text::build(text, font, width, align, wrap, false)).clone()
    }
    pub fn measure(&self, text: &str, font: Font) -> Text {
        self.layout(text, font, 1e6, Align::Left, false)
    }
    /// Text ab der oberen linken Ecke; liefert seine Höhe.
    pub fn text(&self, text: &str, font: Font, x: f64, y: f64, color: Rgba) -> f64 {
        let t = self.measure(text, font);
        self.c.text(&t, x, y, color);
        self.reads(text, Rect::new(x, y, t.width, t.height));
        t.height
    }
    /// Einzeilig, senkrecht mittig
    pub fn label(&self, text: &str, font: Font, r: Rect, align: Align, color: Rgba) {
        let t = self.measure(text, font);
        let x = match align {
            Align::Left => r.x,
            Align::Center => r.x + (r.width - t.width) / 2.,
            Align::Right => r.right() - t.width,
        };
        let y = r.y + (r.height - t.height) / 2.;
        self.c.text(&t, x, y, color);
        self.reads(text, Rect::new(x, y, t.width, t.height));
    }
    pub fn glyph(&self, glyph: char, size: f64) -> Glyph {
        self.k.glyphs.borrow_mut().entry((glyph, size.to_bits())).or_insert_with(|| Rc::new(Shape::glyph(glyph, size))).clone()
    }
    /// Symbol als Form um einen Mittelpunkt
    pub fn shape(&self, glyph: char, size: f64, center: (f64, f64), swell: f64, turn: f64, color: Rgba, bold: f64) {
        let g = self.glyph(glyph, size);
        self.c.scaled(swell, swell, center.0, center.1, || {
            self.c.turned(turn, center.0, center.1, || {
                self.c.moved(center.0 - g.1 / 2., center.1 - g.2 / 2., || {
                    self.c.fill_shape(&g.0, &color.into(), Rect::default());
                    if bold > 0. {
                        self.c.stroke_shape(&g.0, bold, color);
                    }
                })
            })
        });
    }
    pub fn clipped(&self, r: Rect, body: impl FnOnce()) {
        let old = self.clip.replace(self.clip.get().intersect(r));
        self.c.clip(r, body);
        self.clip.set(old);
    }
    /// Rollbereich mit weich auslaufenden Rändern. `body` zeichnet ab der übergebenen Höhe und liefert die Inhaltshöhe.
    pub fn scrolled(&self, id: Id, view: Rect, fade: f64, body: impl FnOnce(f64) -> f64) {
        let old = self.k.scroll(id);
        let room = (old.content - view.height).max(0.);
        let offset = if old.content > 0. { old.offset.clamp(0., room) } else { old.offset };
        let mut height = 0.;
        let soft = |distance: f64| Rgba { a: (255. * (1. - ease::smoothstep((distance / fade).clamp(0., 1.)))).round_ties_even() as u8, r: 0, g: 0, b: 0 };
        let edge = (fade / view.height.max(1.)).min(0.35);
        let solid = Rgba::argb(0xFF000000);
        let (first, last) = (soft(offset), soft(room - offset));
        let mask = (fade > 0. && room > 0. && view.height > 0. && (first != solid || last != solid)).then(|| Paint::linear((0., 0.), (0., 1.), &[(0., first), (edge, solid), (1. - edge, solid), (1., last)]));
        let around = self.scroll.replace(Some(id));
        self.clipped(view, || self.c.layer(view, None, 1., mask.as_ref(), || height = body(view.y - offset)));
        self.scroll.set(around);
        if !self.live {
            return;
        }
        let grown = (height - old.content).abs() > 0.1 || old.view != view;
        let room = (height - view.height).max(0.);
        let mut all = self.k.scrolls.borrow_mut();
        let s = all.entry(id).or_default();
        (s.content, s.view, s.section) = (height, view, self.k.section.get());
        s.offset = offset.min(room);
        drop(all);
        if grown {
            // Ränder und Leiste hängen an der Höhe, die erst jetzt feststeht.
            let (k, dirty) = (self.k.clone(), self.k.section.get());
            run::post(move || {
                if let Some(o) = k.owner() {
                    o.scrolled(id);
                }
                k.invalidate(dirty);
            });
        }
    }
    /// Über allem anderen, auch für die Maus
    pub fn on_top(&self, body: impl FnOnce()) {
        self.top.set(true);
        body();
        self.top.set(false);
    }

    // ---- Knöpfe
    #[allow(clippy::too_many_arguments)]
    pub fn button(&self, id: Id, r: Rect, label: &str, left: Option<f64>, skin: Skin, enabled: bool, hint: &str, act: impl Fn() + 'static) {
        let l = look();
        let opacity = match (skin, enabled) {
            (_, false) => 0.4,
            (Skin::Reset, _) if self.held(id) => 0.65,
            (Skin::Reset, _) if self.over(id) => 0.85,
            _ if self.held(id) => 0.75,
            _ => 1.,
        };
        self.c.layer(r, None, opacity, None, || {
            let (fill, line, ink) = if skin == Skin::Reset && !l.contrast { (Rgba::argb(0xFFB42332), Rgba::argb(0xFFB42332), WHITE) } else { (l.control, l.line, l.ink) };
            self.c.border(r, 10., 1., &fill.into(), &line.into());
            if skin == Skin::Plain {
                self.sheen(id, r.inset(1.), 10., 0.5);
            }
            match left {
                Some(x) => self.label(label, Font::ui(12.), Rect::new(r.x + x, r.y, r.width - x, r.height), Align::Left, ink),
                None => self.label(label, Font::ui(12.), r, Align::Center, ink),
            }
        });
        if enabled {
            self.click(id, r, hint, act);
            self.named(id, label);
        } else {
            self.ghost(id, r, hint, Role::Button, label);
        }
    }
    pub fn sheen(&self, id: Id, r: Rect, radius: f64, amount: f64) {
        let s = self.toward(id, "sheen", if self.over(id) { amount } else { 0. }, 160., 240., ease::linear);
        self.c.fill(r, radius, &look().hover.fade(s).into());
    }
    /// Knopf mit einem Symbol; ohne Fläche, wenn `line` fehlt
    #[allow(clippy::too_many_arguments)]
    pub fn icon_button(&self, id: Id, r: Rect, glyph: char, line: bool, enabled: bool, focus: bool, hint: &str, act: impl Fn() + 'static) {
        let l = look();
        let opacity = if !enabled { 0.4 } else if self.held(id) { 0.75 } else { 1. };
        self.c.layer(r, None, opacity, None, || {
            if line {
                self.c.stroke(r.inset(0.5), 10., 1., &l.line.into());
            }
            self.sheen(id, r.inset(if line { 1. } else { 0. }), 10., 0.5);
            self.label(&glyph.to_string(), Font::icon(16.), r, Align::Center, l.ink);
        });
        if enabled {
            self.hit(id, r, hint, IDC_HAND, focus, move |e| {
                if e == Event::Click {
                    act();
                }
                e == Event::Click
            });
            self.means(id, Role::Button, hint);
        } else {
            self.ghost(id, r, hint, Role::Button, hint);
        }
    }
    /// Teil einer Kapsel: die Schrift wächst unter der Maus ein wenig.
    #[allow(clippy::too_many_arguments)]
    pub fn segment(&self, id: Id, r: Rect, label: &str, fill: Rgba, ink: Rgba, enabled: bool, hint: &str, act: impl Fn() + 'static) {
        let opacity = if !enabled { 0.4 } else if self.held(id) { 0.75 } else { 1. };
        let on = enabled && self.over(id);
        let k = self.swell(id, on, 1.12);
        let fade = self.running(id, "text", 1.);
        let (sx, skew) = (self.running(id, "turn", 1.), self.running(id, "lean", 0.));
        self.c.layer(r, None, opacity, None, || {
            self.c.fill(r, 17., &fill.into());
            let (cx, cy) = r.center();
            self.c.scaled(k, k, cx, cy, || {
                self.c.leaned(sx, skew, cx, cy, || self.label(label, Font::ui(12.).weight(if on { 500 } else { 400 }), r, Align::Center, ink.fade(fade)));
            });
        });
        if enabled {
            self.click(id, r, hint, act);
            self.named(id, label);
        } else {
            self.hit(id, r, hint, IDC_ARROW, false, |_| false);
            self.means(id, Role::Button, label);
            if self.live && let Some(h) = self.k.fresh.borrow_mut().last_mut() {
                h.enabled = false;
            }
        }
    }

    /// Kästchen mit Text, der bei Bedarf umbricht. Liefert die Höhe ohne Außenabstand.
    pub fn check(&self, id: Id, x: f64, y: f64, width: f64, label: &str, on: bool, hint: &str, set: impl Fn(bool) + 'static) -> f64 {
        let t = self.layout(label, Font::ui(12.), width - 20., Align::Left, true);
        let h = (t.height - 1.).max(15.);
        let l = look();
        let (fill, line) = if self.held(id) {
            (0xFFD9ECFF, 0xFF3C77DD)
        } else if self.over(id) {
            (0xFFF3F9FF, 0xFF5593FF)
        } else {
            (0xFFFFFFFF, 0xFF707070)
        };
        let b = Rect::new(x + 1., (y + (h - 15.) / 2. + 0.01).round() + 1., 14., 13.);
        self.c.border(b, 0., 1., &Rgba::argb(fill).into(), &Rgba::argb(line).into());
        if on {
            let tick = Shape::polyline(&[(9.975, 1.223), (4.698, 9.098), (4.522, 9.098), (0., 5.193), (1.277, 3.522), (4.255, 6.088), (8.333, 0.)], true);
            self.c.moved(b.x + 2., b.y + 2., || self.c.fill_shape(&tick, &Rgba::argb(0xFF212121).into(), Rect::default()));
        }
        self.c.text(&t, x + 20., y - 1. + (h + 1. - t.height).max(0.) / 2., l.ink);
        self.hit(id, Rect::new(x, y, 20. + t.width.max(1.), h), hint, IDC_ARROW, true, move |e| {
            if e == Event::Click {
                set(!on);
            }
            // Wie bei Windows: Plus setzt den Haken, Minus nimmt ihn weg, Enter lässt ihn in Ruhe.
            let want = match e {
                Event::Key(VK_ADD | VK_OEM_PLUS) => true,
                Event::Key(VK_SUBTRACT | VK_OEM_MINUS) => false,
                Event::Key(VK_RETURN) => on,
                _ => return e == Event::Click,
            };
            if want != on {
                set(want);
            }
            true
        });
        self.means(id, Role::Check(on), label);
        h
    }

    /// Regler; die ganze Zone ist Griff. Liefert den gezeigten Wert.
    #[allow(clippy::too_many_arguments)]
    pub fn slider(&self, id: Id, zone: Rect, track: Rect, upright: bool, range: (f64, f64, f64, f64), value: f64, paint: (&Paint, Rgba), hint: &str, changed: Rc<dyn Fn(f64)>) -> f64 {
        let (min, max, step, large) = range;
        let shown = self.k.smooth.borrow().get(&id).map_or(value, |s| s.value).clamp(min, max);
        let share = if max > min { (shown - min) / (max - min) } else { 0. };
        if upright {
            self.c.fill(Rect::new(track.center().0 - 7., track.y, 14., track.height), 7., paint.0);
            let y = track.y + (1. - share) * (track.height - 18.);
            self.c.ellipse(Rect::new(track.center().0 - 11., y, 22., 18.), WHITE, Rgba::argb(0x88787880), 1.5);
        } else {
            let mid = track.center().1;
            self.c.fill(Rect::new(track.x, mid - 3., track.width, 6.), 3., paint.0);
            let x = track.x + share * (track.width - 18.);
            self.c.fill(Rect::new(track.x, mid - 3., x - track.x, 6.), 3., &paint.1.into());
            self.c.ellipse(Rect::new(x, mid - 9., 18., 18.), WHITE, Rgba::argb(0x55787880), 1.);
        }
        let k = Rc::downgrade(self.k);
        let section = self.k.section.get();
        self.hit(id, zone, hint, IDC_HAND, true, move |e| {
            let Some(k) = k.upgrade() else { return false };
            let at = |x: f64, y: f64| {
                let share = if upright { 1. - (y - track.y - 9.) / (track.height - 18.).max(1.) } else { (x - track.x - 9.) / (track.width - 18.).max(1.) };
                min + share.clamp(0., 1.) * (max - min)
            };
            match e {
                Event::Down(x, y) => {
                    let mut all = k.smooth.borrow_mut();
                    let s = all.entry(id).or_insert_with(|| Smooth { target: value, value, dragging: true, min, max, step, section, changed: changed.clone() });
                    (s.target, s.dragging) = (at(x, y), true);
                    drop(all);
                    k.wake();
                }
                Event::Drag(x, y) => {
                    if let Some(s) = k.smooth.borrow_mut().get_mut(&id).filter(|s| s.dragging) {
                        s.target = at(x, y);
                    }
                }
                Event::Up => {
                    if let Some(s) = k.smooth.borrow_mut().get_mut(&id) {
                        s.dragging = false;
                    }
                }
                Event::Key(vk) => {
                    let next = match vk {
                        VK_LEFT | VK_DOWN => value - step,
                        VK_RIGHT | VK_UP => value + step,
                        VK_PRIOR => value + large,
                        VK_NEXT => value - large,
                        VK_HOME => min,
                        VK_END => max,
                        _ => return false,
                    };
                    k.smooth.borrow_mut().remove(&id);
                    changed(next.clamp(min, max));
                    k.invalidate(section);
                    return true;
                }
                Event::Set(v) => {
                    k.smooth.borrow_mut().remove(&id);
                    changed(v.clamp(min, max));
                    k.invalidate(section);
                    return true;
                }
                _ => {}
            }
            false
        });
        self.means(id, Role::Slider { value: shown, min, max, step, large }, "");
        shown
    }

    // ---- Auswahlliste
    /// Feld mit Liste, die aus ihm herauswächst. `shape` ist die Fläche, aus der sie wächst.
    #[allow(clippy::too_many_arguments)]
    pub fn combo(&self, id: Id, shape: Rect, radius: f64, field: Rect, font: Font, pill: bool, items: &[String], chosen: usize, hint: &str, animate: bool, pick: impl Fn(usize) + 'static) {
        let open = self.k.open.get().filter(|o| o.id == id);
        let expanded = open.is_some_and(|o| !o.closing);
        let l = look();
        let on = pill && self.over(id);
        let swell = if pill { self.swell(id, on, 1.1) } else { 1. };
        let (left, right) = if pill { (12., 14.) } else { (12., 12.) };
        let text = items.get(chosen).map_or("", |s| s);
        let mid = field.center().1;
        self.c.scaled(swell, swell, field.x + left, mid, || self.label(text, font.weight(if on { 500 } else { 400 }), Rect::new(field.x + left, field.y, field.width, field.height), Align::Left, l.ink));
        let turn = self.toward(id, "chevron", if expanded { 180. } else { 0. }, if pill { 300. } else { 250. }, if pill { 300. } else { 250. }, ease::linear);
        let chevron = Rect::new(field.right() - right - 10., mid - 5., 10., 10.);
        self.c.turned(turn, chevron.center().0, chevron.center().1, || self.label("\u{E70D}", Font::icon(10.), chevron, Align::Center, l.ink));
        let (k, count) = (Rc::downgrade(self.k), items.len());
        let pick = Rc::new(pick);
        let choose = pick.clone();
        let act: Act = Rc::new(move |e| {
            let Some(k) = k.upgrade() else { return false };
            let expand = || {
                k.open.set(Some(Open { id, at: if animate { Tween::new(k.open.get().filter(|o| o.id == id).map_or(0., |o| o.at.value()), 1., 380., ease::cubic_in_out) } else { Tween::still(1.) }, chosen, closing: false }));
                k.invalidate(0xFF);
                k.wake();
            };
            match e {
                Event::Down(..) => match k.open.get().filter(|o| o.id == id && !o.closing) {
                    None => expand(),
                    Some(o) if o.at.done() => k.close_list(animate),
                    _ => {}
                },
                Event::Key(vk) => {
                    let list = k.open.get().filter(|o| o.id == id && !o.closing);
                    let now = list.map_or(chosen, |o| o.chosen);
                    let next = match vk {
                        VK_UP | VK_LEFT => now.saturating_sub(1),
                        VK_DOWN | VK_RIGHT => (now + 1).min(count - 1),
                        VK_HOME => 0,
                        VK_END => count - 1,
                        VK_F4 => {
                            if list.is_some() { k.close_list(animate) } else { expand() }
                            return true;
                        }
                        VK_RETURN | VK_ESCAPE if list.is_some() => {
                            k.close_list(animate);
                            if vk == VK_RETURN && now != chosen {
                                choose(now);
                            }
                            return true;
                        }
                        _ => return false,
                    };
                    match list {
                        Some(o) => {
                            k.open.set(Some(Open { chosen: next, ..o }));
                            k.invalidate(0xFF);
                        }
                        None if next != chosen => choose(next),
                        None => {}
                    }
                    return true;
                }
                _ => {}
            }
            e == Event::Click
        });
        let again = act.clone();
        self.hit(id, field, hint, IDC_HAND, true, move |e| act(e));
        self.means(id, Role::Combo { text: text.into(), open: expanded }, "");
        let Some(o) = open.filter(|_| self.live) else { return };
        if o.closing && o.at.done() {
            self.k.open.set(None);
            return;
        }
        if !o.at.done() {
            self.moving();
        }
        // Die Liste selbst
        let row = self.measure("X", font).height + 16.;
        let full = (row * count as f64).min(300.) + 8. + 1.;
        let r = Rect::new(shape.x, shape.bottom() - 1., shape.width, full);
        let visible = Rect::new(r.x, r.y, r.width, (full + 2.) * o.at.value());
        self.on_top(|| {
            if !o.closing {
                let k = Rc::downgrade(self.k);
                let old = self.clip.replace(Rect::new(0., 0., 1e5, 1e5));
                self.hit(("daneben", 0), Rect::new(0., 0., 1e5, 1e5), "", IDC_ARROW, false, move |e| {
                    if let (Event::Down(..), Some(k)) = (e, k.upgrade()) {
                        k.close_list(animate);
                    }
                    false
                });
                // Das Feld selbst liegt wieder darüber und nimmt auch die Tasten an.
                self.hit(id, field, "", IDC_HAND, false, move |e| again(e));
                self.clip.set(old);
            }
            self.clipped(visible, || {
                let half = Rect::new(r.x + 0.5, r.y, r.width - 1., r.height - 0.5);
                self.c.fill_shape(&Shape::corners(half, [0., 0., radius, radius], false), &l.control.into(), r);
                self.c.stroke_shape(&Shape::corners(half, [0., 0., radius - 0.5, radius - 0.5], true), 1., l.line);
                for (i, text) in items.iter().enumerate() {
                    let item = Rect::new(r.x + 5., r.y + 2. + i as f64 * row, r.width - 10., row);
                    let me = (id.0, 1000 + id.1 * 100 + i);
                    let lit = self.over(me) || self.k.hover.get().is_none_or(|h| h.1 < 1000) && o.chosen == i && o.chosen != chosen;
                    if i == o.chosen && i == chosen || i == chosen {
                        self.c.fill(item, 9., &l.hover.into());
                    }
                    let k = self.toward(me, "swell", if lit { 1.1 } else { 1. }, 180., 260., ease::cubic_out);
                    self.c.scaled(k, k, item.x + 10., item.center().1, || self.label(text, font.weight(if lit { 500 } else { 400 }), Rect::new(item.x + 10., item.y, item.width, item.height), Align::Left, l.ink));
                    if !o.closing {
                        let (pick, weak) = (pick.clone(), Rc::downgrade(self.k));
                        self.hit(me, item, "", IDC_HAND, false, move |e| {
                            if e == Event::Click && let Some(k) = weak.upgrade() {
                                k.close_list(animate);
                                if i != chosen {
                                    pick(i);
                                }
                            }
                            false
                        });
                        self.means(me, Role::Item(i == o.chosen), text);
                    }
                }
            });
        });
    }
    /// Ist die Liste zu diesem Feld offen oder noch beim Einfahren?
    pub fn squared(&self, id: Id) -> bool {
        self.live && self.k.open.get().is_some_and(|o| o.id == id && !(o.closing && o.at.done()))
    }
    /// Fläche, deren untere Ecken eckig sind, solange die Liste offen ist
    pub fn field(&self, r: Rect, radius: f64, squared: bool, fill: Rgba, line: Rgba) {
        if squared {
            let half = r.inset(0.5);
            self.c.fill_shape(&Shape::corners(r.inset(1.), [radius - 0.5, radius - 0.5, 0., 0.], false), &fill.into(), r);
            self.c.stroke_shape(&Shape::corners(half, [radius, radius, 0., 0.], false), 1., line);
        } else {
            self.c.border(r, radius, 1., &fill.into(), &line.into());
        }
    }
}

// ---------------------------------------------------------------- Textfeld
type Past = (Vec<char>, usize);
#[derive(Default)]
pub struct Field {
    text: RefCell<Vec<char>>,
    caret: Cell<usize>,
    anchor: Cell<usize>,
    shift: Cell<f64>,
    limit: usize,
    past: RefCell<Vec<Past>>,
    future: RefCell<Vec<Past>>,
    since: Cell<f64>,
}
pub struct FieldLook {
    pub font: Font,
    pub pad: (f64, f64),
    pub fill: Rgba,
    pub line: Rgba,
    pub ink: Rgba,
}
impl Field {
    pub fn new(text: &str, limit: usize) -> Rc<Self> {
        let f = Rc::new(Self { limit, ..Default::default() });
        f.set(text);
        f
    }
    pub fn get(&self) -> String {
        self.text.borrow().iter().collect()
    }
    pub fn set(&self, text: &str) {
        *self.text.borrow_mut() = text.chars().take(self.limit).collect();
        let n = self.text.borrow().len();
        self.caret.set(self.caret.get().min(n));
        self.anchor.set(self.caret.get());
    }
    pub fn select_all(&self) {
        self.anchor.set(0);
        self.caret.set(self.text.borrow().len());
    }
    fn selection(&self) -> (usize, usize) {
        let (a, b) = (self.anchor.get(), self.caret.get());
        (a.min(b), a.max(b))
    }
    fn units(&self, index: usize) -> usize {
        self.text.borrow()[..index].iter().map(|c| c.len_utf16()).sum()
    }
    fn index(&self, units: usize) -> usize {
        let mut sum = 0;
        self.text.borrow().iter().take_while(|c| {
            sum += c.len_utf16();
            sum <= units
        }).count()
    }
    fn remember(&self) {
        let mut p = self.past.borrow_mut();
        if p.len() >= 100 {
            p.remove(0);
        }
        p.push((self.text.borrow().clone(), self.caret.get()));
        self.future.borrow_mut().clear();
    }
    fn put(&self, insert: &str) {
        self.remember();
        let (a, b) = self.selection();
        let mut t = self.text.borrow_mut();
        let room = self.limit.saturating_sub(t.len() - (b - a));
        let new: Vec<char> = insert.chars().filter(|c| !c.is_control()).take(room).collect();
        let at = a + new.len();
        t.splice(a..b, new);
        self.caret.set(at);
        self.anchor.set(at);
    }
    fn go(&self, to: usize, keep: bool) {
        self.caret.set(to);
        if !keep {
            self.anchor.set(to);
        }
        self.since.set(now());
    }
    fn word(&self, forward: bool) -> usize {
        let t = self.text.borrow();
        let mut i = self.caret.get();
        if forward {
            while i < t.len() && !t[i].is_whitespace() {
                i += 1;
            }
            while i < t.len() && t[i].is_whitespace() {
                i += 1;
            }
        } else {
            while i > 0 && t[i - 1].is_whitespace() {
                i -= 1;
            }
            while i > 0 && !t[i - 1].is_whitespace() {
                i -= 1;
            }
        }
        i
    }
    /// Liefert: genommen, Text geändert
    fn key(&self, h: HWND, vk: VIRTUAL_KEY) -> (bool, bool) {
        let (ctrl, shift) = (sys::key(VK_CONTROL) && !sys::key(VK_MENU), sys::key(VK_SHIFT));
        let (n, at, (a, b)) = (self.text.borrow().len(), self.caret.get(), self.selection());
        let some = a != b;
        match vk {
            VK_LEFT if some && !shift && !ctrl => self.go(a, false),
            VK_RIGHT if some && !shift && !ctrl => self.go(b, false),
            VK_LEFT => self.go(if ctrl { self.word(false) } else { at.saturating_sub(1) }, shift),
            VK_RIGHT => self.go(if ctrl { self.word(true) } else { (at + 1).min(n) }, shift),
            VK_HOME | VK_UP => self.go(0, shift),
            VK_END | VK_DOWN => self.go(n, shift),
            VK_BACK | VK_DELETE => {
                if shift && vk == VK_DELETE && some {
                    copy(h, &self.picked());
                } else if !some {
                    let to = match (vk == VK_BACK, ctrl) {
                        (true, true) => self.word(false),
                        (true, false) => at.saturating_sub(1),
                        (false, true) => self.word(true),
                        (false, false) => (at + 1).min(n),
                    };
                    self.caret.set(to);
                }
                if self.selection().0 == self.selection().1 {
                    return (true, false);
                }
                let (a, b) = self.selection();
                self.go(b, false);
                self.anchor.set(a);
                self.put("");
                return (true, true);
            }
            VK_A if ctrl => self.select_all(),
            VK_C | VK_INSERT if ctrl => {
                if some {
                    copy(h, &self.picked());
                }
            }
            VK_X if ctrl => {
                if some {
                    copy(h, &self.picked());
                    self.put("");
                    return (true, true);
                }
            }
            VK_V if ctrl => {
                self.put(&paste(h));
                return (true, true);
            }
            VK_INSERT if shift => {
                self.put(&paste(h));
                return (true, true);
            }
            VK_Z | VK_Y if ctrl => {
                let (from, to) = if vk == VK_Z { (&self.past, &self.future) } else { (&self.future, &self.past) };
                let Some((text, caret)) = from.borrow_mut().pop() else { return (true, false) };
                to.borrow_mut().push((self.text.replace(text), self.caret.get()));
                self.go(caret.min(self.text.borrow().len()), false);
                return (true, true);
            }
            _ => return (false, false),
        }
        (true, false)
    }
    fn picked(&self) -> String {
        let (a, b) = self.selection();
        self.text.borrow()[a..b].iter().collect()
    }
    /// Feldhöhe bei dieser Schrift
    pub fn height(u: &Ui, l: &FieldLook) -> f64 {
        u.measure("X", l.font).height + 2. * l.pad.1 + 2.
    }
    pub fn draw(self: &Rc<Self>, u: &Ui, id: Id, r: Rect, l: &FieldLook, hint: &str, changed: impl Fn() + 'static) {
        let focused = u.live && u.k.focus.get() == Some(id) && unsafe { GetFocus() } == u.k.window.get();
        let line = if focused { Rgba::argb(0xFF569DE5) } else if u.over(id) { Rgba::argb(0xFF7EB4EA) } else { l.line };
        u.c.border(r, 0., 1., &l.fill.into(), &line.into());
        let inner = Rect::new(r.x + 3. + l.pad.0, r.y + 1. + l.pad.1, r.width - 6. - 2. * l.pad.0, r.height - 2. - 2. * l.pad.1);
        let t = u.measure(&self.get(), l.font);
        let caret = t.caret(self.units(self.caret.get())).0;
        let mut shift = self.shift.get().min((t.width - inner.width + 1.).max(0.));
        if caret - shift > inner.width - 1. {
            shift = caret - inner.width + 1.;
        }
        shift = shift.min(caret);
        self.shift.set(shift);
        let y = inner.y + (inner.height - t.height) / 2.;
        u.c.clip(Rect::new(inner.x, r.y + 1., inner.width, r.height - 2.), || {
            let (a, b) = self.selection();
            if a != b && focused {
                let (from, to) = (t.caret(self.units(a)).0, t.caret(self.units(b)).0);
                u.c.fill(Rect::new(inner.x - shift + from, y, to - from, t.height), 0., &sys::system_color(COLOR_HIGHLIGHT).fade(0.4).into());
            }
            u.c.text(&t, inner.x - shift, y, l.ink);
            if focused {
                let beat = ((now() - self.since.get()) / 0.53) as u64;
                if beat.is_multiple_of(2) {
                    u.c.fill(Rect::new(inner.x - shift + caret, y, 1., t.height), 0., &l.ink.into());
                }
                let (k, section) = (u.k.clone(), u.k.section.get());
                run::cancel(u.k.blink.replace(0));
                let wait = ((beat + 1) as f64 * 0.53 - (now() - self.since.get())) * 1000. + 5.;
                u.k.blink.set(run::after(wait, move || {
                    k.blink.set(0);
                    if !k.closed.get() {
                        k.invalidate(section);
                    }
                }));
            }
        });
        let (me, k, section) = (self.clone(), Rc::downgrade(u.k), u.k.section.get());
        let start = inner.x - shift;
        u.hit(id, r, hint, IDC_IBEAM, true, move |e| {
            let Some(k) = k.upgrade() else { return false };
            let (mut taken, mut edited) = (true, false);
            match e {
                Event::Down(x, _) => {
                    let i = me.index(t.index_at(x - start, 1.));
                    me.go(i, sys::key(VK_SHIFT));
                }
                Event::Drag(x, _) => me.go(me.index(t.index_at(x - start, 1.)), true),
                Event::Double => me.select_all(),
                Event::Key(vk) => (taken, edited) = me.key(k.window.get(), vk),
                Event::Char(c) if !c.is_control() => {
                    me.put(&c.to_string());
                    me.since.set(now());
                    edited = true;
                }
                Event::Click => {}
                Event::Filled => {
                    me.select_all();
                    me.put(&k.filling.take());
                    edited = true;
                }
                _ => return false,
            }
            if edited {
                changed();
            }
            if taken {
                k.invalidate(section);
            }
            taken
        });
        u.means(id, Role::Edit(self.get()), "");
    }
}
const UNICODE: u32 = 13;
fn copy(h: HWND, text: &str) {
    use windows::Win32::Foundation::{GlobalFree, HANDLE};
    use windows::Win32::System::DataExchange::*;
    use windows::Win32::System::Memory::*;
    let w = crate::core::text::wide(text);
    unsafe {
        if OpenClipboard(Some(h)).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(m) = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2) {
            let p = GlobalLock(m).cast::<u16>();
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
                let _ = GlobalUnlock(m);
            }
            if SetClipboardData(UNICODE, Some(HANDLE(m.0))).is_err() {
                let _ = GlobalFree(Some(m));
            }
        }
        let _ = CloseClipboard();
    }
}
fn paste(h: HWND) -> String {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::*;
    use windows::Win32::System::Memory::*;
    let mut text = String::new();
    unsafe {
        if OpenClipboard(Some(h)).is_err() {
            return text;
        }
        if let Ok(data) = GetClipboardData(UNICODE) {
            let m = HGLOBAL(data.0);
            let p = GlobalLock(m).cast::<u16>();
            if !p.is_null() {
                let units = std::slice::from_raw_parts(p, GlobalSize(m) / 2);
                let n = units.iter().position(|c| *c == 0).unwrap_or(units.len());
                text = String::from_utf16_lossy(&units[..n]);
                let _ = GlobalUnlock(m);
            }
        }
        let _ = CloseClipboard();
    }
    text.lines().next().unwrap_or("").into()
}
pub const EMPTY: Rgba = CLEAR;
