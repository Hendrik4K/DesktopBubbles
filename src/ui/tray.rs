//! Symbol im Infobereich und sein Menü: tanzende Versionszeile, zitterndes „Beenden“, Suche nach Updates.
use super::look::{look, now};
use super::menu::tip;
use crate::app::{REPOSITORY, VERSION, app};
use crate::core::loc::t;
use crate::core::spring::ease;
use crate::core::text::wide;
use crate::infra::log;
use crate::win::access::{self, Deed, Id, Part, Role, Source};
use crate::win::gfx::{Align, Canvas, Font, Paint, Rect, Rgba, Shape, Surface, Text};
use crate::win::net;
use crate::win::run::{self, Window};
use crate::win::{shell, sys};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, BitBlt, EndPaint, GetDC, PAINTSTRUCT, ReleaseDC, SRCCOPY};
use windows::Win32::UI::Accessibility::{UIA_CONTROLTYPE_ID, UIA_MenuControlTypeId};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CALL: u32 = WM_APP + 1;
const WIDTH: f64 = 268.;
const EDGE: f64 = 48.;
const DANGER: Rgba = Rgba::argb(0xFFCE2C46);
const GREEN: Rgba = Rgba::argb(0xFF24A65C);
const AMBER: Rgba = Rgba::argb(0xFFD27C14);
const OUT: f64 = 0.17;
const IN: f64 = 0.23;
const GLOW: f64 = 1.1;

// ---------------------------------------------------------------- Buchstaben
#[derive(Clone, Copy, PartialEq)]
pub enum Style {
    Dance,
    Shake,
}
fn seed(i: usize, salt: u32) -> f64 {
    ((i as f64 * 12.9898 + salt as f64 * 78.233).sin() * 43758.5453).abs() % 1.
}
/// Schwillt beim Überfahren schnell an und klingt danach weich ab.
pub struct Letters {
    style: Style,
    level: Cell<f64>,
    last: Cell<f64>,
}
impl Letters {
    pub fn new(style: Style) -> Self {
        Self { style, level: Cell::new(0.), last: Cell::new(0.) }
    }
    pub fn step(&self, hovered: bool) {
        let t = now();
        let dt = (t - self.last.replace(t)).clamp(0., 0.05);
        let l = self.level.get();
        self.level.set(if hovered { (l + dt / 0.18).min(1.) } else { (l - dt / 0.6).max(0.) });
    }
    pub fn active(&self) -> bool {
        self.level.get() > 0.
    }
    fn offset(&self, i: usize, t: f64, a: f64) -> (f64, f64) {
        let n = i as f64;
        if self.style == Style::Dance {
            return (0.3 * (t * 5.1 + n * 0.9).sin() * a, -1.3 * (t * 8.2 + n * 0.62).sin() * a);
        }
        let strength = (0.55 + 0.9 * seed(i, 1)) * 0.5 * a;
        let u = (t + seed(i, 3) * 0.4) * (0.75 + 0.5 * seed(i, 2));
        (((u * 53. + n * 3.1).sin() * 0.8 + (u * 79. + n * 1.7).sin() * 0.45) * strength, ((u * 61. + n * 2.3).sin() * 0.7 + (u * 97. + n * 4.1).sin() * 0.35) * strength)
    }
    /// Jeder Buchstabe an seinem festen Platz plus Ausschlag, als Umriss, damit er weich anschwellen kann.
    pub fn draw(&self, c: &Canvas, text: &str, font: Font, color: Rgba, area: Rect) {
        if color.a == 0 {
            return;
        }
        let line = Text::line(text, font);
        let (level, t) = (self.level.get(), now());
        let a = level * level * (3. - 2. * level);
        let top = area.y + (area.height - line.height) / 2.;
        let base = top + line.height * 0.811; // Grundlinie von Segoe UI
        let mut at = 0;
        for (i, letter) in text.chars().enumerate() {
            let x = area.x + line.caret(at).0;
            at += letter.len_utf16();
            let width = line.caret(at).0 + area.x - x;
            if letter == ' ' || x > area.right() {
                continue;
            }
            let Some(shape) = Shape::letter(letter, font) else { continue };
            let (dx, dy) = if a > 0. { self.offset(i, t, a) } else { (0., 0.) };
            let swell = a * (0.75 + 0.5 * seed(i, 5));
            let k = 1. + 0.07 * swell;
            c.moved(x + dx, base + dy, || {
                c.scaled(k, k, width / 2., top + line.height / 2. - base, || {
                    c.fill_shape(&shape, &color.into(), Rect::default());
                    if swell > 0. {
                        c.stroke_shape(&shape, 0.75 * swell, color);
                    }
                })
            });
        }
    }
}

