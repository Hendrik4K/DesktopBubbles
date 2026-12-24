//! Rechtsklickmenü im Aussehen des Originals (WPF, Windows-Thema) und Kurzhinweise.
use super::look::{Tween, now};
use crate::core::spring::ease;
use crate::win::access::{self, Deed, Id, Part, Role, Source};
use crate::win::gfx::{Align, BLACK, Font, Paint, Rect, Rgba, Shape, Surface, Text};
use crate::win::run::{self, Window};
use crate::win::sys;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::Accessibility::{UIA_CONTROLTYPE_ID, UIA_MenuControlTypeId};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Ebenenfenster ohne Rahmen und Taskleisteneintrag
pub fn layered(handler: Rc<dyn Window>, title: &str, ex: WINDOW_EX_STYLE) -> HWND {
    run::window(handler, title, WS_POPUP, WS_EX_LAYERED | WS_EX_TOOLWINDOW | ex, (-32000, -32000, 1, 1), None)
}

#[derive(Default)]
pub struct Item {
    pub text: String,
    pub checked: bool,
    pub tip: String,
    pub action: Option<Box<dyn FnOnce()>>,
    pub sub: Vec<Item>,
    pub line: bool,
}
pub fn item(text: String, action: impl FnOnce() + 'static) -> Item {
    Item { text, action: Some(Box::new(action)), ..Default::default() }
}
pub fn line() -> Item {
    Item { line: true, ..Default::default() }
}

