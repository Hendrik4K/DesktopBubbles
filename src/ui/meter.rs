//! Messleiste neben „Neu“: Tacho, Pfeil und dahinter Kurve, Werte und Start/Stopp.
use super::kit::{Id, Kit, Ui};
use super::look::{Tween, look, now};
use crate::app::app;
use crate::core::cpu::CpuSeries;
use crate::core::loc::t;
use crate::core::spring::ease;
use crate::diagnostics::{cpu_seconds, memory, processors};
use crate::win::gfx::{Align, Font, Paint, Rect, Rgba, Shape, WHITE};
use crate::win::run;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use windows::Win32::UI::WindowsAndMessaging::IDC_ARROW;

const SLOT: f64 = 40.;
const FOLD: f64 = 0.74;
const GAUGE_PART: f64 = 0.34;
const DRAWER_FROM: f64 = 0.3;
const SPAN: f64 = 20.;
const GAUGE: Id = ("tacho", 0);
const ARROW: Id = ("pfeil", 0);
pub const TOGGLE: Id = ("messen", 0);
const REST: f64 = -50.;

pub struct Meter {
    kit: Rc<Kit>,
    section: u8,
    series: RefCell<CpuSeries>,
    points: RefCell<Vec<(f64, f64)>>,
    peak: Cell<f64>,
    frozen: Cell<Option<f64>>,
    last: Cell<f64>,
    requested: Cell<bool>,
    timer: Cell<u64>,
    clock: Cell<f64>,
    open: Cell<bool>,
    fold: Cell<f64>,
    /// Breite, für die die Schublade ausgelegt ist
    drawer: Cell<f64>,
    trace: Cell<bool>,
    values: RefCell<[String; 3]>,
}
fn animate() -> bool {
    super::look::animations(&app().state.borrow().settings)
}
impl Meter {
    pub fn new(kit: Rc<Kit>, section: u8) -> Rc<Self> {
        Rc::new(Self {
            kit,
            section,
            series: RefCell::new(CpuSeries::new(processors())),
            points: RefCell::default(),
            peak: Cell::new(1.),
            frozen: Cell::new(None),
            last: Cell::new(0.),
            requested: Cell::new(false),
            timer: Cell::new(0),
            clock: Cell::new(0.),
            open: Cell::new(false),
            fold: Cell::new(0.),
            drawer: Cell::new(0.),
            trace: Cell::new(true),
            values: RefCell::new(["–".into(), "–".into(), "–".into()]),
        })
    }
    pub fn tracking(&self) -> bool {
        self.requested.get()
    }
    pub fn samples(&self) -> usize {
        self.series.borrow().samples
    }
    pub fn is_open(&self) -> bool {
        self.open.get()
    }
    pub fn unfold(&self, show: bool) {
        self.open.set(show);
        if !animate() {
            self.fold.set(if show { 1. } else { 0. });
        }
        self.kit.invalidate(self.section);
        self.kit.wake();
    }
    /// Je Bild: das Ausklappen weiterführen. Eine Zahl steuert den ganzen Ablauf, auch rückwärts.
    pub fn step(&self, dt: f64) -> bool {
        let goal = if self.open.get() { 1. } else { 0. };
        let at = self.fold.get();
        if at == goal {
            return false;
        }
        let by = dt.min(0.05) / FOLD;
        self.fold.set(if goal > at { (at + by).min(goal) } else { (at - by).max(goal) });
        self.kit.invalidate(self.section);
        true
    }
    pub fn toggle(self: &Rc<Self>) {
        if self.requested.get() {
            if self.timer.get() != 0 {
                self.sample();
            }
            self.requested.set(false);
            self.refresh();
            if self.frozen.get().is_none() {
                self.frozen.set(Some(now()));
            }
            self.aim(0.1);
        } else {
            *self.series.borrow_mut() = CpuSeries::new(processors());
            self.clock.set(now());
            *self.values.borrow_mut() = ["–".into(), "–".into(), "00:00".into()];
            self.points.borrow_mut().clear();
            self.frozen.set(None);
            self.peak.set(1.);
            self.requested.set(true);
            self.refresh();
        }
        if animate() {
            self.kit.play(TOGGLE, "zeichen", Tween::new(0., 1., 240., ease::linear));
        }
    }
    /// Gemessen wird nur, solange das Fenster zu sehen ist.
    pub fn refresh(self: &Rc<Self>) {
        let run = self.requested.get() && self.kit.visible();
        if run && self.timer.get() == 0 {
            self.series.borrow_mut().pause();
            self.sample();
            self.arm();
        }
        if !run && self.timer.get() != 0 {
            run::cancel(self.timer.replace(0));
            self.series.borrow_mut().pause();
        }
        self.kit.invalidate(self.section);
    }
    fn arm(self: &Rc<Self>) {
        let me = self.clone();
        self.timer.set(run::after(1000., move || {
            if me.requested.get() {
                me.arm();
                me.sample();
            }
        }));
    }
    pub fn stop(&self) {
        run::cancel(self.timer.replace(0));
        self.requested.set(false);
    }
    fn aim(&self, share: f64) {
        let angle = -62. + 124. * share.clamp(0., 1.);
        let from = self.kit.tween(GAUGE, "nadel").map_or(REST, |t| t.value());
        let t = if animate() { Tween::new(from, angle, 700., |t| ease::back_out(t, 0.3)) } else { Tween::still(angle) };
        self.kit.play(GAUGE, "nadel", t);
    }
    fn sample(&self) {
        let ws = memory().0;
        let mut s = self.series.borrow_mut();
        let fresh = s.observe(now() - self.clock.get(), cpu_seconds(), ws as i64);
        let seconds = s.active_seconds as u64;
        let time = if seconds >= 3600 { format!("{:02}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60) } else { format!("{:02}:{:02}", seconds / 60, seconds % 60) };
        let mean = crate::win::sys::decimal(s.mean, 2);
        *self.values.borrow_mut() = [if s.samples > 0 { format!("{mean} %") } else { "–".into() }, format!("{:.0} MiB", s.working_set as f64 / 1048576.), time];
        if fresh {
            let t = now();
            let mut p = self.points.borrow_mut();
            if p.is_empty() && animate() {
                self.kit.play(TOGGLE, "kurve", Tween::new(0., 1., 500., ease::linear));
            }
            self.frozen.set(None);
            p.push((t, s.current));
            p.retain(|p| t - p.0 <= SPAN + 3.);
            let peak = s.history().iter().rev().take(20).fold(0f64, |a, b| a.max(*b)) * 1.2;
            self.aim(s.current / peak.max(2.));
        }
        self.kit.invalidate(self.section);
    }

    pub fn draw(self: &Rc<Self>, u: &Ui, area: Rect) {
        let l = look();
        let hint = t(
            "Manuell gestartetes Ressourcen-Tracking dieses Prozesses: zeitgewichteter CPU-Durchschnitt über alle logischen Prozessoren; RAM = aktueller Working Set. Die Kurve zeigt die letzten 20 Sekunden, die Durchschnittswerte gelten für die ganze Messung. Stoppen hält die letzten Werte fest; erneutes Starten beginnt eine neue Messung. Bei ausgeblendeter/minimierter Verwaltung wird nicht gemessen.",
            "Manually started resource tracking of this process: time-weighted CPU average across all logical processors; RAM = current working set. The curve shows the last 20 seconds, the averages cover the whole measurement. Stopping keeps the last values; starting again begins a new measurement. Nothing is measured while the management window is hidden or minimized.",
        );
        let mid = area.center().1;
        let hot = u.over(GAUGE) || u.over(ARROW);
        let heat = if animate() { u.toward(GAUGE, "glut", if hot { 1. } else { 0. }, 200., 320., ease::linear) } else if hot { 1. } else { 0. };
        let ink = Rgba { a: 0x8C, ..l.ink }.mix(WHITE, heat);
        let fold = self.fold.get();
        let g = ease::cubic_in_out((fold / GAUGE_PART).clamp(0., 1.));
        let d = ease::cubic_in_out(((fold - DRAWER_FROM) / (1. - DRAWER_FROM)).clamp(0., 1.));
        let arrow = u.glyph('\u{E76C}', 17.);
        let arrow_width = arrow.1 + 18.;
        // Die Kurve weicht, wenn das Fenster zu schmal ist.
        let room = (area.width - arrow_width - 2.).max(0.);
        self.trace.set(330. <= room);
        self.drawer.set(room.min(if self.trace.get() { 330. } else { 244. }));

        let slot = SLOT * (1. - g);
        let shown = 1. - (g * 1.5).clamp(0., 1.);
        if shown > 0. {
            u.clipped(Rect::new(area.x, area.y, slot, area.height), || {
                u.c.moved(area.x + 6.6 - SLOT * 0.85 * 1.2 * g, mid - 12.4, || u.c.scaled(1.2, 1.2, 0., 0., || gauge(u, ink.fade(shown), 1.5 + 0.45 * heat, u.running(GAUGE, "nadel", REST))));
            });
        }
        let expand = t("Verbrauch messen", "Measure usage");
        let press = Rect::new(area.x, mid - 18., slot, 36.);
        let drawer = self.drawer.get() * d;
        u.hit(("messleiste", 0), Rect::new(area.x, area.y, slot + drawer + arrow_width, area.height), &hint, IDC_ARROW, false, |_| false);
        if g < 0.5 {
            let me = self.clone();
            u.click(GAUGE, press, &expand, move || me.unfold(!me.open.get()));
            u.named(GAUGE, &t("Verbrauchsmessung ausklappen", "Show usage measurement"));
        }
        let box_ = Rect::new(area.x + slot, area.y, drawer, area.height);
        let opacity = ((d - 0.08) / 0.45).clamp(0., 1.);
        if opacity > 0. {
            u.clipped(box_, || u.c.layer(box_, None, opacity, None, || self.contents(u, box_.right(), mid)));
        }
        let at = (box_.right() + 8. + arrow.1 / 2., mid);
        u.shape('\u{E76C}', 17., at, 1., 180. * d, ink, 0.1 + 1.05 * heat);
        let me = self.clone();
        u.click(ARROW, Rect::new(box_.right(), press.y, arrow_width, press.height), &expand, move || me.unfold(!me.open.get()));
        u.named(ARROW, &t("Verbrauchsmessung ein- oder ausklappen", "Show or hide usage measurement"));
    }
    fn contents(self: &Rc<Self>, u: &Ui, right: f64, mid: f64) {
        let l = look();
        let mut x = right - if self.trace.get() { 330. } else { 244. };
        if self.trace.get() {
            self.curve(u, Rect::new(x, mid - 17., 76., 34.));
            x += 86.;
        }
        let values = self.values.borrow();
        let (small, large) = (Font::ui(11.), Font::bold(14.));
        let top = mid - (u.measure("X", small).height + 2. + u.measure("X", large).height) / 2.;
        let mut metric = |label: &str, value: &str, width: f64| {
            let h = u.text(label, small, x, top, l.muted);
            u.text(value, large, x, top + h + 2., l.ink);
            x += width;
            (top + h + 2., u.measure(value, large))
        };
        metric(&t("CPU Ø", "CPU avg"), &values[0], 72.);
        metric("RAM", &values[1], 76.);
        let (y, time) = metric(" ", &values[2], 62.);
        let on = self.timer.get() != 0;
        u.c.circle(x - 62. + time.width + 5. + 3.5, y + time.height / 2. + 0.5, 3.5, if on { Rgba::argb(0xFF32BC68) } else { l.muted }, Rgba::argb(0), 0.);
        let r = Rect::new(right - 34., mid - 16., 32., 32.);
        let requested = self.requested.get();
        let tone = if requested { Rgba::argb(0xFFD93B3B) } else { Rgba::argb(0xFF24A85A) };
        u.c.fill(r, 16., &Rgba { a: 0x2C, ..tone }.into());
        u.label(if requested { "\u{E71A}" } else { "\u{E768}" }, Font::icon(13.), r, Align::Center, tone.fade(u.running(TOGGLE, "zeichen", 1.)));
        let me = self.clone();
        u.click(TOGGLE, r, &if requested { t("Tracking stoppen", "Stop tracking") } else { t("Tracking starten", "Start tracking") }, move || me.toggle());
    }
    fn curve(&self, u: &Ui, r: Rect) {
        let p = self.points.borrow();
        if p.len() < 2 {
            return;
        }
        let real = now();
        let t = self.frozen.get().unwrap_or(real);
        let live = self.frozen.get().is_none() && animate() && self.kit.visible();
        let dt = (real - self.last.replace(real)).clamp(0., 0.1);
        let highest = p.iter().filter(|p| t - p.0 <= SPAN + 1.).fold(0f64, |a, b| a.max(b.1));
        let goal = (highest * 1.15).max(0.5);
        self.peak.set(if live { self.peak.get() + (goal - self.peak.get()) * (1. - (-dt / 0.35).exp()) } else { goal });
        // Eine Sekunde hinter der Zeit, damit der neueste Wert von rechts hereingleitet
        let at: Vec<(f64, f64)> = p.iter().map(|p| (r.right() - (t - p.0 - 1.) / SPAN * r.width, r.bottom() - 3. - (p.1 / self.peak.get()).min(1.) * (r.height - 6.))).collect();
        let mask = Paint::linear((0., 0.), (1., 0.), &[(0., Rgba::argb(0)), (0.35, Rgba::argb(0xFF000000))]);
        u.clipped(r, || u.c.layer(r, None, u.running(TOGGLE, "kurve", 1.), Some(&mask), || u.c.stroke_shape(&Shape::smooth(&at, 1. / 6.5), 1.8, look().accent)));
        if live {
            u.moving();
        }
    }
}
/// Kleiner Tacho auf 24×20
fn gauge(u: &Ui, ink: Rgba, weight: f64, needle: f64) {
    u.c.stroke_shape(&Shape::arc(12., 17., 9.5, -90., 180.), weight, ink);
    u.c.line((2.5, 17.), (4.6, 17.), weight, ink);
    u.c.line((21.5, 17.), (19.4, 17.), weight, ink);
    for degrees in [150f64, 120., 90., 60., 30.] {
        let (s, c) = degrees.to_radians().sin_cos();
        u.c.line((12. + c * 9.5, 17. - s * 9.5), (12. + c * 7.4, 17. - s * 7.4), weight, ink);
    }
    u.c.turned(needle, 12., 17., || u.c.fill_shape(&Shape::polyline(&[(11.1, 16.2), (12., 9.2), (12.9, 16.2)], true), &ink.into(), Rect::default()));
    u.c.ellipse(Rect::new(10.2, 15.2, 3.6, 3.6), Rgba::argb(0), ink, weight);
}
