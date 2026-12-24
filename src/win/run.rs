//! Fenster und Ablauf auf dem Oberflächenfaden: Aufträge, Wecker und Einzelbilder. Ohne laufende Bewegung schläft alles.
use super::access::{self, Source};
use crate::core::text::wide;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

pub trait Window: 'static {
    /// `None` überlässt die Nachricht Windows.
    fn message(self: Rc<Self>, window: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT>;
    /// Was das Fenster einem Bildschirmleser zeigt
    fn source(self: Rc<Self>, _: HWND) -> Option<Rc<dyn Source>> {
        None
    }
}
struct Timer {
    id: u64,
    due: Instant,
    job: Box<dyn FnOnce()>,
}
type Frame = Rc<RefCell<dyn FnMut() -> bool>>;
#[derive(Default)]
struct Run {
    windows: RefCell<HashMap<isize, Rc<dyn Window>>>,
    pending: RefCell<Option<Rc<dyn Window>>>,
    jobs: RefCell<VecDeque<Box<dyn FnOnce()>>>,
    timers: RefCell<Vec<Timer>>,
    frames: RefCell<Vec<(u64, Frame)>>,
    next: Cell<u64>,
    native: Cell<u32>,
    ticking: Cell<bool>,
    quit: Cell<bool>,
    quiet: Cell<u32>,
    owed: Cell<bool>,
}
thread_local! {
    static RUN: Run = Run::default();
}
static HOST: AtomicIsize = AtomicIsize::new(0);
type Remote = Box<dyn FnOnce() + Send>;
static REMOTE: Mutex<Vec<Remote>> = Mutex::new(Vec::new());
const JOBS: u32 = WM_APP + 77;
const CLASS: PCWSTR = w!("DesktopBubbles.Window");

fn host() -> HWND {
    HWND(HOST.load(Ordering::Relaxed) as _)
}
fn next_id() -> u64 {
    RUN.with(|r| {
        r.next.set(r.next.get() + 1);
        r.next.get()
    })
}

struct Host;
impl Window for Host {
    fn message(self: Rc<Self>, _: HWND, message: u32, wp: WPARAM, _: LPARAM) -> Option<LRESULT> {
        if RUN.with(|r| r.quiet.get() > 0) {
            RUN.with(|r| r.owed.set(true));
            return Some(LRESULT(0));
        }
        match message {
            JOBS => drain(),
            WM_TIMER if wp.0 == 1 => fire(),
            WM_TIMER if wp.0 == 2 => tick(),
            _ => return None,
        }
        Some(LRESULT(0))
    }
}

/// Einmal je Prozess vor allem anderen
pub fn start() {
    if !host().is_invalid() {
        return;
    }
    unsafe {
        let class = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, style: CS_DBLCLKS, lpfnWndProc: Some(procedure), hInstance: GetModuleHandleW(None).unwrap_or_default().into(), lpszClassName: CLASS, ..Default::default() };
        RegisterClassExW(&class);
        let h = window(Rc::new(Host), "", WS_POPUP, WINDOW_EX_STYLE(0), (0, 0, 0, 0), Some(HWND_MESSAGE));
        HOST.store(h.0 as isize, Ordering::Relaxed);
    }
}
pub fn window(handler: Rc<dyn Window>, title: &str, style: WINDOW_STYLE, ex: WINDOW_EX_STYLE, r: (i32, i32, i32, i32), parent: Option<HWND>) -> HWND {
    RUN.with(|run| *run.pending.borrow_mut() = Some(handler));
    let title = wide(title);
    let made = unsafe { CreateWindowExW(ex, CLASS, PCWSTR(title.as_ptr()), style, r.0, r.1, r.2, r.3, parent, None, Some(GetModuleHandleW(None).unwrap_or_default().into()), None) };
    RUN.with(|run| run.pending.borrow_mut().take());
    made.unwrap_or_default()
}
extern "system" fn procedure(h: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let handler = RUN.try_with(|run| {
        let mut windows = run.windows.try_borrow_mut().ok()?;
        if let Some(w) = windows.get(&(h.0 as isize)) {
            return Some(w.clone());
        }
        let w = run.pending.borrow_mut().take()?;
        windows.insert(h.0 as isize, w.clone());
        Some(w)
    });
    let handler = handler.ok().flatten();
    let result = match (handler, message) {
        (Some(w), WM_GETOBJECT) => access::answer(h, wp, lp, || w.source(h)),
        (w, _) => w.and_then(|w| w.message(h, message, wp, lp)),
    };
    if message == WM_DESTROY {
        access::gone(h);
    }
    if message == WM_NCDESTROY {
        let gone = RUN.try_with(|run| run.windows.borrow_mut().remove(&(h.0 as isize)));
        drop(gone);
    }
    result.unwrap_or_else(|| unsafe { DefWindowProcW(h, message, wp, lp) })
}