const ROW: f64 = 22.;
const PAD: f64 = 4.;
struct Row {
    text: String,
    checked: bool,
    tip: String,
    line: bool,
    sub: bool,
    y: f64,
    h: f64,
}
struct Level {
    window: HWND,
    path: Vec<usize>,
    rows: Vec<Row>,
    chosen: Cell<Option<usize>>,
    /// Bildschirmlage ohne Schatten
    at: Rect,
    size: (f64, f64),
    menu: std::rc::Weak<Menu>,
}
struct Menu {
    items: RefCell<Vec<Item>>,
    levels: RefCell<Vec<Rc<Level>>>,
    scale: f64,
    fade: Cell<Tween>,
    picked: RefCell<Option<Vec<usize>>>,
    over: Cell<bool>,
    armed: Cell<bool>,
    hint: Cell<u64>,
    /// Letzte Mausposition. Windows meldet Bewegungen auch bei ruhender Maus, etwa wenn ein Fenster aufgeht.
    seen: Cell<(i32, i32)>,
}
thread_local! {
    static OPEN: Cell<u32> = const { Cell::new(0) };
    static CURRENT: RefCell<Option<std::rc::Weak<Menu>>> = const { RefCell::new(None) };
}
// ---- Zugänge für Prüfläufe
fn current() -> Option<Rc<Menu>> {
    CURRENT.with(|c| c.borrow().as_ref().and_then(std::rc::Weak::upgrade))
}
/// Fenster des offenen Menüs, das oberste zuerst
pub fn windows() -> Vec<HWND> {
    current().map(|m| m.levels.borrow().iter().map(|l| l.window).collect()).unwrap_or_default()
}
pub fn key(h: HWND, vk: VIRTUAL_KEY) {
    unsafe {
        SendMessageW(h, WM_KEYDOWN, Some(WPARAM(vk.0 as usize)), Some(LPARAM(0)));
    }
}
pub fn pictures() -> Vec<crate::win::gfx::Pixels> {
    current().map(|m| m.levels.borrow().iter().map(|l| m.render(l).pixels()).collect()).unwrap_or_default()
}
pub fn dismiss() {
    if let Some(m) = current() {
        m.over.set(true);
    }
}
pub fn is_open() -> bool {
    OPEN.with(Cell::get) > 0
}
fn find<'a>(items: &'a [Item], path: &[usize]) -> &'a [Item] {
    path.iter().fold(items, |i, k| &i[*k].sub)
}
impl Menu {
    fn open_level(self: &Rc<Self>, path: Vec<usize>, x: f64, y: f64, flip: Option<f64>) {
        let mut top = PAD - 1.;
        let mut widest = 0f64;
        let rows: Vec<Row> = find(&self.items.borrow(), &path)
            .iter()
            .map(|i| {
                let h = if i.line { 1. } else { ROW };
                let row = Row { text: i.text.clone(), checked: i.checked, tip: i.tip.clone(), line: i.line, sub: !i.sub.is_empty(), y: top, h };
                top += h;
                widest = widest.max(Text::line(&i.text, Font::ui(12.)).width);
                row
            })
            .collect();
        let size = ((widest + 85. + PAD * 2.).ceil(), top + PAD - 1.);
        let (w, h) = (size.0 * self.scale, size.1 * self.scale);
        let work = sys::monitor_at(x, y).work;
        let mut at = Rect::new(x, y, w, h);
        if at.right() > work.right() {
            at.x = flip.map_or(work.right() - w, |f| f - w).max(work.x);
        }
        if at.bottom() > work.bottom() {
            at.y = if path.is_empty() { (y - h).max(work.y) } else { work.bottom() - h };
        }
        let window = layered(self.clone(), "", WS_EX_TOPMOST);
        self.levels.borrow_mut().push(Rc::new(Level { window, path, rows, chosen: Cell::new(None), at, size, menu: Rc::downgrade(self) }));
        self.fade.set(Tween::new(0., 1., 120., ease::linear));
        let me = self.clone();
        self.paint_last();
        unsafe {
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        }
        self.notice();
        run::animate(move || {
            me.paint_last();
            !me.over.get() && !me.fade.get().done()
        });
    }
    fn paint_last(&self) {
        let last = self.levels.borrow().last().cloned();
        if let Some(l) = last {
            self.paint(&l, self.fade.get().value());
        }
    }
    fn paint(&self, l: &Level, opacity: f64) {
        self.render(l).present(l.window, l.at.x.round() as i32, l.at.y.round() as i32, opacity);
    }
    fn render(&self, l: &Level) -> Surface {
        let shadow = 5.;
        let (w, h) = l.size;
        let s = Surface::new(((w + shadow) * self.scale).ceil() as i32, ((h + shadow) * self.scale).ceil() as i32);
        s.draw(self.scale, true, |c| {
            for i in 0..5 {
                let d = i as f64;
                c.fill(Rect::new(shadow + d, shadow + d, w - 2. * d + d.min(0.), h - 2. * d), 5. - d * 0.8, &Rgba { a: 20, r: 0, g: 0, b: 0 }.into());
            }
            let sub = !l.path.is_empty();
            let (back, edge) = if sub { (0xFFF0F0F0, 0xFF999999) } else { (0xFFF5F5F5, 0xFF959595) };
            c.border(Rect::new(0., 0., w, h), 0., 1., &Rgba::argb(back).into(), &Rgba::argb(edge).into());
            if sub {
                c.fill(Rect::new(31., 3., 1., h - 6.), 0., &Rgba::argb(0xFFA0A0A0).into());
            } else {
                c.fill(Rect::new(3., 3., 28., h - 6.), 2., &Rgba::argb(0xFFF1F1F1).into());
                c.fill(Rect::new(31., 3., 1., h - 6.), 0., &Rgba::argb(0xFFE2E3E3).into());
                c.fill(Rect::new(32., 3., 1., h - 6.), 0., &Rgba::argb(0xFFFFFFFF).into());
            }
            for (i, row) in l.rows.iter().enumerate() {
                let r = Rect::new(PAD, row.y + 1., w - 2. * PAD, row.h);
                if row.line {
                    c.fill(Rect::new(r.x + 30., r.y, r.width - 30., 1.), 0., &Rgba::argb(0xFFD7D7D7).into());
                    continue;
                }
                if l.chosen.get() == Some(i) {
                    let fill = if row.sub { Paint::NONE } else { Rgba::argb(0x3D26A0DA).into() };
                    c.border(r, 0., 1., &fill, &Rgba::argb(0xFF26A0DA).into());
                }
                let ink = Rgba::argb(0xFF212121);
                if row.checked {
                    let b = Rect::new(r.x - 1., r.y, 22., 22.);
                    c.border(b, 0., 1., &Rgba::argb(0x3D26A0DA).into(), &Rgba::argb(0xFF26A0DA).into());
                    let check = tick();
                    c.moved(b.x + 6., b.y + 5.5, || c.fill_shape(&check, &ink.into(), Rect::default()));
                }
                c.label(&row.text, Font::ui(12.), Rect::new(r.x + 35., r.y, w, r.height), Align::Left, BLACK);
                if row.sub {
                    let x = r.right() - 10.;
                    let y = r.y + 7.5;
                    c.fill_shape(&Shape::polyline(&[(x, y), (x + 4., y + 3.5), (x, y + 7.)], true), &ink.into(), Rect::default());
                }
            }
        });
        s
    }
    fn hit(&self, x: f64, y: f64) -> Option<(usize, Option<usize>)> {
        let levels = self.levels.borrow();
        for (n, l) in levels.iter().enumerate().rev() {
            if l.at.contains(x, y) {
                let at = (y - l.at.y) / self.scale;
                return Some((n, l.rows.iter().position(|r| !r.line && at >= r.y + 1. && at < r.y + 1. + r.h)));
            }
        }
        None
    }
    fn choose(self: &Rc<Self>, level: usize, row: Option<usize>, open: bool) {
        let l = self.levels.borrow()[level].clone();
        if l.chosen.get() == row && !open {
            return;
        }
        let changed = l.chosen.replace(row) != row;
        if changed || self.levels.borrow().len() > level + 1 && !open {
            while self.levels.borrow().len() > level + 1 {
                let gone = self.levels.borrow_mut().pop();
                if let Some(g) = gone {
                    unsafe {
                        let _ = DestroyWindow(g.window);
                    }
                }
            }
            self.paint(&l, 1.);
            self.notice();
        }
        run::cancel(self.hint.replace(0));
        tip::hide();
        let Some(i) = row else { return };
        if l.rows[i].sub && self.levels.borrow().len() == level + 1 {
            let me = self.clone();
            let show = move || {
                if me.over.get() || me.levels.borrow().get(level).is_none_or(|x| x.chosen.get() != row) || me.levels.borrow().len() > level + 1 {
                    return;
                }
                let mut path = l.path.clone();
                path.push(i);
                let (x, y) = (l.at.right() - (PAD + 2.) * me.scale + 2. * me.scale, l.at.y + (l.rows[i].y - 3.) * me.scale);
                me.open_level(path, x, y, Some(l.at.x + PAD * me.scale));
                if open {
                    let n = me.levels.borrow().len() - 1;
                    me.choose(n, Some(0), false);
                }
            };
            if open { show() } else { self.hint.set(run::after(400., show)) }
        } else if !l.rows[i].tip.is_empty() {
            tip::show_soon(&l.rows[i].tip);
        }
    }
    fn notice(&self) {
        let last = self.levels.borrow().last().cloned();
        if let Some(l) = last {
            access::notice(l);
        }
    }
    fn commit(&self) {
        let picked = {
            let levels = self.levels.borrow();
            let l = &levels[levels.len() - 1];
            l.chosen.get().filter(|i| !l.rows[*i].sub).map(|i| {
                let mut p = l.path.clone();
                p.push(i);
                p
            })
        };
        if picked.is_some() {
            *self.picked.borrow_mut() = picked;
            self.over.set(true);
        }
    }
    fn step(self: &Rc<Self>, by: isize) {
        let n = self.levels.borrow().len() - 1;
        let l = self.levels.borrow()[n].clone();
        let count = l.rows.len() as isize;
        let mut at = l.chosen.get().map_or(if by > 0 { -1 } else { count }, |c| c as isize);
        for _ in 0..count {
            at = (at + by).rem_euclid(count);
            if !l.rows[at as usize].line {
                break;
            }
        }
        self.choose(n, Some(at as usize), false);
    }
}
fn tick() -> Shape {
    Shape::polyline(&[(10., 1.2), (4.7, 9.1), (4.5, 9.1), (0., 5.2), (1.3, 3.5), (4.3, 6.1), (8.3, 0.)], true)
}
const ENTRY: &str = "eintrag";
impl Level {
    fn place(&self) -> Option<(Rc<Menu>, usize)> {
        let m = self.menu.upgrade()?;
        let n = m.levels.borrow().iter().position(|l| l.window == self.window)?;
        Some((m, n))
    }
}
impl Source for Level {
    fn window(&self) -> HWND {
        self.window
    }
    fn kind(&self) -> UIA_CONTROLTYPE_ID {
        UIA_MenuControlTypeId
    }
    fn active(&self) -> bool {
        self.place().is_some_and(|(m, n)| n + 1 == m.levels.borrow().len())
    }
    fn parts(&self) -> Vec<Part> {
        let Some((m, n)) = self.place() else { return vec![] };
        let open = m.levels.borrow().get(n + 1).and_then(|l| l.path.last().copied());
        let k = m.scale;
        let rows = self.rows.iter().enumerate().filter(|(_, r)| !r.line);
        rows.map(|(i, r)| Part {
            id: (ENTRY, i),
            parent: None,
            role: Role::Menu { checked: r.checked, sub: r.sub.then_some(open == Some(i)) },
            name: r.text.clone(),
            help: r.tip.clone(),
            r: Rect::new(self.at.x + PAD * k, self.at.y + (r.y + 1.) * k, (self.size.0 - 2. * PAD) * k, r.h * k),
            hidden: false,
            enabled: true,
            focus: true,
        })
        .collect()
    }
    fn focused(&self) -> Option<Id> {
        self.chosen.get().map(|i| (ENTRY, i))
    }
    fn aim(self: Rc<Self>, id: Id) {
        if let Some((m, n)) = self.place() {
            m.choose(n, Some(id.1), false);
        }
    }
    fn perform(self: Rc<Self>, id: Id, deed: Deed) {
        run::post(move || {
            let Some((m, n)) = self.place() else { return };
            let sub = self.rows.get(id.1).is_some_and(|r| r.sub);
            m.choose(n, if deed == Deed::Expand(false) { None } else { Some(id.1) }, sub && deed != Deed::Expand(false));
            if deed == Deed::Press && !sub {
                m.commit();
            }
        });
    }
}
impl Window for Menu {
    fn source(self: Rc<Self>, h: HWND) -> Option<Rc<dyn Source>> {
        let l = self.levels.borrow().iter().find(|l| l.window == h).cloned();
        l.map(|l| l as Rc<dyn Source>)
    }
    fn message(self: Rc<Self>, _: HWND, message: u32, wp: WPARAM, _: LPARAM) -> Option<LRESULT> {
        match message {
            WM_MOUSEACTIVATE => return Some(LRESULT(MA_NOACTIVATE as isize)),
            WM_SETCURSOR => unsafe {
                SetCursor(LoadCursorW(None, IDC_ARROW).ok());
                return Some(LRESULT(1));
            },
            WM_MOUSEMOVE => {
                let (x, y) = sys::cursor();
                // Ohne echte Bewegung bleibt die Auswahl der Tastatur stehen.
                if self.seen.replace((x, y)) == (x, y) {
                    return Some(LRESULT(0));
                }
                match self.hit(x as f64, y as f64) {
                    Some((level, row)) => self.choose(level, row, false),
                    None => {
                        let last = self.levels.borrow().last().cloned();
                        if let Some(l) = last.filter(|l| l.chosen.get().is_some_and(|i| !l.rows[i].sub)) {
                            l.chosen.set(None);
                            self.paint(&l, 1.);
                        }
                    }
                }
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
                let (x, y) = sys::cursor();
                self.armed.set(true);
                if self.hit(x as f64, y as f64).is_none() {
                    self.over.set(true);
                }
            }
            WM_LBUTTONUP | WM_RBUTTONUP if self.armed.get() || message == WM_LBUTTONUP => {
                let (x, y) = sys::cursor();
                if let Some((level, Some(row))) = self.hit(x as f64, y as f64) {
                    if self.levels.borrow()[level].rows[row].sub {
                        self.choose(level, Some(row), true);
                    } else {
                        self.choose(level, Some(row), false);
                        self.commit();
                    }
                }
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => match VIRTUAL_KEY(wp.0 as u16) {
                VK_ESCAPE | VK_LEFT if self.levels.borrow().len() > 1 => {
                    let n = self.levels.borrow().len() - 2;
                    let row = self.levels.borrow()[n].chosen.replace(None);
                    self.choose(n, row, false);
                }
                VK_ESCAPE | VK_MENU | VK_F10 => self.over.set(true),
                VK_DOWN | VK_TAB => self.step(1),
                VK_UP => self.step(-1),
                VK_RETURN | VK_SPACE | VK_RIGHT => {
                    let n = self.levels.borrow().len() - 1;
                    let row = self.levels.borrow()[n].chosen.get();
                    if let Some(i) = row {
                        if self.levels.borrow()[n].rows[i].sub {
                            self.choose(n, row, true);
                        } else if wp.0 as u16 != VK_RIGHT.0 {
                            self.commit();
                        }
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
/// Zeigt das Menü am Mauszeiger, wartet auf die Wahl und führt sie aus.
pub fn show(items: Vec<Item>) {
    let (x, y) = sys::cursor();
    show_at(items, x as f64, y as f64)
}
pub fn show_at(items: Vec<Item>, x: f64, y: f64) {
    if is_open() || items.is_empty() {
        return;
    }
    tip::hide();
    OPEN.with(|o| o.set(o.get() + 1));
    let before = unsafe { GetForegroundWindow() };
    let menu = Rc::new(Menu { items: RefCell::new(items), levels: RefCell::default(), scale: sys::monitor_scale(&sys::monitor_at(x, y)), fade: Cell::new(Tween::still(1.)), picked: RefCell::default(), over: Cell::new(false), armed: Cell::new(false), hint: Cell::new(0), seen: Cell::new(sys::cursor()) });
    CURRENT.with(|c| *c.borrow_mut() = Some(Rc::downgrade(&menu)));
    menu.open_level(vec![], x, y, None);
    let root = menu.levels.borrow()[0].window;
    unsafe {
        let _ = SetForegroundWindow(root);
        let _ = SetFocus(Some(root));
        SetCapture(root);
    }
    run::pump(|| menu.over.get());
    run::cancel(menu.hint.replace(0));
    tip::hide();
    unsafe {
        let _ = ReleaseCapture();
        if GetForegroundWindow() == root && !before.is_invalid() {
            let _ = SetForegroundWindow(before);
        }
    }
    let levels = std::mem::take(&mut *menu.levels.borrow_mut());
    for l in levels.iter().rev() {
        unsafe {
            let _ = DestroyWindow(l.window);
        }
    }
    OPEN.with(|o| o.set(o.get() - 1));
    let picked = menu.picked.borrow_mut().take();
    let action = picked.and_then(|path| {
        let mut items = menu.items.borrow_mut();
        let (last, head) = path.split_last()?;
        let list = head.iter().fold(&mut *items, |i, k| &mut i[*k].sub);
        list[*last].action.take()
    });
    if let Some(f) = action {
        f();
    }
}

/// Kurzhinweise: nach einer Sekunde ruhiger Maus, unter dem Zeiger
pub mod tip {
    use super::*;
    struct Tip;
    impl Window for Tip {
        fn message(self: Rc<Self>, _: HWND, message: u32, _: WPARAM, _: LPARAM) -> Option<LRESULT> {
            (message == WM_NCHITTEST).then_some(LRESULT(HTTRANSPARENT as isize))
        }
    }
    #[derive(Default)]
    struct State {
        window: HWND,
        text: String,
        timer: u64,
        closed: f64,
    }
    thread_local! {
        static STATE: RefCell<State> = RefCell::default();
    }
    /// Vom Fenster bei jeder Mausbewegung mit dem Text unter dem Zeiger gerufen; leer blendet aus.
    pub fn track(text: &str) {
        let same = STATE.with(|s| s.borrow().text == text);
        if same {
            return;
        }
        hide();
        if !text.is_empty() && !is_open() {
            show_soon(text);
        }
    }
    pub fn show_soon(text: &str) {
        let text = text.to_string();
        STATE.with(|s| s.borrow_mut().text = text.clone());
        // Kurz nach einem anderen Hinweis erscheint der nächste sofort.
        let wait = STATE.with(|s| if now() - s.borrow().closed < 0.1 { 1. } else { 1000. });
        let timer = run::after(wait, move || open(&text));
        STATE.with(|s| s.borrow_mut().timer = timer);
    }
    pub fn hide() {
        let (window, timer) = STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.text.clear();
            (std::mem::take(&mut s.window), std::mem::take(&mut s.timer))
        });
        run::cancel(timer);
        if !window.is_invalid() {
            STATE.with(|s| s.borrow_mut().closed = now());
            unsafe {
                let _ = DestroyWindow(window);
            }
        }
    }
    fn open(text: &str) {
        let (x, y) = sys::cursor();
        let monitor = sys::monitor_at(x as f64, y as f64);
        let scale = sys::monitor_scale(&monitor);
        let t = Text::new(text, Font::ui(12.), 640.);
        let (w, h) = (t.width.ceil() + 14., t.height.ceil() + 10.);
        let s = Surface::new((w * scale).ceil() as i32, (h * scale).ceil() as i32);
        s.draw(scale, true, |c| {
            c.border(Rect::new(0., 0., w, h), 0., 1., &Rgba::argb(0xFFF1F2F7).into(), &Rgba::argb(0xFF767676).into());
            c.text(&t, 7., 5., Rgba::argb(0xFF575757));
        });
        let (px, py) = ((x as f64).min(monitor.full.right() - w * scale), y as f64 + 19. * scale);
        let py = if py + h * scale > monitor.full.bottom() { y as f64 - h * scale - 4. } else { py };
        let window = layered(Rc::new(Tip), "", WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT);
        s.present(window, px.max(monitor.full.x) as i32, py as i32, 1.);
        unsafe {
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        }
        STATE.with(|s| s.borrow_mut().window = window);
    }
}
pub fn to_client(h: HWND, x: i32, y: i32) -> (f64, f64) {
    let mut p = windows::Win32::Foundation::POINT { x, y };
    unsafe {
        let _ = ScreenToClient(h, &mut p);
    }
    (p.x as f64, p.y as f64)
}