// ---------------------------------------------------------------- Menü
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Row {
    Head,
    Settings,
    Repository,
    Reconnect,
    Exit,
}
const ROWS: [(Row, f64, f64); 5] = [(Row::Head, 2., EDGE), (Row::Settings, 56., 34.), (Row::Repository, 90., 34.), (Row::Reconnect, 124., 34.), (Row::Exit, 164., EDGE - 4.)];
const HEIGHT: f64 = 210.;
#[derive(Clone)]
struct Line {
    text: String,
    color: Rgba,
}
pub struct Menu {
    pub window: Cell<HWND>,
    scale: f64,
    pub hover: Cell<Option<Row>>,
    /// Letzte Mausposition, siehe menu.rs
    seen: Cell<(i32, i32)>,
    pressed: Cell<Option<Row>>,
    pub button: Cell<bool>,
    pub over: Cell<bool>,
    chosen: Cell<Option<Row>>,
    line: RefCell<Line>,
    old: RefCell<Line>,
    slide: Cell<f64>,
    glow: Cell<f64>,
    pub page: RefCell<Option<String>>,
    pub checking: Cell<bool>,
    /// Geklickte Release-Seite; geöffnet wird sie, sobald das Menü zu ist.
    pub opened: RefCell<Option<String>>,
    pub searches: Cell<u32>,
    dance: Letters,
    shake: Letters,
    moving: Cell<bool>,
    logo: Rc<crate::win::gfx::Icon>,
}
fn home() -> Line {
    Line { text: format!("DesktopBubbles {VERSION}"), color: opaque(look().ink) }
}
fn opaque(c: Rgba) -> Rgba {
    Rgba { a: 255, ..c }
}
impl Menu {
    pub fn new(scale: f64) -> Rc<Self> {
        let m = Rc::new(Self {
            window: Cell::default(),
            scale,
            hover: Cell::new(None),
            seen: Cell::new(sys::cursor()),
            pressed: Cell::new(None),
            button: Cell::new(false),
            over: Cell::new(false),
            chosen: Cell::new(None),
            line: RefCell::new(home()),
            old: RefCell::new(home()),
            slide: Cell::new(-10.),
            glow: Cell::new(-10.),
            page: RefCell::default(),
            checking: Cell::new(false),
            opened: RefCell::default(),
            searches: Cell::new(0),
            dance: Letters::new(Style::Dance),
            shake: Letters::new(Style::Shake),
            moving: Cell::new(false),
            logo: super::logo(),
        });
        let h = run::window(m.clone(), "", WS_POPUP, WS_EX_TOOLWINDOW | WS_EX_TOPMOST, (0, 0, (WIDTH * scale) as i32, (HEIGHT * scale) as i32), None);
        sys::attribute(h, 33, 2);
        sys::attribute(h, 20, look().dark as i32);
        m.window.set(h);
        m
    }
    pub fn button_rect(&self) -> Rect {
        Rect::new(WIDTH - 1. - 42., 2. + (EDGE - 1. - 28.) / 2., 28., 28.)
    }
    fn animating(&self) -> bool {
        let t = now();
        t - self.slide.get() < OUT + IN || t - self.glow.get() < GLOW || self.dance.active() || self.shake.active() || matches!(self.hover.get(), Some(Row::Head | Row::Exit))
    }
    pub fn draw(&self) -> Surface {
        let l = look();
        let s = Surface::new((WIDTH * self.scale) as i32, (HEIGHT * self.scale) as i32);
        let (surface, text, line) = (opaque(l.surface), opaque(l.ink), opaque(l.line));
        let w = WIDTH - 1.;
        let font = Font::ui(9.5 * 96. / 72.);
        s.draw(self.scale, true, |c| {
            let all = Rect::new(0., 0., WIDTH, HEIGHT);
            // Schräger Verlauf über das ganze Menü, wie GDI+ ihn auf Rechtecke legt
            c.fill(all, 0., &Paint::linear((0., 0.), (1., 1.), &[(0., surface), (1., surface.mix(text, 0.04))]));
            for (row, y, h) in ROWS {
                let r = Rect::new(0., y, w, h);
                match row {
                    Row::Head => self.head(c, r, line, font),
                    Row::Exit => {
                        c.fill(Rect::new(14., y, w - 28., 1.), 0., &line.into());
                        door(c, 20., y + (h - 16.) / 2. + 1.);
                        self.shake.draw(c, &self.caption(row), font, DANGER, Rect::new(44., y + 1., w - 60., h - 1.));
                    }
                    _ => {
                        if self.hover.get() == Some(row) {
                            c.fill(Rect::new(6., y + 1., w - 12., h - 2.), 8., &Rgba { a: 150, ..l.hover }.into());
                        }
                        c.label(&self.caption(row), font, Rect::new(20., y, w - 36., h), Align::Left, text);
                    }
                }
            }
        });
        s
    }
    fn caption(&self, row: Row) -> String {
        match row {
            Row::Head => self.line.borrow().text.clone(),
            Row::Settings => t("Einstellungen öffnen", "Open settings"),
            Row::Repository => t("Zum Repository", "Open repository"),
            Row::Reconnect => t("Desktop-Verbindung erneuern", "Reconnect desktop"),
            Row::Exit => t("Beenden", "Quit"),
        }
    }
    fn head(&self, c: &Canvas, r: Rect, line: Rgba, font: Font) {
        c.fill(Rect::new(14., r.bottom() - 1., r.width - 28., 1.), 0., &line.into());
        c.icon_fine(&self.logo, Rect::new(14., r.y + (r.height - 26.) / 2., 26., 26.));
        let page = self.page.borrow().is_some();
        let area = Rect::new(48., r.y, r.width - if page { 98. } else { 62. }, r.height - 1.);
        c.clip(area, || {
            let s = now() - self.slide.get();
            if s < OUT {
                let k = ease::cubic_out(s / OUT);
                let l = self.old.borrow();
                self.dance.draw(c, &l.text, font, l.color.fade(1. - k), area.shift(-24. * k, 0.));
            } else {
                let k = if s < OUT + IN { ease::cubic_out((s - OUT) / IN) } else { 1. };
                let l = self.line.borrow();
                let u = (now() - self.glow.get()) / GLOW;
                let glow = if (0. ..1.).contains(&u) { (u * std::f64::consts::PI).sin().powi(2) } else { 0. };
                self.dance.draw(c, &l.text, font, l.color.mix(GREEN, glow).fade(k), area.shift(24. * (1. - k), 0.));
            }
        });
        if page {
            let b = self.button_rect();
            c.fill(b, 9., &Rgba { a: 60, ..AMBER }.into());
            c.label("\u{E896}", Font::icon(11. * 96. / 72.), b, Align::Center, AMBER);
        }
    }
    fn refresh(&self) {
        let h = self.window.get();
        if h.is_invalid() {
            return;
        }
        let s = self.draw();
        unsafe {
            let dc = GetDC(Some(h));
            let _ = BitBlt(dc, 0, 0, s.width, s.height, Some(s.dc), 0, 0, SRCCOPY);
            ReleaseDC(Some(h), dc);
        }
    }
    fn wake(self: &Rc<Self>) {
        if self.moving.replace(true) {
            return;
        }
        let me = self.clone();
        run::animate(move || {
            if me.over.get() {
                return false;
            }
            me.dance.step(me.hover.get() == Some(Row::Head));
            me.shake.step(me.hover.get() == Some(Row::Exit));
            me.refresh();
            me.moving.set(me.animating());
            me.moving.get()
        });
    }
    fn slide_to(self: &Rc<Self>, text: String, color: Rgba) {
        *self.old.borrow_mut() = self.line.replace(Line { text, color });
        self.slide.set(now());
        self.wake();
        access::notice(self.clone());
    }
    /// Sucht nach einer neueren Ausgabe; das Menü bleibt dabei offen.
    fn check(self: &Rc<Self>) {
        self.searches.set(self.searches.get() + 1);
        if self.checking.replace(true) {
            return;
        }
        self.page.borrow_mut().take();
        self.slide_to(t("Suche nach Updates …", "Checking for updates …"), opaque(look().ink));
        thread_local! {
            static ASKING: RefCell<Option<Rc<Menu>>> = const { RefCell::new(None) };
        }
        ASKING.with(|a| *a.borrow_mut() = Some(self.clone()));
        run::after(400., || {
            let _ = std::thread::Builder::new().name("Update".into()).stack_size(256 * 1024).spawn(|| {
                let found = net::latest();
                run::remote(move || {
                    if let Some(m) = ASKING.with(|a| a.borrow_mut().take()) {
                        m.answer(found);
                    }
                });
            });
        });
    }
    pub fn answer(self: &Rc<Self>, found: Option<(net::Version, String)>) {
        match found {
            None => {
                self.slide_to(t("Prüfung nicht möglich (offline?)", "Check not possible (offline?)"), opaque(look().muted));
                let me = self.clone();
                run::after(2400., move || {
                    let h = home();
                    me.slide_to(h.text, h.color);
                    me.checking.set(false);
                });
            }
            Some((v, page)) if net::newer(v) => {
                *self.page.borrow_mut() = Some(page);
                self.slide_to(tr!("DesktopBubbles {} verfügbar", "DesktopBubbles {} available", net::date_version(v)), AMBER);
                self.checking.set(false);
            }
            Some(_) => {
                let h = home();
                self.slide_to(h.text, h.color);
                let me = self.clone();
                run::after((OUT + IN) * 1000., move || {
                    me.glow.set(now());
                    me.wake();
                    me.checking.set(false);
                });
            }
        }
    }
    fn at(&self) -> Option<(Row, f64, f64)> {
        let (x, y) = sys::cursor();
        let b = sys::bounds(self.window.get());
        if !b.contains(x as f64, y as f64) {
            return None;
        }
        let (x, y) = ((x as f64 - b.x) / self.scale, (y as f64 - b.y) / self.scale);
        ROWS.iter().find(|r| y >= r.1 && y < r.1 + r.2).map(|r| (r.0, x, y))
    }
    fn hover(self: &Rc<Self>, row: Option<Row>) {
        if self.hover.replace(row) != row {
            tip::track(&if row == Some(Row::Head) { t("Klicken: nach Updates suchen", "Click: check for updates") } else { String::new() });
            self.refresh();
            self.dance.step(false);
            self.shake.step(false);
            self.wake();
            access::notice(self.clone());
        }
    }
    fn pick(self: &Rc<Self>, row: Row, button: bool) {
        if row == Row::Head {
            let page = self.page.borrow().clone();
            match page {
                Some(p) if button => {
                    *self.opened.borrow_mut() = Some(p);
                    self.over.set(true);
                }
                _ => self.check(),
            }
            return;
        }
        self.chosen.set(Some(row));
        self.over.set(true);
    }
}
const LINE: &str = "zeile";
impl Source for Menu {
    fn window(&self) -> HWND {
        self.window.get()
    }
    fn kind(&self) -> UIA_CONTROLTYPE_ID {
        UIA_MenuControlTypeId
    }
    fn parts(&self) -> Vec<Part> {
        let (b, k) = (sys::bounds(self.window.get()), self.scale);
        let part = |(i, (row, y, h)): (usize, &(Row, f64, f64))| Part {
            id: (LINE, i),
            parent: None,
            role: Role::Menu { checked: false, sub: None },
            name: self.caption(*row),
            help: if *row == Row::Head { t("Klicken: nach Updates suchen", "Click: check for updates") } else { String::new() },
            r: Rect::new(b.x, b.y + y * k, b.width, h * k),
            hidden: false,
            enabled: true,
            focus: true,
        };
        ROWS.iter().enumerate().map(part).collect()
    }
    fn focused(&self) -> Option<Id> {
        ROWS.iter().position(|r| self.hover.get() == Some(r.0)).map(|i| (LINE, i))
    }
    fn active(&self) -> bool {
        !self.over.get()
    }
    fn aim(self: Rc<Self>, id: Id) {
        self.hover(ROWS.get(id.1).map(|r| r.0));
    }
    fn perform(self: Rc<Self>, id: Id, _: Deed) {
        if let Some(row) = ROWS.get(id.1).map(|r| r.0) {
            run::post(move || self.pick(row, false));
        }
    }
}
impl Window for Menu {
    fn source(self: Rc<Self>, _: HWND) -> Option<Rc<dyn Source>> {
        Some(self)
    }
    fn message(self: Rc<Self>, h: HWND, message: u32, wp: WPARAM, _: LPARAM) -> Option<LRESULT> {
        match message {
            WM_PAINT => unsafe {
                let mut p = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut p);
                let s = self.draw();
                let _ = BitBlt(dc, 0, 0, s.width, s.height, Some(s.dc), 0, 0, SRCCOPY);
                let _ = EndPaint(h, &p);
            },
            WM_ERASEBKGND => return Some(LRESULT(1)),
            WM_MOUSEMOVE => {
                let now = sys::cursor();
                if self.seen.replace(now) != now {
                    self.hover(self.at().map(|a| a.0));
                }
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_LBUTTONDBLCLK => match self.at() {
                Some((row, x, y)) => {
                    self.pressed.set(Some(row));
                    self.button.set(self.page.borrow().is_some() && self.button_rect().contains(x, y));
                }
                None => self.over.set(true),
            },
            WM_LBUTTONUP | WM_RBUTTONUP => {
                if let Some((row, ..)) = self.at().filter(|a| self.pressed.get() == Some(a.0)) {
                    self.pick(row, self.button.get());
                }
                self.pressed.set(None);
            }
            WM_KEYDOWN => match VIRTUAL_KEY(wp.0 as u16) {
                VK_ESCAPE => self.over.set(true),
                k @ (VK_DOWN | VK_UP | VK_TAB) => {
                    let i = ROWS.iter().position(|r| self.hover.get() == Some(r.0));
                    let next = match (i, k) {
                        (None, VK_UP) => ROWS.len() - 1,
                        (None, _) => 0,
                        (Some(i), VK_UP) => (i + ROWS.len() - 1) % ROWS.len(),
                        (Some(i), _) => (i + 1) % ROWS.len(),
                    };
                    self.hover(Some(ROWS[next].0));
                }
                VK_RETURN | VK_SPACE => {
                    if let Some(row) = self.hover.get() {
                        self.pick(row, false);
                    }
                }
                _ => {}
            },
            WM_ACTIVATE if wp.0 & 0xFFFF == 0 => self.over.set(true),
            WM_CAPTURECHANGED => self.over.set(true),
            _ => return None,
        }
        Some(LRESULT(0))
    }
}
/// Türrahmen, nach rechts offen, mit einem hinauslaufenden Pfeil
fn door(c: &Canvas, x: f64, y: f64) {
    let mid = y + 8.;
    c.stroke_shape(&Shape::polyline(&[(x + 9., y + 1.), (x + 2., y + 1.), (x + 2., y + 15.), (x + 9., y + 15.)], false), 1.6, DANGER);
    c.line((x + 6., mid), (x + 15., mid), 1.6, DANGER);
    c.stroke_shape(&Shape::polyline(&[(x + 12., mid - 3.), (x + 15., mid), (x + 12., mid + 3.)], false), 1.6, DANGER);
}