pub fn post(job: impl FnOnce() + 'static) {
    RUN.with(|r| r.jobs.borrow_mut().push_back(Box::new(job)));
    unsafe {
        let _ = PostMessageW(Some(host()), JOBS, WPARAM(0), LPARAM(0));
    }
}
/// Von einem anderen Faden auf den Oberflächenfaden
pub fn remote(job: impl FnOnce() + Send + 'static) {
    REMOTE.lock().unwrap().push(Box::new(job));
    unsafe {
        let _ = PostMessageW(Some(host()), JOBS, WPARAM(0), LPARAM(0));
    }
}
fn drain() {
    let far = std::mem::take(&mut *REMOTE.lock().unwrap());
    for job in far {
        job();
    }
    // Nur was jetzt ansteht: Aufträge, die neue Aufträge stellen, halten die Schleife nicht fest.
    let count = RUN.with(|r| r.jobs.borrow().len());
    for _ in 0..count {
        let job = RUN.with(|r| r.jobs.borrow_mut().pop_front());
        if let Some(job) = job {
            job();
        }
    }
}
pub fn after(milliseconds: f64, job: impl FnOnce() + 'static) -> u64 {
    let id = next_id();
    let due = Instant::now() + Duration::from_secs_f64(milliseconds.max(0.) / 1000.);
    RUN.with(|r| r.timers.borrow_mut().push(Timer { id, due, job: Box::new(job) }));
    arm();
    id
}
/// Hebt einen Wecker oder eine Bewegung auf.
pub fn cancel(id: u64) {
    if id == 0 {
        return;
    }
    let gone = RUN.with(|r| {
        let mut timers = r.timers.borrow_mut();
        let timer = timers.iter().position(|t| t.id == id).map(|i| timers.swap_remove(i));
        let mut frames = r.frames.borrow_mut();
        let frame = frames.iter().position(|f| f.0 == id).map(|i| frames.remove(i));
        (timer, frame)
    });
    if gone.0.is_some() {
        arm();
    }
}
fn arm() {
    let next = RUN.with(|r| r.timers.borrow().iter().map(|t| t.due).min());
    unsafe {
        match next {
            Some(due) => {
                let wait = due.saturating_duration_since(Instant::now()).as_micros().div_ceil(1000).clamp(1, 0x7FFF_FFFE) as u32;
                SetTimer(Some(host()), 1, wait, None);
            }
            None => {
                let _ = KillTimer(Some(host()), 1);
            }
        }
    }
}
fn fire() {
    let now = Instant::now();
    loop {
        let due = RUN.with(|r| {
            let mut timers = r.timers.borrow_mut();
            let i = timers.iter().enumerate().filter(|(_, t)| t.due <= now).min_by_key(|(_, t)| t.due)?.0;
            Some(timers.swap_remove(i))
        });
        match due {
            Some(t) => (t.job)(),
            None => break,
        }
    }
    arm();
}

/// Ruft `frame` je Bildschirmbild auf, solange es `true` liefert.
pub fn animate(frame: impl FnMut() -> bool + 'static) -> u64 {
    let id = next_id();
    RUN.with(|r| r.frames.borrow_mut().push((id, Rc::new(RefCell::new(frame)))));
    modal_timer();
    id
}
fn tick() {
    if RUN.with(|r| r.ticking.replace(true)) {
        return;
    }
    let frames = RUN.with(|r| r.frames.borrow().clone());
    for (id, frame) in frames {
        let alive = RUN.with(|r| r.frames.borrow().iter().any(|f| f.0 == id));
        if alive && !(frame.borrow_mut())() {
            cancel(id);
        }
    }
    RUN.with(|r| r.ticking.set(false));
    modal_timer();
}
fn modal_timer() {
    let want = RUN.with(|r| r.native.get() > 0 && !r.frames.borrow().is_empty());
    unsafe {
        if want {
            SetTimer(Some(host()), 2, 10, None);
        } else {
            let _ = KillTimer(Some(host()), 2);
        }
    }
}
/// Für Aufrufe mit eigener Nachrichtenschleife von Windows: Bewegungen laufen über einen Wecker weiter.
pub fn native<T>(body: impl FnOnce() -> T) -> T {
    RUN.with(|r| r.native.set(r.native.get() + 1));
    modal_timer();
    let result = body();
    RUN.with(|r| r.native.set(r.native.get() - 1));
    modal_timer();
    result
}
/// Hält eigene Aufträge zurück, während Windows innerhalb eines Aufrufs Nachrichten zustellt.
pub fn quiet<T>(body: impl FnOnce() -> T) -> T {
    RUN.with(|r| r.quiet.set(r.quiet.get() + 1));
    let result = body();
    RUN.with(|r| r.quiet.set(r.quiet.get() - 1));
    if RUN.with(|r| r.quiet.get() == 0 && r.owed.replace(false)) {
        post(|| {});
        arm();
    }
    result
}
pub fn quit() {
    RUN.with(|r| r.quit.set(true));
    unsafe {
        let _ = PostMessageW(Some(host()), WM_NULL, WPARAM(0), LPARAM(0));
    }
}
pub fn quitting() -> bool {
    RUN.with(|r| r.quit.get())
}
/// Nachrichtenschleife, bis `done` zutrifft oder das Programm endet
pub fn pump(done: impl Fn() -> bool) {
    let mut m = MSG::default();
    let handle = |m: &MSG| unsafe {
        let _ = TranslateMessage(m);
        DispatchMessageW(m);
    };
    while !quitting() && !done() {
        let moving = RUN.with(|r| !r.frames.borrow().is_empty());
        unsafe {
            if !moving {
                if !GetMessageW(&mut m, None, 0, 0).as_bool() {
                    RUN.with(|r| r.quit.set(true));
                    break;
                }
                handle(&m);
                continue;
            }
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT {
                    RUN.with(|r| r.quit.set(true));
                    return;
                }
                handle(&m);
                if quitting() || done() {
                    return;
                }
            }
            tick();
            let start = Instant::now();
            let _ = DwmFlush();
            if start.elapsed() < Duration::from_millis(1) {
                std::thread::sleep(Duration::from_millis(4)); // Bildschirm aus: nicht im Kreis rennen
            }
        }
    }
}
/// Lässt anstehende Arbeit so lange laufen, wie angegeben; für Vorschau und Prüfläufe.
pub fn wait(milliseconds: f64) {
    let done = Rc::new(Cell::new(false));
    let flag = done.clone();
    after(milliseconds, move || flag.set(true));
    pump(|| done.get());
}
pub fn moving() -> usize {
    RUN.with(|r| r.frames.borrow().len())
}
