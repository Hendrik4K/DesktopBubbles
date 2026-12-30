//! Kleine Eingabefrage (Name, Webadresse) im üblichen Fensterrahmen.
use super::kit::{Field, FieldLook, GLOW, Kit, Owner, Skin, Ui};
use super::look::look;
use crate::core::loc::t;
use crate::win::access::Source;
use crate::win::gfx::{Align, Canvas, Font, Rect, Text};
use crate::win::run::{self, Window};
use crate::win::sys;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

struct Ask {
    kit: Rc<Kit>,
    field: Rc<Field>,
    label: String,
    answer: RefCell<Option<String>>,
    over: Cell<bool>,
}
const FIELD: (&str, usize) = ("feld", 0);
impl Ask {
    fn accept(&self) {
        let text = self.field.get();
        if !text.trim().is_empty() {
            *self.answer.borrow_mut() = Some(text.trim().into());
            self.over.set(true);
        }
    }
}
fn style() -> FieldLook {
    let l = look();
    FieldLook { font: Font::ui(12.), pad: (10., 8.), fill: l.control, line: l.line, ink: l.ink, glow: GLOW, radius: 0. }
}
/// Breite eines Standardknopfes
pub fn button_width(u: &Ui, label: &str) -> f64 {
    u.measure(label, Font::ui(12.)).width + 30.
}
impl Owner for Ask {
    fn sections(&self) -> u8 {
        1
    }
    fn area(&self, _: u8, w: f64, h: f64) -> Rect {
        Rect::new(0., 0., w, h)
    }
    fn background(&self, c: &Canvas, w: f64, h: f64) {
        c.fill(Rect::new(0., 0., w, h), 0., &look().surface.into());
    }
    fn draw(self: Rc<Self>, u: &Ui, _: u8, w: f64, _: f64) {
        let l = look();
        let label = u.layout(&self.label, Font::ui(14.), w - 48., Align::Left, true);
        u.c.text(&label, 24., 24., l.ink);
        u.reads(&self.label, Rect::new(24., 24., label.width, label.height));
        let mut y = 24. + label.height + 12.;
        let s = style();
        let h = Field::height(u, &s);
        self.field.draw(u, FIELD, Rect::new(24., y, w - 48., h), &s, "", || {});
        u.named(FIELD, &self.label);
        y += h + 20.;
        let (no, yes) = (t("Abbrechen", "Cancel"), t("Übernehmen", "OK"));
        let (a, b) = (button_width(u, &no), button_width(u, &yes));
        let x = w - 24. - 8. - b;
        let me = self.clone();
        u.button(("nein", 0), Rect::new(x - 8. - a, y, a, 36.), &no, Skin::Plain, true, "", move || me.over.set(true));
        let me = self.clone();
        u.button(("ja", 0), Rect::new(x, y, b, 36.), &yes, Skin::Plain, true, "", move || me.accept());
    }
    fn key(self: Rc<Self>, vk: VIRTUAL_KEY) -> bool {
        match vk {
            VK_ESCAPE => self.over.set(true),
            VK_RETURN if self.kit.focus() == Some(FIELD) => self.accept(),
            _ => return false,
        }
        true
    }
}
impl Window for Ask {
    fn message(self: Rc<Self>, h: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        match message {
            WM_CLOSE => {
                self.over.set(true);
                return Some(LRESULT(0));
            }
            WM_SETFOCUS | WM_KILLFOCUS => {
                self.kit.invalidate_all();
                return None;
            }
            _ => {}
        }
        self.kit.message(h, message, wp, lp)
    }
    fn source(self: Rc<Self>, _: HWND) -> Option<Rc<dyn Source>> {
        self.kit.source()
    }
}
/// Rahmen um eine Innenfläche, mittig über `owner` oder auf dem Hauptbildschirm
pub fn frame(owner: Option<HWND>, w: f64, h: f64, style: WINDOW_STYLE, ex: WINDOW_EX_STYLE, outer: bool) -> (i32, i32, i32, i32) {
    let (area, scale) = match owner {
        Some(o) => (sys::bounds(o), sys::scale(o)),
        None => {
            let m = sys::primary();
            let k = sys::monitor_scale(&m);
            (m.work, k)
        }
    };
    let mut r = RECT { left: 0, top: 0, right: (w * scale).ceil() as i32, bottom: (h * scale).ceil() as i32 };
    if !outer {
        unsafe {
            let _ = AdjustWindowRectExForDpi(&mut r, style, false, ex, (scale * 96.).round() as u32);
        }
    }
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let work = sys::monitor_at(area.center().0, area.center().1).work;
    let x = (area.x + (area.width - w as f64) / 2.).min(work.right() - w as f64).max(work.x);
    let y = (area.y + (area.height - h as f64) / 2.).min(work.bottom() - h as f64).max(work.y);
    (x as i32, y as i32, w, h)
}
/// Zeigt ein Fenster und wartet; das besitzende Fenster ist solange gesperrt.
pub fn modal(owner: Option<HWND>, h: HWND, done: impl Fn() -> bool) {
    unsafe {
        if let Some(o) = owner {
            let _ = EnableWindow(o, false);
        }
        let _ = ShowWindow(h, SW_SHOW);
        let _ = SetForegroundWindow(h);
        let _ = SetFocus(Some(h));
    }
    run::pump(done);
    super::menu::tip::hide();
    unsafe {
        if let Some(o) = owner {
            let _ = EnableWindow(o, true);
            let _ = SetForegroundWindow(o);
        }
        let _ = DestroyWindow(h);
    }
}
pub fn ask(owner: Option<HWND>, title: &str, label: &str, initial: &str) -> Option<String> {
    let a = Rc::new(Ask { kit: Rc::default(), field: Field::new(initial, 32767), label: label.into(), answer: RefCell::default(), over: Cell::new(false) });
    let (kind, ex) = (WS_CAPTION | WS_SYSMENU | WS_POPUP, WS_EX_DLGMODALFRAME);
    // 430 breit samt Rahmen, die Höhe richtet sich nach dem Inhalt
    let inner = 430. - 16.;
    let height = 24. + Text::new(label, Font::ui(14.), inner - 48.).height + 12. + Text::line("X", Font::ui(12.)).height + 18. + 20. + 36. + 24.;
    let r = frame(owner, inner, height, kind, ex, false);
    let h = run::window(a.clone(), title, kind, ex, r, owner);
    sys::attribute(h, 20, look().dark as i32);
    super::brand(h);
    a.kit.attach(h, &a);
    a.field.select_all();
    a.kit.set_focus(Some(FIELD));
    modal(owner, h, || a.over.get());
    a.kit.closed.set(true);
    a.answer.borrow_mut().take()
}
