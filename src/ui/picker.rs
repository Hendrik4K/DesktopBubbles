//! Auswahl aus den installierten Apps, mit Suche.
use super::ask::{button_width, frame, modal};
use crate::win::access::{Role, Source};
use super::kit::{Event, Field, FieldLook, GLOW, Kit, Owner, Skin, Ui};
use super::look::look;
use crate::core::AppEntry;
use crate::core::loc::t;
use crate::infra::log;
use crate::win::gfx::{Canvas, Font, Paint, Rect, Rgba};
use crate::win::run::{self, Window};
use crate::win::{shell, sys};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const SEARCH: (&str, usize) = ("suche", 0);
const LIST: (&str, usize) = ("liste", 0);
struct Picker {
    kit: Rc<Kit>,
    search: Rc<Field>,
    all: RefCell<Vec<AppEntry>>,
    /// Treffer als Stellen in `all`
    found: RefCell<Vec<usize>>,
    chosen: Cell<Option<usize>>,
    status: RefCell<String>,
    result: RefCell<Option<AppEntry>>,
    over: Cell<bool>,
}
impl Picker {
    fn filter(&self) {
        let wanted = self.search.get().to_lowercase();
        *self.found.borrow_mut() = self.all.borrow().iter().enumerate().filter(|(_, a)| a.name.to_lowercase().contains(&wanted)).map(|(i, _)| i).collect();
        self.chosen.set(None);
        self.kit.scroll_to(LIST, 0.);
        self.kit.invalidate_all();
    }
    fn accept(&self) {
        let entry = self.chosen.get().and_then(|i| self.all.borrow().get(*self.found.borrow().get(i)?).cloned());
        if entry.is_some() {
            *self.result.borrow_mut() = entry;
            self.over.set(true);
        }
    }
    fn row(&self) -> f64 {
        12. * 1.330078125 + 4.
    }
    fn choose(&self, i: usize) {
        self.chosen.set(Some(i));
        let s = self.kit.scroll(LIST);
        let (top, h) = (i as f64 * self.row(), self.row());
        if top < s.offset {
            self.kit.scroll_to(LIST, top);
        } else if top + h > s.offset + s.view.height {
            self.kit.scroll_to(LIST, top + h - s.view.height);
        }
        self.kit.invalidate_all();
    }
}
impl Owner for Picker {
    fn sections(&self) -> u8 {
        1
    }
    fn area(&self, _: u8, w: f64, h: f64) -> Rect {
        Rect::new(0., 0., w, h)
    }
    fn background(&self, c: &Canvas, w: f64, h: f64) {
        c.fill(Rect::new(0., 0., w, h), 0., &look().surface.into());
    }
    fn draw(self: Rc<Self>, u: &Ui, _: u8, w: f64, h: f64) {
        let l = look();
        let mut y = 24.;
        y += u.text(&t("Apps auf diesem PC", "Apps on this PC"), Font::bold(24.), 24., y, l.ink) + 16.;
        let s = FieldLook { font: Font::ui(12.), pad: (10., 8.), fill: l.control, line: l.line, ink: l.ink, glow: GLOW, radius: 0. };
        let fh = Field::height(u, &s);
        let me = self.clone();
        self.search.draw(u, SEARCH, Rect::new(24., y, w - 48., fh), &s, &t("App-Namen suchen", "Search app names"), move || me.filter());
        u.named(SEARCH, &t("App-Namen suchen", "Search app names"));
        y += fh + 12.;
        let mut bottom = h - 24. - 8.;
        let line = u.measure(&self.status.borrow(), Font::ui(12.));
        bottom -= line.height;
        u.c.text(&line, 24., bottom, l.muted);
        u.reads(&self.status.borrow(), Rect::new(24., bottom, line.width, line.height));
        bottom -= 8. + 36.;
        let (no, yes) = (t("Abbrechen", "Cancel"), t("Hinzufügen", "Add"));
        let (a, b) = (button_width(u, &no), button_width(u, &yes));
        let x = w - 24. - 8. - b;
        let view = Rect::new(24., y, w - 48., (bottom - 16. - y).max(0.));
        u.c.fill(view, 0., &l.control.into());
        let me = self.clone();
        u.scrolled(LIST, view.inset(1.), 0., |top| me.list(u, view, top));
        self.bar(u, view);
        let me = self.clone();
        u.button(("nein", 0), Rect::new(x - 8. - a, bottom, a, 36.), &no, Skin::Plain, true, "", move || me.over.set(true));
        let me = self.clone();
        u.button(("ja", 0), Rect::new(x, bottom, b, 36.), &yes, Skin::Plain, true, "", move || me.accept());
    }
    fn key(self: Rc<Self>, vk: VIRTUAL_KEY) -> bool {
        if vk == VK_ESCAPE {
            self.over.set(true);
        }
        vk == VK_ESCAPE
    }
}
impl Picker {
    fn list(self: &Rc<Self>, u: &Ui, view: Rect, top: f64) -> f64 {
        let l = look();
        let row = self.row();
        let found = self.found.borrow();
        let all = self.all.borrow();
        let focused = self.kit.focus() == Some(LIST);
        let first = ((view.y - top) / row).max(0.) as usize;
        for i in first..found.len().min(first + (view.height / row) as usize + 2) {
            let r = Rect::new(view.x + 1., top + i as f64 * row, view.width - 2., row);
            let id = ("app", i);
            let (fill, line) = match (self.chosen.get() == Some(i), u.over(id)) {
                (true, _) if focused => (0x3D26A0DA, 0xFF26A0DA),
                (true, _) => (0x3DDADADA, 0xFFDADADA),
                (_, true) => (0x1F26A0DA, 0xA826A0DA),
                _ => (0, 0),
            };
            if line != 0 {
                u.c.border(r, 0., 1., &Rgba::argb(fill).into(), &Paint::Solid(Rgba::argb(line)));
            }
            u.text(&all[found[i]].name, Font::ui(12.), r.x + 5., r.y + 2., l.ink);
            let me = self.clone();
            u.hit(id, r, "", IDC_ARROW, false, move |e| {
                match e {
                    Event::Down(..) => {
                        me.kit.set_focus(Some(LIST));
                        me.choose(i);
                    }
                    Event::Double => me.accept(),
                    _ => {}
                }
                false
            });
            u.means(id, Role::Item(self.chosen.get() == Some(i)), &all[found[i]].name);
        }
        let me = self.clone();
        let count = found.len();
        u.hit(LIST, Rect::new(view.x, view.y, 0., 0.), "", IDC_ARROW, true, move |e| {
            let Event::Key(vk) = e else { return false };
            let page = (view.height / me.row()) as usize;
            let at = me.chosen.get();
            let next = match vk {
                VK_RETURN => {
                    me.accept();
                    return true;
                }
                _ if count == 0 => return false,
                VK_DOWN => at.map_or(0, |i| i + 1),
                VK_UP => at.map_or(0, |i| i.saturating_sub(1)),
                VK_NEXT => at.unwrap_or(0) + page,
                VK_PRIOR => at.unwrap_or(0).saturating_sub(page),
                VK_HOME => 0,
                VK_END => count,
                _ => return false,
            };
            me.choose(next.min(count - 1));
            true
        });
        u.means(LIST, Role::List, "");
        found.len() as f64 * row
    }
    fn bar(self: &Rc<Self>, u: &Ui, view: Rect) {
        let s = self.kit.scroll(LIST);
        if s.room() <= 0. {
            return;
        }
        let id = ("leiste", 0);
        let length = (view.height * view.height / s.content).max(28.);
        let y = view.y + (view.height - length) * s.offset / s.room();
        let inset = if u.over(id) { 2. } else { 3. };
        let r = Rect::new(view.right() - 10. + inset, y, 10. - 2. * inset, length);
        u.c.fill(r, 3., &look().muted.fade(if u.over(id) { 0.85 } else { 0.45 }).into());
        let me = self.clone();
        thread_local!(static GRAB: Cell<(f64, f64)> = const { Cell::new((0., 0.)) });
        u.hit(id, Rect::new(view.right() - 10., view.y, 10., view.height), "", IDC_ARROW, false, move |e| {
            let s = me.kit.scroll(LIST);
            match e {
                Event::Down(_, at) if at < y => me.kit.scroll_to(LIST, s.offset - s.view.height),
                Event::Down(_, at) if at > y + length => me.kit.scroll_to(LIST, s.offset + s.view.height),
                Event::Down(_, at) => GRAB.with(|g| g.set((at, s.offset))),
                Event::Drag(_, at) => {
                    let (from, offset) = GRAB.with(Cell::get);
                    if from > 0. {
                        me.kit.scroll_to(LIST, offset + (at - from) * s.room() / (view.height - length).max(1.));
                    }
                }
                Event::Up => GRAB.with(|g| g.set((0., 0.))),
                _ => {}
            }
            false
        });
    }
}
impl Window for Picker {
    fn message(self: Rc<Self>, h: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        match message {
            WM_CLOSE => {
                self.over.set(true);
                return Some(LRESULT(0));
            }
            WM_SIZE | WM_SETFOCUS | WM_KILLFOCUS => {
                self.kit.invalidate_all();
                return None;
            }
            WM_GETMINMAXINFO => unsafe {
                let k = sys::scale(h);
                let m = &mut *(lp.0 as *mut MINMAXINFO);
                (m.ptMinTrackSize.x, m.ptMinTrackSize.y) = ((360. * k) as i32, (350. * k) as i32);
                return Some(LRESULT(0));
            },
            _ => {}
        }
        self.kit.message(h, message, wp, lp)
    }
    fn source(self: Rc<Self>, _: HWND) -> Option<Rc<dyn Source>> {
        self.kit.source()
    }
}
pub fn pick(owner: Option<HWND>) -> Option<AppEntry> {
    let p = Rc::new(Picker {
        kit: Rc::default(),
        search: Field::new("", 32767),
        all: RefCell::default(),
        found: RefCell::default(),
        chosen: Cell::new(None),
        status: RefCell::new(t("Installierte Apps werden gelesen …", "Reading installed apps …")),
        result: RefCell::default(),
        over: Cell::new(false),
    });
    let (style, ex) = (WS_OVERLAPPEDWINDOW, WINDOW_EX_STYLE(0));
    let r = frame(None, 500., 600., style, ex, true);
    let h = run::window(p.clone(), &t("Installierte App hinzufügen", "Add installed app"), style, ex, r, owner);
    sys::attribute(h, 20, look().dark as i32);
    super::brand(h);
    p.kit.attach(h, &p);
    p.kit.set_focus(Some(SEARCH));
    let me = Rc::downgrade(&p);
    shell::ask_store_apps(move |list| {
        let Some(me) = me.upgrade() else { return };
        match list {
            Ok(apps) => {
                let n = apps.len();
                *me.all.borrow_mut() = apps;
                *me.status.borrow_mut() = tr!("{} installierte Apps · einschließlich Store-Apps", "{} installed apps · including Store apps", n);
                me.filter();
            }
            Err(e) => {
                *me.status.borrow_mut() = t("Apps konnten nicht gelesen werden. .lnk-Dateien können weiterhin hinzugefügt werden.", "Apps could not be read. .lnk files can still be added.");
                log::write(&e.message);
                me.kit.invalidate_all();
            }
        }
    });
    modal(owner, h, || p.over.get());
    p.kit.closed.set(true);
    p.result.borrow_mut().take()
}