// ---------------------------------------------------------------- Symbol
pub struct Tray {
    window: Cell<HWND>,
    icon: HICON,
    open: Cell<bool>,
}
thread_local!(static OPENED: RefCell<Option<std::rc::Weak<Menu>>> = const { RefCell::new(None) });
/// Für Prüfläufe: das offene Tray-Menü
pub fn opened() -> Option<HWND> {
    OPENED.with(|o| o.borrow().as_ref().and_then(std::rc::Weak::upgrade)).map(|m| m.window.get())
}
/// Für Prüfläufe: schließt das offene Tray-Menü.
pub fn dismiss() {
    if let Some(m) = OPENED.with(|o| o.borrow().as_ref().and_then(std::rc::Weak::upgrade)) {
        m.over.set(true);
    }
}
impl Tray {
    pub fn new() -> Rc<Self> {
        let tray = Rc::new(Self { window: Cell::default(), icon: super::app_icon(true), open: Cell::new(false) });
        let h = run::window(tray.clone(), "", WS_POPUP, WS_EX_TOOLWINDOW, (0, 0, 0, 0), None);
        tray.window.set(h);
        tray.add();
        tray
    }
    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.window.get(), uID: 1, ..Default::default() }
    }
    /// Auch nach einem Neustart von Explorer
    pub fn add(&self) {
        let mut d = self.data();
        d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        d.uCallbackMessage = CALL;
        d.hIcon = self.icon;
        copy(&mut d.szTip, &format!("DesktopBubbles · {VERSION}"));
        // Steht das Symbol noch, genügt das Auffrischen.
        if !unsafe { Shell_NotifyIconW(NIM_ADD, &d).as_bool() || Shell_NotifyIconW(NIM_MODIFY, &d).as_bool() } {
            log::write("Tray icon could not be added.");
        }
    }
    pub fn balloon(&self, text: &str) {
        let mut d = self.data();
        d.uFlags = NIF_INFO;
        d.dwInfoFlags = NIIF_INFO;
        copy(&mut d.szInfo, text);
        copy(&mut d.szInfoTitle, "DesktopBubbles");
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
        }
    }
    pub fn menu(&self) {
        if self.open.replace(true) {
            return;
        }
        let (x, y) = sys::cursor();
        let monitor = sys::monitor_at(x as f64, y as f64);
        let m = Menu::new(sys::monitor_scale(&monitor));
        let b = sys::bounds(m.window.get());
        let f = monitor.full;
        let mut top = y as f64 - b.height;
        if top < f.y {
            top = y as f64;
        }
        let mut left = x as f64 - b.width;
        if left < f.x {
            left = x as f64;
        }
        let h = m.window.get();
        unsafe {
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), left.min(f.right() - b.width) as i32, top.min(f.bottom() - b.height) as i32, 0, 0, SWP_NOSIZE | SWP_SHOWWINDOW);
            let _ = SetForegroundWindow(h);
            SetCapture(h);
        }
        OPENED.with(|o| *o.borrow_mut() = Some(Rc::downgrade(&m)));
        run::pump(|| m.over.get());
        m.over.set(true);
        tip::hide();
        unsafe {
            let _ = ReleaseCapture();
            let _ = DestroyWindow(h);
        }
        m.window.set(HWND::default());
        self.open.set(false);
        if let Some(page) = m.opened.take() {
            let _ = shell::open(&page);
        }
        let a = app();
        match m.chosen.get() {
            Some(Row::Settings) => a.show_settings(),
            Some(Row::Repository) => {
                if let Err(e) = shell::open(REPOSITORY) {
                    sys::error(&e);
                }
            }
            Some(Row::Reconnect) => a.reconnect(),
            Some(Row::Exit) => a.quit(),
            _ => {}
        }
    }
}
fn copy(into: &mut [u16], text: &str) {
    let w = wide(text);
    let n = w.len().min(into.len()) - 1;
    into[..n].copy_from_slice(&w[..n]);
    into[n] = 0;
}
impl Window for Tray {
    fn message(self: Rc<Self>, _: HWND, message: u32, _: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        if message != CALL {
            return None;
        }
        match lp.0 as u32 & 0xFFFF {
            WM_LBUTTONUP => app().show_settings(),
            WM_RBUTTONUP => self.menu(),
            _ => {}
        }
        Some(LRESULT(0))
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data());
            let _ = DestroyIcon(self.icon);
        }
    }
}
