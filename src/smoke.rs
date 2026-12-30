//! Selbsttest am laufenden Programm (`--smoke-test --data-dir <Ordner>`), Punkt für Punkt wie im Original.
//! Arbeitet nur mit eigenen Fenstern und einem Ersatz-Desktop im Datenordner; die Maus des Nutzers bleibt liegen.
use crate::app::{App, app};
use crate::core::loc::english;
use crate::core::text::{combine, ends_ic};
use crate::core::model::SIZES;
use crate::core::theme::mode_color;
use crate::core::{AppEntry, BubbleGroup, BubbleSettings, BubbleState, Fault, Guid, Part, PixelRect, Res, geometry, pages, targets};
use crate::infra::json::Writer;
use crate::infra::location::{self, DataLocation};
use crate::infra::manager::{At, ShortcutManager};
use crate::infra::vault::{ShortcutPlatform, ShortcutVault};
use crate::infra::{bundle, files, store};
use crate::ui::bubble::{Bubble, fit};
use crate::ui::flyout::Flyout;
use crate::ui::kit::{Event, Id};
use crate::ui::look::{self, look};
use crate::ui::settings::{self, Scope, Settings, Tint};
use crate::ui::{color, menu, meter, motion, stage, tray};
use crate::win::desktop::Platform;
use crate::win::drag::{self, Outgoing};
use crate::win::gfx::{Pixels, Rgba};
use crate::win::{glass, run, shell, sys};
use crate::{app as program, diagnostics};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

struct Entry {
    name: String,
    passed: bool,
    note: String,
}
#[derive(Default)]
struct Report {
    checks: RefCell<Vec<Entry>>,
    skipped: RefCell<Vec<String>>,
}
impl Report {
    fn check(&self, name: &str, passed: bool, note: impl std::fmt::Display) {
        let note = note.to_string();
        crate::infra::log::write(&format!("{} {name} {note}", if passed { "ok" } else { "FEHLT" }));
        self.checks.borrow_mut().push(Entry { name: name.into(), passed, note });
    }
    fn skip(&self, text: &str) {
        self.skipped.borrow_mut().push(text.into());
    }
}

fn fixture() -> Res<BubbleState> {
    let work = sys::primary().work;
    let windows = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let make = |target: String, name: &str| targets::create(&target, Some(name));
    let items = vec![make(combine(&windows, "System32\\notepad.exe"), "Editor")?, make(combine(&windows, "explorer.exe"), "Explorer")?, make(windows.clone(), "Windows")?, make("https://learn.microsoft.com".into(), "Microsoft Learn")?];
    Ok(BubbleState {
        settings: BubbleSettings { theme: "Light".into(), language: Some("de".into()), ..Default::default() },
        groups: vec![
            BubbleGroup { id: Guid::new(), name: "Werkzeuge".into(), x: work.right() - 350., y: work.y + 150., items, ..Default::default() },
            BubbleGroup { id: Guid::new(), name: "Meine Projekte".into(), x: work.right() - 220., y: work.y + 150., ..Default::default() },
        ],
        ..Default::default()
    })
}
fn set(work: impl FnOnce(&mut BubbleSettings)) {
    work(&mut app().state.borrow_mut().settings);
}
fn stored() -> BubbleSettings {
    app().state.borrow().settings.clone()
}
fn near(a: f64, b: f64, by: f64) -> bool {
    (a - b).abs() <= by
}
fn same(a: PixelRect, b: PixelRect) -> bool {
    near(a.x, b.x, 1.) && near(a.y, b.y, 1.) && near(a.width, b.width, 1.) && near(a.height, b.height, 1.)
}
fn show(r: PixelRect) -> String {
    format!("{:.0},{:.0} {:.0}×{:.0}", r.x, r.y, r.width, r.height)
}
fn alpha(p: &Pixels, x: usize, y: usize) -> u8 {
    p.data[(y * p.width + x) * 4 + 3]
}
fn wait_until(ms: f64, done: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    while !done() {
        if start.elapsed().as_secs_f64() * 1000. > ms {
            return false;
        }
        run::wait(15.);
    }
    true
}
/// Bis nichts mehr auf- oder zugeht
fn settle() {
    wait_until(4000., || !motion::active() && app().flyout().is_none_or(|f| !f.opening()));
}
fn quiet() {
    wait_until(4000., || !motion::active() && !app().has_flyout());
}
fn style(h: HWND) -> (u32, u32) {
    unsafe { (GetWindowLongPtrW(h, GWL_STYLE) as u32, GetWindowLongPtrW(h, GWL_EXSTYLE) as u32) }
}
fn under(x: f64, y: f64) -> HWND {
    unsafe { WindowFromPoint(POINT { x: x as i32, y: y as i32 }) }
}
/// Maus an einer Bildschirmstelle, ohne den echten Zeiger zu bewegen
fn mouse(h: HWND, message: u32, x: f64, y: f64) {
    let at = (x.round() as i32, y.round() as i32);
    sys::pretend_cursor(Some(at));
    let (cx, cy) = menu::to_client(h, at.0, at.1);
    let lp = ((cy as i32 as u32 & 0xFFFF) << 16) | (cx as i32 as u32 & 0xFFFF);
    unsafe {
        SendMessageW(h, message, Some(WPARAM(0)), Some(LPARAM(lp as i32 as isize)));
    }
}
fn key(h: HWND, vk: VIRTUAL_KEY) {
    unsafe {
        SendMessageW(h, WM_KEYDOWN, Some(WPARAM(vk.0 as usize)), Some(LPARAM(0)));
    }
}
/// Mitte einer Kachel auf dem Bildschirm
fn tile(f: &Rc<Flyout>, i: usize) -> (f64, f64) {
    let ((x, y), k, (cx, cy)) = (f.at.get(), f.scale.get(), f.tile_rect(i).center());
    (x + cx * k, y + cy * k)
}
fn save(p: &Pixels, name: &str) -> Res<()> {
    shell::save_png(p, &combine(&app().data, name))
}
fn shot(name: &str) -> Res<()> {
    if let Some(s) = app().settings() {
        s.kit().paint();
        if let Some(p) = s.kit().pixels() {
            save(&p, name)?;
        }
    }
    Ok(())
}
fn window() -> Rc<Settings> {
    app().settings().expect("Verwaltung")
}
/// Lage eines Bedienelements; fehlt es, steht das im Protokoll und die Prüfung schlägt fehl statt abzustürzen.
fn at(id: Id) -> PixelRect {
    window().kit().place(id).unwrap_or_else(|| {
        crate::infra::log::write(&format!("nicht gezeigt: {id:?}"));
        PixelRect::new(f64::NAN, f64::NAN, f64::NAN, f64::NAN)
    })
}
fn on_disk() -> Res<BubbleState> {
    app().flush();
    store::read(&app().store.path)
}
fn slide(id: Id, value: f64) {
    window().kit().send(id, Event::Set(value));
    run::wait(40.);
}
fn first() -> (Guid, Guid) {
    let a = app();
    let s = a.state.borrow();
    (s.groups[0].id, s.groups[1].id)
}
fn bubble(i: usize) -> Rc<Bubble> {
    app().bubbles()[i].clone()
}
fn color_of(i: usize) -> String {
    let a = app();
    let s = a.state.borrow();
    s.settings.color(s.groups.get(i))
}
fn open(i: usize) -> Option<Rc<Flyout>> {
    quiet();
    app().open(&bubble(i));
    run::wait(150.);
    settle();
    app().flyout()
}

pub fn run(appearance_only: bool) -> Res<()> {
    let a = app();
    let r = Report::default();
    *a.state.borrow_mut() = fixture()?;
    a.edit(store::validate)?;
    look::apply(&stored(), None, None);
    crate::core::loc::use_language(Some("de"));
    a.changed(true);
    run::wait(1200.);
    basics(&r, &a)?;
    tray_menu(&r)?;
    if !appearance_only {
        desktop(&r, &a);
    } else {
        r.skip("„Auf dem Desktop finden“ samt Minimieren aller Fenster: im Aussehen-Test ausgelassen");
    }
    positions(&r, &a);
    minimized(&r, &a)?;
    tracking(&r, &a)?;
    colors(&r, &a)?;
    general(&r, &a)?;
    chain(&r, &a)?;
    row(&r, &a)?;
    sizes(&r, &a)?;
    modes(&r, &a)?;
    linking(&r, &a)?;
    glass_choice(&r, &a)?;
    folder_tab(&r, &a)?;
    folder_glass(&r, &a)?;
    liquid(&r, &a)?;
    miniature(&r, &a)?;
    opening(&r, &a)?;
    sorting(&r, &a)?;
    closing(&r, &a)?;
    let cycles = lifetime(&r, &a);
    links(&r, &a)?;
    dragging(&r, &a)?;
    menus(&r, &a)?;
    storage(&r, &a)?;
    vault(&r, &a)?;
    flows(&r, &a)?;
    keyboard(&r, &a);
    readers(&r, &a)?;
    rest(&r, &a)?;
    sys::pretend_cursor(None);
    write(&r, appearance_only, cycles)
}
/// Nur die Verwaltung, ohne echten Desktop: für den automatischen Test. Liefert, was nicht stimmt.
pub fn management() -> Res<Vec<String>> {
    let a = app();
    let r = Report::default();
    *a.state.borrow_mut() = fixture()?;
    a.edit(store::validate)?;
    look::apply(&stored(), None, None);
    crate::core::loc::use_language(Some("de"));
    a.rebuild_as(false);
    run::wait(600.);
    tracking(&r, &a)?;
    colors(&r, &a)?;
    general(&r, &a)?;
    chain(&r, &a)?;
    row(&r, &a)?;
    sizes(&r, &a)?;
    modes(&r, &a)?;
    linking(&r, &a)?;
    glass_choice(&r, &a)?;
    folder_tab(&r, &a)?;
    folder_glass(&r, &a)?;
    liquid(&r, &a)?;
    miniature(&r, &a)?;
    keyboard(&r, &a);
    let failed = r.checks.borrow().iter().filter(|c| !c.passed).map(|c| format!("{} · {}", c.name, c.note)).collect();
    Ok(failed)
}
fn write(r: &Report, appearance_only: bool, cycles: (f64, f64, u32, u32, f64)) -> Res<()> {
    for s in ["Echter Explorer-Neustart", "Win+D mit Benutzerinteraktion", "Mehrere Monitore und gemischte DPI", "Gaming / GPU / Frametimes", "Beliebige Drittanbieter-Programme / UAC / Store-App-Start", "Drag & Drop mit physischer Maus", "Anmeldung / Autostart"] {
        r.skip(s);
    }
    let mut w = Writer::new(true);
    w.object(|w| {
        w.text("OS", &sys::version());
        w.text("Version", program::VERSION);
        w.flag("AppearanceOnly", appearance_only);
        w.name("Checks");
        w.array(&r.checks.borrow(), |w, c| {
            w.object(|w| {
                w.text("Name", &c.name);
                w.flag("Passed", c.passed);
                w.text("Note", &c.note);
            })
        });
        w.double("OpenMedianMs", cycles.0);
        w.double("OpenMaxMs", cycles.1);
        w.int("HandlesBeforeCycles", cycles.2 as i64);
        w.int("HandlesAfterCycles", cycles.3 as i64);
        w.double("PrivateDeltaMiB", cycles.4);
        w.name("NotTested");
        w.array(&r.skipped.borrow(), |w, s| w.value(s));
    });
    files::write(&combine(&app().data, "smoke-results.json"), w.out.as_bytes(), false)?;
    let failed: Vec<String> = r.checks.borrow().iter().filter(|c| !c.passed).map(|c| format!("Smoke: {} {}", c.name, c.note)).collect();
    if failed.is_empty() { Ok(()) } else { Err(Fault::operation(failed.join("\n"))) }
}

fn basics(r: &Report, a: &App) -> Res<()> {
    r.check("Zwei Desktop-Gruppen erzeugt", a.bubbles().len() == 2, "");
    wait_until(3000., || bubble(0).icons.borrow().iter().all(Option::is_some));
    r.check("Originalicon geladen", bubble(0).icons.borrow().first().is_some_and(Option::is_some), "");
    r.check("Gelöschtes Ziel erkannt", !targets::exists(&combine(&a.data, "missing.exe")), "");
    Ok(())
}
/// Der Update-Knopf im Menükopf muss auf den Druck reagieren, sonst startet er nur eine neue Suche.
fn tray_menu(r: &Report) -> Res<()> {
    let m = tray::Menu::new(1.);
    let h = m.window.get();
    unsafe {
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), 40, 40, 0, 0, SWP_NOSIZE | SWP_SHOWWINDOW | SWP_NOACTIVATE);
    }
    let b = sys::bounds(h);
    *m.page.borrow_mut() = Some("https://example.invalid/release".into());
    m.checking.set(true); // Nie wirklich ins Netz
    let press = |x: f64, y: f64| {
        for message in [WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP] {
            mouse(h, message, b.x + x, b.y + y);
        }
    };
    let (x, y) = m.button_rect().center();
    press(x, y);
    r.check("Tray: Update-Knopf öffnet die Release-Seite statt neu zu suchen", m.opened.take().as_deref() == Some("https://example.invalid/release") && m.searches.get() == 0 && m.button.get(), "");
    m.over.set(false);
    press(60., 26.);
    r.check("Tray: Klick auf die Versionszeile sucht weiter nach Updates", m.opened.borrow().is_none() && m.searches.get() == 1 && !m.button.get(), format!("Suche={}", m.searches.get()));
    // Windows meldet Mausbewegungen auch bei ruhender Maus; die Auswahl der Tastatur muss das überstehen.
    mouse(h, WM_MOUSEMOVE, b.x + 60., b.y + 26.);
    let first = m.hover.get();
    key(h, VK_DOWN);
    let second = m.hover.get();
    mouse(h, WM_MOUSEMOVE, b.x + 60., b.y + 26.);
    let kept = second != first && m.hover.get() == second;
    mouse(h, WM_MOUSEMOVE, b.x + 62., b.y + 26.);
    r.check("Tray: Auswahl der Tastatur bleibt bei ruhender Maus, echte Bewegung übernimmt", kept && m.hover.get() == first, "");
    m.page.borrow_mut().take();
    m.checking.set(false);
    sys::pretend_cursor(None);
    run::wait(1500.);
    save(&m.draw().pixels(), "tray-menu.png")?;
    m.over.set(true);
    unsafe {
        let _ = DestroyWindow(h);
    }
    m.window.set(HWND::default());
    Ok(())
}
/// Genau der Weg des Nutzers samt Explorers verzögertem „Alle minimieren“
fn desktop(r: &Report, a: &App) {
    a.show_settings();
    a.show_desktop(Some(first().0));
    run::wait(1100.);
    let located = bubble(0);
    let b = located.window_bounds();
    let (x, y) = (b.x + b.width / 2., b.y + 38.);
    let h = located.hwnd();
    r.check("Bubble finden: sichtbar nach tatsächlichem Desktop-Anzeigen", unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() }, "");
    r.check("Bubble finden: Klickfläche in der Bildschirmmitte", under(x, y) == h, "");
    r.check("Eigenständiges Fenster statt unsichtbarem Explorer-Kind", style(h).0 & WS_CHILD.0 == 0, "");
    r.check("Bubble ohne Topmost-Stil", style(h).1 & WS_EX_TOPMOST.0 == 0, "");
    r.check("Desktop-Zuordnung nach Desktop-Anzeigen erhalten", unsafe { GetWindow(h, GW_OWNER).unwrap_or_default() == GetShellWindow() }, "");
    a.show_settings();
    run::wait(250.);
    let cover = window();
    sys::place(cover.hwnd(), b.x - 200., b.y - 100.);
    unsafe {
        let _ = SetWindowPos(cover.hwnd(), Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
    run::wait(150.);
    r.check("Normales Verwaltungsfenster überdeckt die Desktop-Bubble", under(x, y) == cover.hwnd(), "");
    cover.close();
    r.check("Bubble nach Schließen des überdeckenden Fensters erreichbar", wait_until(1500., || under(x, y) == h), "");
    let _ = shell::undo_minimize_all();
    run::wait(250.);
}
fn positions(r: &Report, a: &App) {
    for b in a.bubbles() {
        let ex = style(b.hwnd()).1;
        r.check("Gruppen ohne Taskbar/Alt-Tab-Stil", ex & WS_EX_TOOLWINDOW.0 != 0 && ex & WS_EX_APPWINDOW.0 == 0, "");
        r.check("Gruppen ohne Aktivierung", ex & WS_EX_NOACTIVATE.0 != 0, "");
    }
    let b = bubble(0);
    let from = b.window_bounds();
    sys::place(b.hwnd(), from.x + 24., from.y + 20.);
    let to = b.window_bounds();
    r.check("Physische Positionierung", near(to.x - from.x, 24., 1.) && near(to.y - from.y, 20., 1.), "");
    b.restore_position();
    r.check("Gespeicherter Platz wird wieder eingenommen", same(b.window_bounds(), from), "");
    // Ziehen mit der Maus: der neue Platz wird gespeichert, ein kurzer Klick öffnet stattdessen.
    let (x, y) = (from.x + from.width / 2., from.y + 40.);
    mouse(b.hwnd(), WM_LBUTTONDOWN, x, y);
    mouse(b.hwnd(), WM_MOUSEMOVE, x - 60., y + 30.);
    mouse(b.hwnd(), WM_LBUTTONUP, x - 60., y + 30.);
    let g = a.group(b.group).unwrap();
    r.check("Miniatur lässt sich verschieben und merkt sich den Platz", near(g.x, from.x - 60., 1.) && near(g.y, from.y + 30., 1.) && !a.has_flyout(), format!("{:.0},{:.0}", g.x, g.y));
    if let Some(g) = a.state.borrow_mut().group_mut(b.group) {
        (g.x, g.y) = (from.x, from.y);
    }
    b.restore_position();
    sys::pretend_cursor(None);
}
/// Fremde Programme minimieren auch die Bubbles; ohne Taskleistenknopf lägen sie dann als Balken am unteren Rand.
fn minimized(r: &Report, a: &App) -> Res<()> {
    // Aus einem anderen Faden, damit die Nachricht wie von einem fremden Programm ankommt
    let outside = |h: HWND| {
        let raw = h.0 as isize;
        let job = std::thread::spawn(move || unsafe {
            let _ = ShowWindow(HWND(raw as _), SW_MINIMIZE);
        });
        wait_until(2000., || job.is_finished());
    };
    let iconic = |h: HWND| unsafe { IsIconic(h).as_bool() };
    let list = a.bubbles();
    let places: Vec<_> = list.iter().map(|b| b.window_bounds()).collect();
    a.flush();
    let before = store::read(&a.store.path)?;
    a.show_settings();
    run::wait(400.);
    let cover = window();
    let (x, y) = (places[0].x + places[0].width / 2., places[0].y + 40.);
    let home = sys::bounds(cover.hwnd());
    sys::place(cover.hwnd(), places[0].x - 200., places[0].y - 100.);
    run::wait(100.);
    let front = unsafe { GetForegroundWindow() };
    list.iter().for_each(|b| outside(b.hwnd()));
    let down = list.iter().all(|b| iconic(b.hwnd()));
    list[0].restore_position(); // Etwa nach geänderten Einstellungen: darf den Balken nicht verrücken oder merken
    a.request_save();
    a.flush();
    let now = store::read(&a.store.path)?;
    r.check("Minimierte Bubble: geparkte Lage wird nie gespeichert", down && now.groups.iter().zip(&before.groups).all(|(n, b)| n.x == b.x && n.y == b.y), "");
    let back = wait_until(3000., || list.iter().all(|b| !iconic(b.hwnd())));
    run::wait(100.);
    r.check("Von außen minimierte Bubbles kommen an ihren Platz zurück", down && back && list.iter().zip(&places).all(|(b, p)| same(b.window_bounds(), *p)), "");
    r.check("Zurückgeholte Bubble nimmt keinen Fokus und bleibt hinter normalen Fenstern", down && back && unsafe { GetForegroundWindow() } == front && under(x, y) == cover.hwnd(), "");
    // Sofort noch einmal: Der Abstand wächst, damit kein Hin und Her mit dem anderen Programm entsteht.
    let h = list[0].hwnd();
    outside(h);
    run::wait(1000.);
    let waits = iconic(h);
    r.check("Wiederholtes Minimieren: Bubble wartet länger und kommt dann zurück", waits && wait_until(3000., || !iconic(h)) && same(list[0].window_bounds(), places[0]), "");
    unsafe {
        let _ = PostMessageW(Some(h), WM_SYSCOMMAND, WPARAM(SC_MINIMIZE as usize), LPARAM(0));
    }
    run::wait(150.);
    r.check("Bitte um Minimieren wird überhört", !iconic(h), "");
    // Holt das andere Programm die Bubble selbst zurück, bleibt nichts hängen.
    outside(h);
    unsafe {
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
    }
    run::wait(200.);
    r.check("Vom anderen Programm zurückgeholte Bubble steht richtig", !iconic(h) && same(list[0].window_bounds(), places[0]), "");
    sys::place(cover.hwnd(), home.x, home.y);
    cover.close();
    run::wait(300.);
    let f = open(0);
    r.check("Ordner öffnet nach dem Zurückholen", f.is_some_and(|f| unsafe { IsWindowVisible(f.hwnd()).as_bool() }), "");
    quiet();
    Ok(())
}
fn tracking(r: &Report, a: &App) -> Res<()> {
    a.show_settings();
    run::wait(400.);
    shot("settings-light.png")?;
    let w = window();
    let m = w.meter.clone();
    w.select_scope(Scope::Data);
    run::wait(1200.);
    r.check("Tracking startet beim Öffnen nicht automatisch", m.samples() == 0 && !m.tracking() && !m.is_open(), "");
    m.unfold(true);
    run::wait(900.);
    r.check("Messleiste klappt aus und zeigt den Startknopf", w.kit().place(meter::TOGGLE).is_some(), "");
    w.kit().press(meter::TOGGLE);
    wait_until(3000., || m.samples() >= 1);
    r.check("Tracking starten sammelt echte Prozessintervalle", m.samples() >= 1 && m.tracking(), m.samples());
    m.toggle();
    let n = m.samples();
    run::wait(1100.);
    r.check("Tracking stoppen hält Werte fest und beendet Timer", m.samples() == n && !m.tracking(), "");
    m.toggle();
    r.check("Erneuter Tracking-Start beginnt eine neue Messung", m.samples() == 0 && m.tracking(), "");
    run::wait(2600.);
    shot("measurement-open.png")?;
    m.toggle();
    m.unfold(false);
    w.select_scope(Scope::Bubble);
    run::wait(900.);
    Ok(())
}
fn resize(height: f64) {
    let (h, b) = (window().hwnd(), sys::bounds(window().hwnd()));
    unsafe {
        let _ = SetWindowPos(h, None, 0, 0, b.width as i32, (height * window().kit().scale()) as i32, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
    run::wait(60.);
}
fn enter(hex: &str) {
    let p = window().panel.borrow().clone();
    if let Some(p) = p {
        p.enter(hex);
    }
    run::wait(40.);
}
fn picking() -> bool {
    window().panel.borrow().is_some()
}
fn colors(r: &Report, a: &App) -> Res<()> {
    let w = window();
    let kit = w.kit().clone();
    let original = color_of(0);
    a.request_save();
    a.flush();
    // Das niedrigste Fenster, damit die Bühne der Farbwahl wirklich Platz machen muss
    resize(560.);
    let before = sys::bounds(w.hwnd());
    r.check("Farbknopf vorhanden", kit.place(settings::COLOR).is_some(), "");
    kit.press(settings::COLOR);
    run::wait(900.);
    let after = sys::bounds(w.hwnd());
    r.check("Farbwähler: das Fenster bleibt, wie es ist", same(after, before), format!("vorher={}, jetzt={}", show(before), show(after)));
    let s = kit.scroll(settings::COLORS);
    let (full, now) = w.stage_heights();
    r.check("Farbwähler: die Bühne macht Platz, bis er ganz sichtbar ist", s.room() <= 1. && now < full && now >= 100., format!("{} {full} {now}", s.room()));
    shot("color-picker-light.png")?;
    let hex = kit.place(color::HEX);
    let (width, height) = kit.size();
    r.check("Farbauswahl sitzt im Verwaltungsfenster und verdeckt die anderen Regler", picking() && hex.is_some(), "");
    r.check("Farbwähler: rechts vom HEX-Feld Pipette und X", hex.zip(kit.place(("pipette", 0))).zip(kit.place(("verwerfen", 0))).is_some_and(|((h, p), x)| p.x > h.x && x.x > p.x), "");
    r.check("Farbkreis und HEX-Eingabe bleiben innerhalb der Ansicht", kit.place(color::WHEEL).is_some_and(|r| r.width >= 140.) && hex.is_some_and(|h| h.right() < width - 15. && h.bottom() < height - 97.), "");
    enter("#GGGGGG");
    kit.press(settings::COLOR_APPLY);
    r.check("Ungültige HEX-Eingabe deaktiviert Übernahme und erhält den Entwurf", picking() && color_of(0) == original, "");
    let p = w.panel.borrow().clone().unwrap();
    enter("#FFFFFF");
    r.check("Farbkreis unterstützt Weiß", p.saturation.get() < 0.001 && p.brightness.get() == 1., "");
    enter("#FF0000");
    slide(color::SATURATION, 0.);
    r.check("Sättigungsregler und Farbkreis bleiben synchron", p.hex() == "#FFFFFF" && p.saturation.get() == 0., p.hex());
    slide(color::BRIGHTNESS, 0.);
    r.check("Helligkeit erlaubt Schwarz", p.hex() == "#000000", p.hex());
    enter("#12A3F0");
    let disk = on_disk()?;
    r.check("Eine Farb-Vorschau verändert weder Modell noch gespeicherte Farbe", color_of(0) == original && disk.settings.color(disk.groups.first()) == original, "");
    shot("color-editor-draft.png")?;
    kit.press(settings::COLOR_APPLY);
    let g = a.state.borrow().groups[0].clone();
    let folder = stored().color_of(Part::Folder, Some(&g));
    r.check("Getrennt gilt eine freie Farbe nur für die Bubble, nicht für ihren Ordner", g.color.as_deref() == Some("#12A3F0") && folder == original, format!("{:?}/{folder}", g.color));
    run::wait(900.);
    let (full, now) = w.stage_heights();
    r.check("Nach dem Farbwähler ist die Bühne wieder ganz offen", full == now, format!("{full} {now}"));
    resize(760.);
    let s = stored();
    r.check("Anwenden bringt das normale Layout ohne Regleränderung zurück", !picking() && kit.place(("groesse", 1)).is_some() && s.opacity == 0.35 && s.miniature_size == 76., "");
    w.open_colors(Tint::Bubble);
    run::wait(100.);
    enter("#FF0000");
    key(w.hwnd(), VK_ESCAPE);
    r.check("Esc verwirft nur den Farbentwurf und lässt die Verwaltung geöffnet", !picking() && a.settings_window().is_some() && color_of(0) == "#12A3F0", "");
    run::wait(600.);
    w.open_colors(Tint::Bubble);
    run::wait(600.);
    enter("#00FF00");
    kit.press(("verwerfen", 0));
    r.check("X im Farbwähler verwirft den Entwurf wie Abbrechen", !picking() && color_of(0) == "#12A3F0", "");
    a.state.borrow_mut().groups[0].color = None;
    a.apply_appearance();
    run::wait(600.);
    Ok(())
}
/// Farbe eines Bildpunkts im Verwaltungsfenster
fn pixel(x: f64, y: f64) -> Rgba {
    let w = window();
    w.kit().paint();
    let (p, k) = (w.kit().pixels().unwrap(), w.kit().scale());
    let i = ((y * k) as usize * p.width + (x * k) as usize) * 4;
    Rgba { a: 255, r: p.data[i + 2], g: p.data[i + 1], b: p.data[i] }
}
fn general(r: &Report, a: &App) -> Res<()> {
    let w = window();
    let kit = w.kit().clone();
    r.check("Verwaltung verwendet feste dezente Ecken statt eigenem Rundungsregler", stored().app_corner_radius == 8., stored().app_corner_radius);
    let boxes = || (0..9).filter(|i| kit.place(("haken", *i)).is_some()).collect::<Vec<_>>();
    kit.press(("reiter", 3));
    run::wait(900.);
    r.check("Start & Desktop zeigt seine Schalter und klappt die Bühne ein", w.scope.get() == Scope::Start && boxes() == [0, 1, 2, 3] && w.stage_heights().1 == 0. && kit.place(("buehne", 0)).is_none(), format!("{:?}", boxes()));
    shot("start-settings.png")?;
    kit.press(("reiter", 4));
    run::wait(500.);
    r.check("Daten zeigt Sicherung, Ordner und Diagnose", w.scope.get() == Scope::Data && [0, 1, 4, 5, 7].iter().all(|i| kit.place(("werkzeug", *i)).is_some()), "");
    shot("data-settings.png")?;
    kit.press(("gruppe", 1));
    run::wait(600.);
    r.check("Eine Bubble auszuwählen führt zurück auf die Bühne", w.scope.get() == Scope::Bubble && w.selected.get() == Some(first().1) && kit.place(("buehne", 0)).is_some(), "");
    kit.press(("gruppe", 0));
    kit.press(("buehne", 2));
    run::wait(600.);
    r.check("Klick auf das Fenster in der Bühne öffnet seine Regler", w.scope.get() == Scope::Window && boxes() == [4, 6] && kit.place(settings::MODE_COLOR).is_some(), format!("{:?}", boxes()));
    let choice: Vec<_> = (0..3).map(|i| at((settings::THEME, i))).collect();
    r.check("Farbmodus zeigt alle drei Werte nebeneinander", choice.windows(2).all(|c| near(c[0].right(), c[1].x, 0.5) && c[0].y == c[1].y), "");
    // Die Sprache: der Schalter zeigt das Ziel, ein Klick schaltet das ganze Fenster um und merkt es sich.
    kit.press(settings::LANGUAGE);
    run::wait(1000.);
    shot("app-settings-english.png")?;
    r.check("Sprachschalter stellt die Verwaltung auf Englisch um und merkt es sich", english() && stored().language.as_deref() == Some("en") && on_disk()?.settings.language.as_deref() == Some("en"), "");
    kit.press(settings::LANGUAGE);
    run::wait(1000.);
    r.check("Sprachschalter stellt alles wieder auf Deutsch", !english() && stored().language.as_deref() == Some("de"), "");
    r.check("Einsammeln neu angelegter Verknüpfungen ist standardmäßig an, automatisches Schließen aus", stored().collect_desktop_duplicates && !stored().auto_close_folders && stored().auto_close_seconds == 5, "");
    kit.press(("buehne", 1));
    run::wait(500.);
    r.check("Klick auf den Ordner in der Bühne öffnet seine Regler", w.scope.get() == Scope::Folder && boxes() == [5], format!("{:?}", boxes()));
    kit.press(("haken", 5));
    run::wait(50.);
    kit.press(("sekunde", 1));
    run::wait(50.);
    r.check("Sekunden lassen sich stellen, wenn das automatische Schließen an ist", stored().auto_close_folders && stored().auto_close_seconds == 6, stored().auto_close_seconds);
    kit.press(("sekunde", 0));
    run::wait(50.);
    kit.press(("haken", 5));
    run::wait(50.);
    kit.press((settings::EXTRA, 1));
    run::wait(50.);
    r.check("Zusätzliche Seiten lassen sich erhöhen, 45 Plätze statt 36", stored().extra_pages == 4 && pages::limit(&stored()) == 45, stored().extra_pages);
    kit.press((settings::EXTRA, 0));
    run::wait(50.);
    r.check("und wieder verringern", stored().extra_pages == 3, stored().extra_pages);
    r.check("Automatisches Schließen wieder aus", !stored().auto_close_folders && stored().auto_close_seconds == 5, "");
    kit.press(("reiter", 0));
    run::wait(500.);
    r.check("Die Reiter führen zurück zur Bubble", w.scope.get() == Scope::Bubble && boxes() == [7, 8], "");
    let _ = a;
    Ok(())
}
/// Bubble und Ordner: getrennt jedes für sich, verbunden gemeinsam
fn chain(r: &Report, a: &App) -> Res<()> {
    let w = window();
    let kit = w.kit().clone();
    let old = a.state.borrow().clone();
    r.check("Die Kette liegt in der Bühne zwischen Bubble und Ordner", at(("buehne", 0)).right() <= at(stage::LINK).center().0 && at(stage::LINK).center().0 <= at(("buehne", 1)).x, "");
    r.check("Die Bühne zeigt das Hintergrundbild", w.stage.has_wall() || sys::high_contrast(), "");
    slide(("rundung", 1), 40.);
    let s = stored();
    r.check("Getrennt ändert ein Regler nur sein Teil", !s.link_folder && s.corner_roundness == 40. && s.style(Part::Folder).roundness == old.settings.corner_roundness, "");
    w.select_scope(Scope::Folder);
    run::wait(400.);
    slide(("transparenz", 2), 70.);
    slide(("rundung", 2), 10.);
    shot("stage-separate.png")?;
    kit.press(stage::LINK);
    run::wait(500.);
    let s = stored();
    r.check("Verbinden übernimmt die Werte des ausgewählten Ordners", s.link_folder && s.corner_roundness == 10. && near(s.opacity, 0.3, 0.001) && near(s.window_opacity, 0.3, 0.001) && s.folder_style.is_none(), "");
    let k = s.tile_size / s.miniature_size;
    slide(("groesse", 2), s.columns as f64 * (s.tile_size + 6.) + 48.);
    slide(("transparenz", 2), 50.);
    let n = stored();
    r.check("Verbunden wachsen beide im gleichen Verhältnis", n.miniature_size > s.miniature_size && near(n.tile_size / n.miniature_size, k, 0.001) && n.opacity == n.window_opacity && near(n.opacity, 0.5, 0.001), "");
    r.check("Verbindung wird gespeichert", on_disk()?.settings.link_folder, "");
    shot("stage-linked.png")?;
    kit.press(stage::LINK);
    run::wait(500.);
    let t = stored();
    r.check("Trennen lässt das Aussehen, wie es ist", !t.link_folder && t.style(Part::Folder) == t.style(Part::Bubble) && t.opacity == t.window_opacity && t.tile_size == n.tile_size, "");
    *a.state.borrow_mut() = old;
    a.apply_appearance();
    w.select_scope(Scope::Bubble);
    run::wait(400.);
    Ok(())
}
/// Größe der Bubbles: Bereich, Standardmarke, Zurücksetzen und eigene Größen
fn sizes(r: &Report, a: &App) -> Res<()> {
    let w = window();
    let (h, kit) = (w.hwnd(), w.kit().clone());
    let old = a.state.borrow().clone();
    let (first, second) = first();
    let slider: Id = ("groesse", 1);
    let back: Id = ("standard", 1);
    // Kantenlänge der echten Bubble in DIP
    let edge = |i: usize| bubble(i).tile_bounds().width / bubble(i).scale();
    w.select_scope(Scope::Bubble);
    w.select(first);
    run::wait(400.);
    let home = (a.group(second).unwrap().x, a.group(second).unwrap().y);
    r.check("Zurücksetzen erscheint erst, wenn die Größe abweicht", kit.place(back).is_none(), "");
    let small = at(("buehne", 0)).width;
    slide(slider, 500.);
    run::wait(250.);
    r.check("Bubbles werden so hoch wie zwei Desktop-Symbole übereinander", stored().miniature_size == 204. && near(edge(0), 204., 0.01) && near(edge(1), 204., 0.01) && at(("buehne", 0)).width > small * 1.8, format!("{} {}", edge(0), edge(1)));
    let moved = bubble(1).window_bounds();
    let work = sys::monitor_at(moved.x, moved.y).work;
    r.check("Große Bubbles bleiben ganz auf dem Bildschirm", moved.right() <= work.right() + 0.5 && moved.bottom() <= work.bottom() + 0.5, show(moved));
    shot("size-largest.png")?;
    kit.press(back);
    run::wait(1100.);
    r.check("Zurücksetzen führt weich zur Standardgröße, danach verschwindet der Knopf", stored().miniature_size == 76. && kit.place(back).is_none(), stored().miniature_size);
    // Wer währenddessen weitergeht, bekommt trotzdem den Standard und keinen Wert von unterwegs.
    for tab in [false, true] {
        slide(slider, 200.);
        run::wait(300.);
        kit.press(back);
        run::wait(60.);
        if tab { w.select_scope(Scope::Folder) } else { w.select(second) }
        run::wait(700.);
        r.check(if tab { "Zurücksetzen kommt auch an, wenn man gleich den Reiter wechselt" } else { "Zurücksetzen kommt auch an, wenn man gleich die Bubble wechselt" }, stored().miniature_size == 76., stored().miniature_size);
        w.select_scope(Scope::Bubble);
        w.select(first);
        slide(slider, 76.);
        run::wait(700.);
    }
    // Der Knopf verschwindet nach dem Drücken; die Tabulatortaste geht von seiner Stelle aus weiter.
    slide(slider, 200.);
    run::wait(500.);
    kit.set_focus(Some(back));
    key(h, VK_TAB);
    let next = kit.focus();
    kit.set_focus(Some(back));
    kit.paint();
    key(h, VK_SPACE);
    run::wait(1100.);
    let gone = kit.place(back).is_none();
    key(h, VK_TAB);
    r.check("Nach dem Zurücksetzen geht es mit der Tabulatortaste an derselben Stelle weiter", gone && next.is_some() && kit.focus() == next, format!("{next:?} {:?}", kit.focus()));
    let now = a.group(second).unwrap();
    r.check("Wieder kleiner steht die Bubble am Rand auf ihrem alten Platz", near(now.x, home.0, 1.) && near(now.y, home.1, 1.), format!("{:?} {home:?}", (now.x, now.y)));
    // Mit der Maus neben die Marke: Der Griff rastet auf dem Standard ein.
    slide(slider, 150.);
    let r_ = at(slider);
    let x = r_.x + 16. + 9. + (76. - 48.) / (204. - 48.) * (r_.width - 32. - 18.) + 3.;
    let (b, k) = (sys::bounds(h), kit.scale());
    for m in [WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP] {
        mouse(h, m, b.x + x * k, b.y + (r_.bottom() - 19.) * k);
    }
    run::wait(1100.);
    r.check("Der Regler rastet nahe der Marke auf dem Standard ein", stored().miniature_size == 76., stored().miniature_size);
    sys::pretend_cursor(Some((-30000, -30000)));

    kit.press(settings::SHOW_NAME);
    run::wait(100.);
    r.check("Der Name unter der Bubble lässt sich auch hier ausblenden", !a.group(first).unwrap().show_name && a.group(second).unwrap().show_name, "");
    kit.press(settings::SHOW_NAME);
    run::wait(100.);

    // Eigene Größe nur für die erste Bubble
    slide(slider, 90.);
    kit.press(settings::OWN_SIZE);
    run::wait(100.);
    r.check("Eigene Größe beginnt bei der allgemeinen", a.group(first).unwrap().size == Some(90.) && a.group(second).unwrap().size.is_none(), "");
    slide(slider, 170.);
    run::wait(400.);
    r.check("Eigene Größe gilt nur für diese Bubble", near(edge(0), 170., 0.01) && near(edge(1), 90., 0.01) && stored().miniature_size == 90., format!("{} {}", edge(0), edge(1)));
    r.check("Eigene Größe wird gespeichert", on_disk()?.groups[0].size == Some(170.) && on_disk()?.groups[1].size.is_none(), "");
    r.check("Symbole und Rundung wachsen mit der eigenen Größe", {
        let g = bubble(0).grid();
        near(g.pad / bubble(0).scale(), 170. * 10. / 76., 0.01) && near(geometry::bubble_radius(&stored(), a.group(first).as_ref()), 170. * stored().corner_roundness / 100., 0.001)
    }, "");
    let large = at(("buehne", 0)).width;
    shot("size-own.png")?;
    w.select(second);
    run::wait(400.);
    r.check("Die Bühne zeigt die Größe der ausgewählten Bubble", at(("buehne", 0)).width < large, "");
    slide(slider, 60.);
    r.check("Der allgemeine Regler lässt eigene Größen stehen", near(edge(0), 170., 0.01) && near(edge(1), 60., 0.01), "");
    shot("size-general.png")?;
    kit.press(stage::LINK);
    run::wait(400.);
    w.select_scope(Scope::Folder);
    run::wait(400.);
    slide(("groesse", 2), 3. * 130. + 48.);
    r.check("Die Kette bewegt nur die allgemeine Größe", stored().miniature_size > 60. && a.group(first).unwrap().size == Some(170.), stored().miniature_size);
    kit.press(stage::LINK);
    run::wait(300.);
    kit.press(("standard", 2));
    run::wait(1100.);
    r.check("Auch der Ordner geht auf seine Standardgröße zurück", stored().tile_size == 116., stored().tile_size);
    w.select_scope(Scope::Bubble);
    w.select(first);
    run::wait(400.);
    kit.press(back);
    run::wait(1100.);
    r.check("Zurücksetzen einer eigenen Größe führt zur allgemeinen", near(a.group(first).unwrap().size.unwrap_or(0.), stored().miniature_size, 0.51), "");
    slide(slider, 140.);
    // Öffnen und Schließen beginnt und endet genau auf der großen Bubble.
    if let Some(f) = open(0) {
        r.check("Der Ordner geht aus der eigenen Größe auf", f.bounds().width > 0. && bubble(0).expanded.get(), "");
        a.close_flyout();
        quiet();
    }
    let theme = stored().theme;
    set(|s| s.theme = "Dark".into());
    a.apply_settings();
    run::wait(400.);
    shot("size-own-dark.png")?;
    set(|s| s.theme = theme);
    a.apply_settings();
    kit.press(settings::OWN_SIZE);
    run::wait(300.);
    r.check("Ohne eigene Größe gilt wieder die allgemeine", a.group(first).unwrap().size.is_none() && near(edge(0), stored().miniature_size, 0.01), edge(0));
    *a.state.borrow_mut() = old;
    a.apply_appearance();
    run::wait(300.);
    Ok(())
}
/// Leiste am unteren Rand: Auswahl, Stift, Umbenennen, Ziehen; dazu der ruhige Wechsel der Reiter
fn row(r: &Report, a: &App) -> Res<()> {
    let w = window();
    let (h, kit) = (w.hwnd(), w.kit().clone());
    let old = a.state.borrow().clone();
    let screen = |x: f64, y: f64| {
        let (b, k) = (sys::bounds(h), kit.scale());
        (b.x + x * k, b.y + y * k)
    };
    let point = |message: u32, x: f64, y: f64| {
        let (x, y) = screen(x, y);
        mouse(h, message, x, y);
    };
    let click = |id: Id| {
        let (x, y) = at(id).center();
        for m in [WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP] {
            point(m, x, y);
        }
        run::wait(60.);
    };
    let write = |text: &str| {
        for c in text.chars() {
            unsafe {
                SendMessageW(h, WM_CHAR, Some(WPARAM(c as usize)), Some(LPARAM(0)));
            }
        }
    };
    let name = |i: usize| a.state.borrow().groups[i].name.clone();
    sys::pretend_cursor(Some((-30000, -30000)));

    // Bubble → Ordner: Karten, die beide haben, dürfen in keinem Bild anders aussehen als am Ende.
    set(|s| s.folder_style = None);
    w.select_scope(Scope::Bubble);
    run::wait(700.);
    let look_at = || {
        kit.paint();
        let (p, k, area) = (kit.pixels().unwrap(), kit.scale(), w.pane());
        let (from, to) = ((area.y * k) as usize * p.width * 4, (area.bottom() * k) as usize * p.width * 4);
        p.data[from..to.min(p.data.len())].to_vec()
    };
    let mut frames = vec![];
    w.select_scope(Scope::Folder);
    for _ in 0..12 {
        frames.push(look_at());
        run::wait(25.);
    }
    run::wait(300.);
    let end = look_at();
    let apart = frames.iter().filter(|f| **f != end).count();
    r.check("Wechsel von Bubble zu Ordner zeigt die Regler sofort und ohne Zucken", apart == 0, format!("{apart} von {} Bildern weichen ab", frames.len()));
    w.select_scope(Scope::Bubble);
    run::wait(400.);

    // Stift: nur unter der Maus, nicht schon durch die Auswahl
    let pen: Id = ("stift", 1);
    kit.press(("gruppe", 1));
    run::wait(300.);
    let hidden = kit.place(pen).is_none();
    let (x, y) = at(("gruppe", 1)).center();
    point(WM_MOUSEMOVE, x, y);
    run::wait(300.);
    shot("strip-pen.png")?;
    r.check("Der Stift erscheint rechts vom Namen, sobald die Maus über der Bubble steht", hidden && kit.place(pen).is_some_and(|p| p.x > x && p.right() <= at(("gruppe", 1)).right()), "");
    let before = name(1);
    click(pen);
    let open = kit.focus() == Some(settings::NAME);
    write("Büro  ");
    kit.paint();
    shot("strip-rename.png")?;
    key(h, VK_RETURN);
    run::wait(200.);
    r.check("Stift und Enter benennen die Bubble in der Leiste um", open && name(1) == "Büro" && kit.focus() == Some(("gruppe", 1)) && kit.place(settings::NAME).is_none(), name(1));
    key(h, VK_F2);
    run::wait(60.);
    let open = kit.focus() == Some(settings::NAME);
    write("Falsch");
    key(h, VK_ESCAPE);
    run::wait(100.);
    r.check("F2 öffnet das Umbenennen, Esc verwirft es und lässt das Fenster offen", open && name(1) == "Büro" && a.settings().is_some(), name(1));
    w.begin_naming(old.groups[1].id);
    kit.paint();
    key(h, VK_DELETE);
    key(h, VK_RETURN);
    run::wait(60.);
    r.check("Ein leerer Name ändert nichts", name(1) == "Büro", name(1));
    w.begin_naming(old.groups[1].id);
    kit.paint();
    write(&before);
    click(("gruppe", 0));
    run::wait(200.);
    r.check("Ein Klick daneben übernimmt den Namen und wählt die andere Bubble", name(1) == before && w.selected.get() == Some(old.groups[0].id), name(1));

    // Während das Feld offen ist, kommt der Name von woanders, etwa aus dem Menü der Bubble.
    w.begin_naming(old.groups[1].id);
    kit.paint();
    a.rename_to(old.groups[1].id, "Neuer Name");
    click(("gruppe", 0));
    run::wait(200.);
    r.check("Ein unverändertes Feld überschreibt keinen neueren Namen", name(1) == "Neuer Name", name(1));

    // Ziehen mit vielen Bubbles
    for i in 0..10 {
        a.state.borrow_mut().groups.push(BubbleGroup { id: Guid::new(), name: format!("Bubble {}", i + 3), ..Default::default() });
    }
    w.refresh_groups();
    run::wait(300.);
    let first = w.selected.get();
    let from = at(("gruppe", 4)).center();
    point(WM_MOUSEMOVE, from.0, from.1);
    point(WM_LBUTTONDOWN, from.0, from.1);
    for i in 1..=10 {
        point(WM_MOUSEMOVE, from.0 - 25. * i as f64, from.1);
        run::wait(8.);
    }
    let held = w.slid();
    kit.paint();
    shot("strip-drag.png")?;
    point(WM_LBUTTONUP, from.0 - 250., from.1);
    r.check("Die Leiste folgt der gedrückten Maus genau", near(held, 250., 0.5), held);
    run::wait(700.);
    r.check("Mit Schwung läuft sie weiter, und das Ziehen wählt nichts aus", w.slid() > held + 5. && w.selected.get() == first, w.slid());
    let rest = w.slid();
    run::wait(100.);
    r.check("Danach steht sie still", w.slid() == rest, "");
    let i = (0..12).find(|i| at(("gruppe", *i)).x > 200.).unwrap_or(0);
    let id = a.state.borrow().groups[i].id;
    click(("gruppe", i));
    r.check("Ein einfacher Klick wählt danach wieder aus", w.selected.get() == Some(id), i);
    // Am Ende ist Schluss.
    let from = at(("gruppe", i)).center();
    point(WM_LBUTTONDOWN, from.0, from.1);
    point(WM_MOUSEMOVE, from.0 + 4000., from.1);
    let start = w.slid();
    point(WM_MOUSEMOVE, from.0 - 4000., from.1);
    let stop = w.slid();
    point(WM_LBUTTONUP, from.0 - 4000., from.1);
    run::wait(500.);
    r.check("Die Leiste endet an der ersten und letzten Bubble", start == 0. && stop > 0. && w.slid() == stop, format!("{start} {stop}"));
    // Fallengelassen wird dort, wo die Bubble zu sehen ist, auch wenn die Leiste kürzer rollt als eben noch.
    let hits = || {
        kit.paint();
        let (k, b) = (kit.scale(), sys::bounds(h));
        let ids: Vec<Guid> = a.state.borrow().groups.iter().map(|g| g.id).collect();
        let wide = b.width / k - 14. - 112.;
        let seen: Vec<usize> = (0..ids.len()).filter(|i| at(("gruppe", *i)).center().0 > 14. && at(("gruppe", *i)).center().0 < wide - 14.).collect();
        let wrong = seen.iter().filter(|i| {
            let (x, y) = at(("gruppe", **i)).center();
            let (x, y) = screen(x, y);
            w.bubble_at(x as i32, y as i32) != Some(ids[**i])
        });
        (seen.len(), wrong.count())
    };
    let b = sys::bounds(h);
    let widen = |by: f64| {
        unsafe {
            let _ = SetWindowPos(h, None, 0, 0, (b.width + by * kit.scale()) as i32, b.height as i32, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
        run::wait(100.);
    };
    let before = hits();
    widen(300.);
    let wide = hits();
    widen(0.);
    w.select(a.state.borrow().groups[11].id);
    run::wait(500.);
    let all = a.state.borrow().groups.clone();
    a.state.borrow_mut().groups.truncate(9);
    w.refresh_groups();
    let fewer = hits();
    a.state.borrow_mut().groups = all;
    w.refresh_groups();
    run::wait(100.);
    r.check("Ablegen trifft die gezeigte Bubble, auch in einem breiteren Fenster und mit weniger Bubbles", before.0 > 3 && wide.0 > 3 && fewer.0 > 3 && before.1 + wide.1 + fewer.1 == 0, format!("{before:?} {wide:?} {fewer:?}"));
    // Eine angeschnittene Bubble am Rand: Die Leiste bleibt stehen, solange die Taste unten ist.
    w.select(a.state.borrow().groups[0].id);
    run::wait(700.);
    let i = (0..12).find(|i| at(("gruppe", *i)).right() > b.width / kit.scale() - 14. - 112.).unwrap_or(0);
    let (x, y) = (at(("gruppe", i)).x + 60., at(("gruppe", i)).bottom() - 8.);
    let rest = w.slid();
    point(WM_MOUSEMOVE, x, y);
    point(WM_LBUTTONDOWN, x, y);
    run::wait(400.);
    let held = w.slid();
    point(WM_LBUTTONUP, x, y);
    run::wait(500.);
    r.check("Ein Klick auf eine angeschnittene Bubble am Rand wählt genau sie", held == rest && w.selected.get() == Some(a.state.borrow().groups[i].id) && w.slid() > rest, format!("{i}: {rest} {held} {}", w.slid()));
    // Mit der Tastatur rollt sie weiter von selbst.
    kit.set_focus(Some(("gruppe", 11)));
    run::wait(700.);
    r.check("Die Tastatur holt eine Bubble außer Sicht herein", w.slid() > held + 200., w.slid());
    sys::pretend_cursor(Some((-30000, -30000)));
    kit.invalidate_all();
    run::wait(400.);
    shot("strip-many.png")?;
    set(|s| s.theme = "Dark".into());
    a.apply_settings();
    run::wait(500.);
    shot("strip-dark.png")?;
    r.check("Ohne Maus verdecken keine Pfeile die weichen Ränder", kit.place(("leiste", 0)).is_none() && kit.place(("leiste", 1)).is_none(), "");
    sys::pretend_cursor(None);
    *a.state.borrow_mut() = old;
    a.apply_settings();
    a.changed(true);
    w.refresh_groups();
    run::wait(500.);
    Ok(())
}
fn surface(hex: &str) -> bool {
    let (a, b) = (look().surface, Rgba::parse(hex));
    (a.r, a.g, a.b) == (b.r, b.g, b.b)
}
fn mode_editor() {
    window().kit().press(settings::MODE_COLOR);
    run::wait(600.);
}
fn theme(i: usize) {
    window().kit().press((settings::THEME, i));
    run::wait(500.);
}
fn modes(r: &Report, a: &App) -> Res<()> {
    let w = window();
    let kit = w.kit().clone();
    w.select_scope(Scope::Window);
    run::wait(600.);
    theme(1);
    r.check("Farbmodus neben App-Farbe schaltet die Anwendung dunkel", stored().theme == "Dark" && look().dark, "");
    let accent = stored().app_color;
    let ground = pixel(300., 20.);
    set(|s| s.app_color = "#FF730F".into());
    a.apply_appearance();
    r.check("Akzentfarbe färbt den App-Hintergrund nicht ein", pixel(300., 20.) == ground, "");
    set(|s| s.app_color = accent.clone());
    a.apply_appearance();
    w.open_colors(Tint::Accent);
    enter("#FF730F");
    let want = Rgba::parse("#FF730F");
    let near_accent = |c: Rgba| (c.r, c.g, c.b) == (want.r, want.g, want.b);
    r.check("Akzentfarbe zeigt ihren Entwurf live an Reglern, ohne zu speichern", near_accent(look().accent) && stored().app_color == accent, "");
    w.cancel_colors();
    r.check("Abbrechen stellt die Akzentfarbe wieder her", look().accent == Rgba::parse(&accent), "");
    run::wait(600.);
    mode_editor();
    enter("#102A43");
    r.check("Modusfarbe zeigt einen Entwurf ohne gespeicherte Änderung", picking() && stored().dark_mode_color.is_none() && on_disk()?.settings.dark_mode_color.is_none() && surface("#102A43"), "");
    shot("mode-color-draft.png")?;
    w.cancel_colors();
    r.check("Abbrechen stellt die dunkle Standardpalette wieder her", surface("#202023") && stored().dark_mode_color.is_none(), "");
    run::wait(600.);
    mode_editor();
    enter("invalid");
    kit.press(settings::COLOR_APPLY);
    r.check("Ungültige Modusfarbe verhindert Anwenden", picking() && stored().dark_mode_color.is_none(), "");
    enter("#FFF0D0");
    r.check("Modus-Vorschau aktualisiert Editorfläche und Text gemeinsam", surface("#FFF0D0") && (look().ink.r, look().ink.g, look().ink.b) == (0, 0, 0), "");
    enter("#16324F");
    kit.press(settings::COLOR_APPLY);
    run::wait(600.);
    let s = stored();
    r.check("Dunkle Modusfarbe färbt Steuerelemente und bleibt von App-Farbe und Hell getrennt", s.dark_mode_color.as_deref() == Some("#16324F") && s.light_mode_color.is_none() && s.app_color == accent && on_disk()?.settings.dark_mode_color.as_deref() == Some("#16324F"), "");
    shot("mode-color-dark.png")?;
    theme(0);
    mode_editor();
    enter("#FFE8D6");
    kit.press(settings::COLOR_APPLY);
    run::wait(600.);
    let s = stored();
    r.check("Helle Modusfarbe wird separat übernommen", s.light_mode_color.as_deref() == Some("#FFE8D6") && s.dark_mode_color.as_deref() == Some("#16324F") && surface("#FFE8D6"), "");
    shot("mode-color-light.png")?;
    theme(2);
    let dark = look().dark;
    let own = if dark { "#16324F" } else { "#FFE8D6" };
    r.check("Windows-Standard verwendet das aktive Farbprofil", stored().theme == "System" && surface(own), "");
    mode_editor();
    slide(color::OPACITY, 0.4);
    let s = stored();
    r.check("Deckkraft-Vorschau verändert Hintergrund-Alpha ohne Speichern oder Abdunkeln", look().control.a == 102 && surface(own) && s.light_mode_opacity == 1. && s.dark_mode_opacity == 1., look().control.a);
    w.cancel_colors();
    r.check("Deckkraft-Abbrechen stellt die bisherige Palette wieder her", look().control.a == 255, "");
    run::wait(600.);
    mode_editor();
    slide(color::OPACITY, 0.4);
    shot("mode-opacity-editor.png")?;
    w.apply_colors();
    run::wait(600.);
    let (s, d) = (stored(), on_disk()?.settings);
    let pair = |s: &BubbleSettings| if dark { (s.dark_mode_opacity, s.light_mode_opacity) } else { (s.light_mode_opacity, s.dark_mode_opacity) };
    r.check("Deckkraft-Anwenden speichert ausschließlich das aktive Modusprofil", pair(&s) == (0.4, 1.) && pair(&d) == (0.4, 1.) && mode_color(&s, dark) == own, "");
    set(|s| (s.light_mode_opacity, s.dark_mode_opacity) = (1., 1.));
    a.apply_settings();
    theme(0);
    slide(("transparenz", 0), 72.);
    let s = stored();
    r.check("Zahnrad-Transparenz verändert nur die Anwendung", near(s.app_opacity, 0.28, 0.001) && s.opacity == 0.35 && a.state.borrow().groups[0].opacity.is_none(), "");
    shot("app-settings.png")?;
    set(|s| s.app_opacity = 0.65);
    a.apply_appearance();
    // Im niedrigsten Fenster passt „Start & Desktop“ nicht ganz: Der Balken führt bis zum Ende.
    let height = sys::bounds(w.hwnd()).height / kit.scale();
    w.select_scope(Scope::Start);
    resize(560.);
    run::wait(500.);
    let page = w.page_id();
    let room = kit.scroll(page).room();
    kit.scroll_to(page, room);
    run::wait(250.);
    let (bar, view) = (at(("rollbalken", 0)), kit.scroll(page).view);
    r.check("Rollbalken läuft neben der Seite bis zu ihrem Ende", room > 0. && near(bar.bottom(), view.bottom(), 2.), format!("Griffende={:.1}, Sichtbereich={:.1}", bar.bottom(), view.bottom()));
    shot("start-settings-end.png")?;
    resize(height);
    w.select_scope(Scope::Window);
    run::wait(500.);
    Ok(())
}
fn linking(r: &Report, a: &App) -> Res<()> {
    let w = window();
    let kit = w.kit().clone();
    let accent = stored().app_color;
    a.state.borrow_mut().groups[0].color = Some("#12A3F0".into());
    a.state.borrow_mut().groups[1].color = Some("#FFAA00".into());
    a.apply_appearance();
    run::wait(60.);
    kit.press(("haken", 6));
    run::wait(60.);
    r.check("Farbkopplung übernimmt die ausgewählte Bubble für alle und hält die App separat", stored().link_bubble_colors && color_of(0) == "#12A3F0" && color_of(1) == "#12A3F0" && stored().app_color == accent, "");
    w.select_scope(Scope::Bubble);
    run::wait(600.);
    w.open_colors(Tint::Bubble);
    enter("#00AA99");
    kit.press(settings::COLOR_APPLY);
    r.check("Gekoppelte Farbauswahl erreicht auch andere Bubbles", color_of(0) == "#00AA99" && color_of(1) == "#00AA99", "");
    run::wait(600.);
    w.select_scope(Scope::Window);
    run::wait(600.);
    kit.press(("haken", 6));
    run::wait(60.);
    w.select_scope(Scope::Bubble);
    run::wait(600.);
    w.open_colors(Tint::Bubble);
    enter("#FF0000");
    kit.press(settings::COLOR_APPLY);
    r.check("Ohne Kopplung bleibt eine neue Farbe auf die gewählte Bubble begrenzt", color_of(0) == "#FF0000" && color_of(1) == "#00AA99", format!("{} {}", color_of(0), color_of(1)));
    run::wait(600.);
    w.select_scope(Scope::Window);
    run::wait(600.);
    kit.press(("zuruecksetzen", 0));
    run::wait(300.);
    let s = a.state.borrow().clone();
    r.check("Farben zurücksetzen löscht alle eigenen Bubble-Farben", s.groups.iter().all(|g| g.color.is_none() && g.window_color.is_none()) && s.settings.app_color == BubbleSettings::default().app_color, "");
    w.select_scope(Scope::Bubble);
    run::wait(600.);
    Ok(())
}
fn glass_choice(r: &Report, a: &App) -> Res<()> {
    let w = window();
    let kit = w.kit().clone();
    r.check("Bubble enthält die Glaswahl mit drei Arten", (0..3).all(|i| kit.place((settings::GLASS, i)).is_some()) && kit.place((settings::GLASS, 3)).is_none() && kit.place((settings::THEME, 0)).is_none(), "");
    kit.press((settings::GLASS, 1));
    run::wait(300.);
    r.check("„Matt“ gilt sofort, getrennt nur für die Bubble", stored().glass == 0.85 && stored().style(Part::Folder).glass != 0.85, stored().glass);
    slide(("rundung", 1), 18.);
    let s = stored();
    r.check("Rundung skaliert mit der Bubble", near(s.bubble_corner_radius, 76. * 0.18, 0.001) && s.corner_roundness == 18., "");
    w.select_scope(Scope::Folder);
    run::wait(600.);
    let _ = a;
    Ok(())
}
fn folder_tab(r: &Report, a: &App) -> Res<()> {
    let w = window();
    let kit = w.kit().clone();
    slide(("transparenz", 2), 37.);
    let s = stored();
    r.check("Ordnertransparenz ist unabhängig von App und Bubble", near(s.window_opacity, 0.63, 0.001) && s.opacity == 0.35 && kit.place((settings::GLASS, 3)).is_some(), "");
    let small = at(("buehne", 1));
    slide(("groesse", 2), 432.);
    run::wait(100.);
    let expected = geometry::folder(&stored());
    r.check("Größenregler verändert den Ordner auf der Bühne sofort", near(expected.width, 432., 0.01) && at(("buehne", 1)).width > small.width, expected.width);
    // In jeder erlaubten Größe bleiben die drei Teile getrennt und ganz auf der Bühne.
    let mut fits = true;
    for (height, bubble, tile) in [(560., SIZES.1, 160.), (560., 48., 76.), (760., SIZES.1, 160.), (900., SIZES.1, 76.)] {
        resize(height);
        let set = BubbleSettings { miniature_size: bubble, tile_size: tile, ..stored() };
        let (width, full) = (kit.size().0, w.stage_heights().0);
        let l = stage::Layout::new(&set, width, full);
        let all = [l.bubble, l.folder, l.window].map(stage::target);
        fits &= all.iter().all(|r| r.x >= 0. && r.y >= 0. && r.right() <= width && r.bottom() <= full) && all[0].right() < all[1].x && all[1].right() < all[2].x;
    }
    r.check("Bubble, Ordner und Fenster passen in jeder Größe nebeneinander auf die Bühne", fits, "");
    resize(760.);
    shot("window-settings.png")?;
    w.close();
    r.check("Schließen entfernt das Verwaltungsfenster", a.settings().is_none(), "");
    let f = open(0).ok_or_else(|| Fault::operation("Ordner fehlt."))?;
    let b = sys::bounds(f.hwnd());
    r.check("Die Vorschau entspricht der echten Rasterhöhe und -breite", near(b.width / f.scale.get(), expected.width, 2.) && near(b.height / f.scale.get(), expected.height, 2.), show(b));
    let p = f.pixels().unwrap();
    let one = alpha(&p, p.width / 2, p.height - 8);
    let g = open(1).unwrap();
    let q = g.pixels().unwrap();
    r.check("Größe und Transparenz gelten auch für den anderen Ordner", q.width == p.width && alpha(&q, q.width / 2, q.height - 8) == one, format!("{one}/{}", alpha(&q, q.width / 2, q.height - 8)));
    Ok(())
}
fn corners_clear(p: &Pixels, d: usize) -> bool {
    let (w, h) = (p.width - 1, p.height - 1);
    [(d, d), (w - d, d), (d, h - d), (w - d, h - d)].iter().all(|(x, y)| alpha(p, *x, *y) == 0)
}
fn bottom_alpha() -> u8 {
    app().flyout().and_then(|f| f.pixels()).map_or(0, |p| alpha(&p, p.width / 2, p.height - 8))
}
/// Senkrechte Kante in der Mitte, schwarz links und weiß rechts
fn edge(n: usize) -> Pixels {
    let mut p = Pixels::new(n, n);
    for (i, v) in p.data.chunks_exact_mut(4).enumerate() {
        let c = if i % n < n / 2 { 0 } else { 255 };
        v.copy_from_slice(&[c, c, c, 255]);
    }
    p
}
fn folder_glass(r: &Report, a: &App) -> Res<()> {
    let f = open(0).unwrap();
    r.check("Ordner verwendet eine transparente Alpha-Fläche", style(f.hwnd()).1 & WS_EX_LAYERED.0 != 0, "");
    r.check("Ordner-Außenecken sind tatsächlich transparent gerendert", corners_clear(&f.pixels().unwrap(), 1), "");
    // Ohne eigene Werte folgt der Ordner der Bubble, wie in Ständen aus älteren Versionen.
    set(|s| (s.folder_style, s.glass) = (None, 0.45));
    a.apply_appearance();
    let clear = bottom_alpha();
    set(|s| s.glass = 0.85);
    a.apply_appearance();
    let matte = bottom_alpha();
    r.check("Klar und Matt unterscheiden sich sichtbar im gerenderten Material", matte as i32 - clear as i32 > 30, format!("Klar-Alpha={clear}, Matt-Alpha={matte}"));
    a.show_settings();
    let w = window();
    w.select_scope(Scope::Folder);
    run::wait(600.);
    let kit = w.kit().clone();
    let (opacity, mini) = (stored().window_opacity, stored().opacity);
    let moves = || {
        slide(("transparenz", 2), 80.);
        stored().window_opacity != opacity
    };
    kit.press((settings::GLASS, 3));
    run::wait(100.);
    r.check("Milchglas ist die vierte Glasart des Ordners und sperrt seine Transparenz", stored().frosted_folders && !moves() && stored().opacity == mini, "");
    r.check("Milchglas wird ohne Änderung der normalen Transparenz gespeichert", on_disk()?.settings.frosted_folders && on_disk()?.settings.window_opacity == opacity, "");
    shot("frosted-folder-settings.png")?;
    kit.press((settings::GLASS, 1));
    run::wait(100.);
    r.check("Eine andere Glasart stellt die ursprüngliche Ordnertransparenz wieder her", !stored().frosted_folders && stored().window_opacity == opacity && moves(), "");
    set(|s| (s.folder_style, s.window_opacity, s.frosted_folders) = (None, opacity, true));
    a.apply_appearance();
    run::wait(100.);
    let place = sys::bounds(w.hwnd());
    sys::place(w.hwnd(), place.x + 40., place.y + 24.);
    let closed = sys::bounds(w.hwnd());
    w.close();
    run::wait(200.);
    let f = open(0).unwrap();
    let allowed = !sys::high_contrast() && sys::transparency();
    r.check("Milchglas übernimmt den tatsächlichen Hintergrund bei erlaubter Windows-Transparenz", f.frosted && (!allowed || f.has_sample()), "");
    let soft = glass::soften(&edge(160), 24.);
    let at = |x: usize| soft.data[(80 * 160 + x) * 4] as i32;
    r.check("Milchglas weichzeichnet den Hintergrund, ohne ihn durch eine einfarbige Fläche zu ersetzen", (at(79) - at(80)).abs() < 40 && at(128) - at(32) > 180, format!("{} {} {} {}", at(32), at(79), at(80), at(128)));
    r.check("Milchglas beschneidet alle vier Ecken", corners_clear(&f.pixels().unwrap(), 1), "");
    let before = f.pixels().unwrap();
    let glass = stored().glass;
    set(|s| s.glass = 0.45);
    a.state.borrow_mut().groups[0].color = Some("#FF0000".into());
    a.apply_appearance();
    let p = f.pixels().unwrap();
    r.check("Milchglas übernimmt weder Miniaturfarbe noch gemeinsamen Klar-Matt-Stil", p.data == before.data, "");
    set(|s| s.glass = glass);
    a.state.borrow_mut().groups[0].color = None;
    set(|s| s.corner_roundness = 45.);
    a.apply_appearance();
    let p = f.pixels().unwrap();
    r.check("Milchglas übernimmt starke Rundung", alpha(&p, 12, 12) == 0 && corners_clear(&p, 1), "");
    set(|s| s.corner_roundness = 0.);
    a.apply_appearance();
    r.check("Null Rundung ist auch bei Milchglas wirklich rechteckig", alpha(&f.pixels().unwrap(), 1, 1) > 0, "");
    set(|s| s.corner_roundness = 18.);
    a.apply_appearance();
    r.check("Milchglas erfasst den Hintergrund einmal pro Öffnen und nicht bei Regleränderungen", f.captures.get() == 1, f.captures.get());
    set(|s| s.frosted_folder_opacity = 0.);
    a.apply_appearance();
    r.check("Alter vollständig transparenter Milchglaswert kann den neuen Effekt nicht unsichtbar machen", stored().folder_opacity() == 0.55, stored().folder_opacity());
    set(|s| s.frosted_folders = false);
    a.apply_appearance();
    run::wait(200.);
    settle();
    r.check("Milchglas aus stellt den bisherigen transparenten Ordnermodus vollständig wieder her", a.flyout().is_some_and(|f| !f.frosted) && bottom_alpha() == matte && stored().window_opacity == opacity, format!("{}/{matte}", bottom_alpha()));
    set(|s| s.window_opacity = 0.);
    a.apply_appearance();
    let p = a.flyout().and_then(|f| f.pixels()).unwrap();
    r.check("100 Prozent Transparenz entfernt Ordnerfläche und Rahmen bei sichtbaren Icons", alpha(&p, p.width / 2, p.height - 8) == 0 && alpha(&p, p.width / 2, p.height - 1) == 0 && p.data.chunks_exact(4).any(|c| c[3] == 255), "");
    set(|s| (s.glass, s.window_opacity) = (0.55, 0.63));
    a.apply_appearance();
    a.close_flyout();
    quiet();
    a.show_settings();
    r.check("Verwaltung öffnet sich dort, wo sie geschlossen wurde", same(sys::bounds(window().hwnd()), closed), format!("{} / {}", show(closed), show(sys::bounds(window().hwnd()))));
    Ok(())
}
/// Glaslinse: bricht an den Kanten, lässt die Mitte stehen und verändert ohne Stärke nichts an der Form.
fn liquid(r: &Report, a: &App) -> Res<()> {
    let kit = window().kit().clone();
    for (scope, part) in [(Scope::Bubble, Part::Bubble), (Scope::Folder, Part::Folder)] {
        window().select_scope(scope);
        run::wait(600.);
        let slider = ("staerke", 1 + (part == Part::Folder) as usize);
        let before = stored().style(part).strength;
        slide(slider, 33.);
        let locked = stored().style(part).strength == before;
        kit.press((settings::GLASS, 2));
        run::wait(200.);
        slide(slider, 50.);
        r.check("Liquid einschalten gibt den Regler für die Stärke frei", locked && stored().style(part).liquid && stored().style(part).strength == 0.5, format!("{part:?}"));
    }
    shot("liquid-settings.png")?;
    window().close();
    let b = bubble(0);
    let area = b.tile_bounds();
    let free = under(area.center().0, area.center().1) == b.hwnd();
    if free {
        r.check("Miniatur bricht den echten Hintergrund", wait_until(6000., || b.has_lens()), "");
    } else {
        r.skip("Liquid-Linse der Miniatur: die Miniatur war von einem anderen Fenster verdeckt");
    }
    let f = open(0).unwrap();
    let allowed = !sys::high_contrast() && sys::transparency();
    r.check("Liquid-Ordner bricht den echten Hintergrund aus genau einer Aufnahme", f.liquid && (!allowed || f.has_sample()) && f.captures.get() == 1, f.captures.get());
    r.check("Liquid-Ordner hat saubere Ecken", corners_clear(&f.pixels().unwrap(), 1), "");
    a.close_flyout();
    quiet();
    set(|s| (s.liquid_glass, s.folder_style) = (false, None));
    a.apply_appearance();
    r.check("Liquid aus entfernt die Linse", !bubble(0).has_lens(), "");
    // Rechenweg an einem gemalten Muster
    let mut p = Pixels::new(320, 240);
    for (i, v) in p.data.chunks_exact_mut(4).enumerate() {
        let (x, y) = (i % 320, i / 320);
        let c = if (x / 10 + y / 10) % 2 == 0 { 230 } else { 30 };
        v.copy_from_slice(&[c, (x * 255 / 320) as u8, (y * 255 / 240) as u8, 255]);
    }
    let options = look::liquid(&BubbleSettings { liquid_glass: true, liquid_strength: 0.5, ..Default::default() }, Part::Bubble, None, 30., 1.);
    let lens = glass::render(&glass::prepare(&p, 1., 0., 0.), 60., 40., 200, 160, &options, 1.);
    let half = glass::render(&glass::prepare(&p, 1., 0., 0.), 60., 40., 200, 160, &options, 0.5);
    r.check("Liquid Glass rechnet volle und halbe Auflösung für dieselbe Fläche", lens.width == 200 && half.width == 100, format!("{}/{}", lens.width, half.width));
    save(&lens, "liquid-lens.png")
}
fn miniature(r: &Report, a: &App) -> Res<()> {
    a.show_settings();
    let w = window();
    w.select_scope(Scope::Bubble);
    run::wait(600.);
    slide(("transparenz", 1), 82.);
    let s = stored();
    r.check("Miniaturtransparenz gilt für alle und lässt den Ordnerwert unverändert", near(s.opacity, 0.18, 0.001) && near(s.window_opacity, 0.63, 0.001) && a.state.borrow().groups.iter().all(|g| g.opacity.is_none()), "");
    slide(("transparenz", 1), 100.);
    r.check("Miniaturtransparenz bis 100 Prozent ohne Änderung am Ordner", stored().opacity == 0. && near(stored().window_opacity, 0.63, 0.001), stored().opacity);
    slide(("groesse", 1), 120.);
    let s = stored();
    r.check("Miniatur-Größenregler skaliert alle Desktop-Bubbles und ihre Rundung", a.bubbles().iter().all(|b| near(b.window_bounds().width / sys::scale(b.hwnd()), 148., 1.)) && near(s.bubble_corner_radius, 120. * 0.18, 0.001), "");
    set(|s| (s.opacity, s.window_opacity, s.miniature_size, s.tile_size, s.corner_roundness, s.folder_style) = (0.35, 0.35, 76., 116., 14., None));
    a.apply_appearance();
    window().close();
    run::wait(300.);
    r.check("Verwaltung geschlossen, Desktop-Bubbles bleiben sichtbar", a.bubbles().iter().all(|b| unsafe { IsWindowVisible(b.hwnd()).as_bool() }), "");
    Ok(())
}
fn opening(r: &Report, a: &App) -> Res<()> {
    quiet();
    run::wait(300.);
    let b = bubble(0);
    a.toggle(&b);
    run::wait(120.);
    let f = a.flyout();
    let early = f.as_ref().is_some_and(|f| f.opening());
    if early {
        a.toggle(&b);
    }
    run::wait(700.);
    settle();
    r.check("Klick während des Öffnens lässt die Animation ungestört zu Ende laufen", !early || f.is_some_and(|f| a.is_current(&f) || !f.is_active()), "");
    let f = if a.has_flyout() { a.flyout().unwrap() } else { open(0).unwrap() };
    r.check("Flyout öffnet", unsafe { IsWindowVisible(f.hwnd()).as_bool() }, "");
    r.check("Mini-Bubble während geöffnetem Raster ausgeblendet", b.expanded.get(), "");
    let (anchor, popup) = (b.window_bounds(), sys::bounds(f.hwnd()));
    let work = sys::monitor_at(anchor.center().0, anchor.center().1).work;
    let (x, y) = geometry::flyout(anchor, popup.width, popup.height, work);
    r.check("Raster mittig über Bubble und im Arbeitsbereich", near(popup.x, x, 2.) && near(popup.y, y, 2.), format!("{} erwartet {x:.0},{y:.0}", show(popup)));
    save(&f.pixels().unwrap(), "flyout-light.png")?;
    r.check("Flyout ohne Taskbar", style(f.hwnd()).1 & WS_EX_TOOLWINDOW.0 != 0, "");
    // Jede Bewegung beginnt und endet auf den Symbolen, wie sie die Miniatur selbst zeichnet.
    let (tile_at, grid) = (b.tile_bounds(), b.grid());
    let worst = b.icons.borrow().iter().enumerate().filter_map(|(i, icon)| icon.as_ref().map(|c| (i, c.aspect()))).map(|(i, aspect)| {
        let c = fit(grid.cell(tile_at, i), aspect);
        if tile_at.contains(c.x, c.y) && tile_at.contains(c.right() - 0.01, c.bottom() - 0.01) { 0. } else { 1. }
    }).fold(0f64, f64::max);
    r.check("Fliegende Symbole starten und landen in der Glasfläche der Miniatur", worst == 0., "");
    Ok(())
}
fn order(group: Guid) -> Vec<Guid> {
    app().group(group).map(|g| g.items.iter().map(|e| e.id).collect()).unwrap_or_default()
}
fn sorting(r: &Report, a: &App) -> Res<()> {
    let f = if let Some(f) = a.flyout() { f } else { open(0).unwrap() };
    let h = f.hwnd();
    let before = order(f.group);
    let last = before.len() - 1;
    let (p, q) = (tile(&f, 0), tile(&f, last));
    unsafe {
        let _ = SetForegroundWindow(h);
    }
    if !f.is_active() {
        r.skip("Sortieren durch Halten: der Ordner bekam den Eingabefokus nicht");
        return Ok(());
    }
    mouse(h, WM_LBUTTONDOWN, p.0, p.1);
    r.check("Gedrückthalten startet zunächst nur den 500-ms-Timer", f.hold.get() != 0 && !f.sorting.get(), "");
    // Außerhalb loslassen: weder Start noch Sortieren
    mouse(h, WM_LBUTTONUP, q.0, q.1);
    run::wait(600.);
    r.check("Kurzer Klick aktiviert keinen Sortiermodus", !f.sorting.get() && f.hold.get() == 0, "");
    mouse(h, WM_LBUTTONDOWN, p.0, p.1);
    run::wait(650.);
    r.check("Langes Halten aktiviert Sortieren und greift das Symbol", f.sorting.get() && f.picked.get() == Some(0), "");
    let one = f.pixels().unwrap();
    run::wait(70.);
    r.check("Sortiermodus lässt die Symbole wackeln", f.pixels().unwrap().data != one.data || !look::animations(&stored()), "");
    mouse(h, WM_LBUTTONUP, p.0, p.1);
    r.check("Loslassen auf dem eigenen Platz ändert nichts und startet nichts", f.sorting.get() && order(f.group) == before && !f.closed(), "");
    mouse(h, WM_LBUTTONDOWN, p.0, p.1);
    r.check("Im Sortiermodus greift der nächste Druck sofort ein Symbol", f.picked.get() == Some(0), "");
    mouse(h, WM_MOUSEMOVE, (p.0 + q.0) / 2., (p.1 + q.1) / 2.);
    mouse(h, WM_MOUSEMOVE, q.0, q.1);
    run::wait(200.);
    save(&f.pixels().unwrap(), "sorting.png")?;
    mouse(h, WM_LBUTTONUP, q.0, q.1);
    let mut want = before.clone();
    want.swap(0, last);
    let disk: Vec<Guid> = store::read(&a.store.path)?.groups[0].items.iter().map(|e| e.id).collect();
    r.check("Ablegen tauscht nur die beiden Plätze und aktualisiert die gespeicherte Reihenfolge", order(f.group) == want && disk == want, "");
    run::wait(700.);
    r.check("Nach Platztausch bleibt Sortieren aktiv und die Anzahl gleich", f.sorting.get() && order(f.group).len() == before.len(), "");
    mouse(h, WM_LBUTTONDOWN, p.0, p.1);
    mouse(h, WM_MOUSEMOVE, p.0 - 500., p.1 - 500.);
    mouse(h, WM_LBUTTONUP, p.0 - 500., p.1 - 500.);
    r.check("Loslassen außerhalb des Ordners bricht den Griff ohne Platztausch ab", f.sorting.get() && f.picked.get().is_none() && order(f.group) == want, "");
    key(h, VK_ESCAPE);
    r.check("Esc beendet zuerst das Sortieren und lässt den Ordner offen", !f.sorting.get() && !f.closed(), "");
    a.swap_entries(f.group, before[0], before[last]);
    f.refresh();
    r.check("Rücktausch stellt die Reihenfolge wieder her", order(f.group) == before, "");
    sys::pretend_cursor(None);
    Ok(())
}
fn closing(r: &Report, a: &App) -> Res<()> {
    let f = if let Some(f) = a.flyout() { f } else { open(0).unwrap() };
    let ((x, y), k) = (f.at.get(), f.scale.get());
    let spot = (x + 8. * k, y + sys::bounds(f.hwnd()).height / 2.);
    mouse(f.hwnd(), WM_LBUTTONDOWN, spot.0, spot.1);
    mouse(f.hwnd(), WM_LBUTTONUP, spot.0, spot.1);
    sys::pretend_cursor(None);
    quiet();
    r.check("Klick auf eine leere Stelle im Ordner faltet ihn zu", f.closed() && !a.has_flyout(), "");
    r.check("Mini-Bubble nach Schließen wieder sichtbar", !bubble(0).expanded.get(), "");
    let f = open(0).unwrap();
    key(f.hwnd(), VK_ESCAPE);
    quiet();
    r.check("Esc schließt den Ordner", f.closed(), "");
    // Schließen mitten im Öffnen kehrt die Bewegung um.
    a.open(&bubble(0));
    run::wait(140.);
    let f = a.flyout();
    a.close_flyout();
    quiet();
    r.check("Schließen während des Öffnens kehrt die Bewegung um", f.is_none_or(|f| f.closed()) && !bubble(0).expanded.get() && !motion::active(), "");
    a.show_settings();
    let f = open(0).unwrap();
    if f.is_active() {
        unsafe {
            let _ = SetForegroundWindow(window().hwnd());
        }
        run::wait(250.);
        quiet();
        r.check("Fokuswechsel schließt Flyout", !a.has_flyout(), "");
    } else {
        r.skip("Fokuswechsel schließt Flyout: der Ordner bekam den Eingabefokus nicht");
        a.close_flyout();
    }
    window().close();
    quiet();
    // Beim Klick auf den Desktop meldet Windows das Verlassen, bevor es den Vordergrund umstellt.
    let f = open(0).unwrap();
    sys::pretend_foreground(Some(f.hwnd()));
    unsafe {
        SendMessageW(f.hwnd(), WM_ACTIVATE, Some(WPARAM(1)), Some(LPARAM(0)));
        SendMessageW(f.hwnd(), WM_ACTIVATE, Some(WPARAM(0)), Some(LPARAM(0)));
    }
    run::wait(50.);
    let left = f.folding();
    sys::pretend_foreground(None);
    r.check("Verlassen zählt sofort, auch wenn Windows den Vordergrund erst danach umstellt", left, "");
    a.close_flyout();
    quiet();
    // Ordner, dem Windows den Vordergrund verweigert hat: Der Klick daneben kommt über einen anderen Weg an.
    let f = open(0).unwrap();
    let area = sys::monitor_at(f.at.get().0, f.at.get().1).work;
    f.clicked(f.at.get().0 as i32 + 30, f.at.get().1 as i32 + 30);
    let kept = !f.folding();
    f.clicked(area.x as i32 + 3, area.y as i32 + 3);
    r.check("Klick auf den leeren Desktop schließt sofort, auch wenn der Ordner nie aktiv war", kept && f.folding(), "");
    quiet();
    set(|s| (s.auto_close_folders, s.auto_close_seconds) = (true, 1));
    let f = open(0).unwrap();
    sys::pretend_cursor(Some((-30000, -30000)));
    f.arm_auto_close();
    r.check("Automatisches Schließen zählt ohne Maus auf dem Ordner", f.auto_close_armed(), "");
    run::wait(1600.);
    quiet();
    r.check("Ordner schließt sich nach der eingestellten Zeit ohne Maus selbst", f.closed(), "");
    let f = open(0).unwrap();
    let c = sys::bounds(f.hwnd()).center();
    sys::pretend_cursor(Some((c.0 as i32, c.1 as i32)));
    f.arm_auto_close();
    let over = under(c.0, c.1) == f.hwnd();
    r.check("Mit der Maus auf dem Ordner läuft keine Zeit ab", !over || !f.auto_close_armed(), "");
    sys::pretend_cursor(None);
    set(|s| (s.auto_close_folders, s.auto_close_seconds) = (false, 5));
    a.close_flyout();
    quiet();
    Ok(())
}
fn lifetime(r: &Report, a: &App) -> (f64, f64, u32, u32, f64) {
    let cycle = || {
        let start = Instant::now();
        a.open(&bubble(0));
        run::wait(1.);
        let t = start.elapsed().as_secs_f64() * 1000.;
        a.close_flyout();
        run::wait(1.);
        t
    };
    let mut result = (0., 0., 0, 0, 0.);
    for (name, frosted, liquid, n) in [("Milchglas", true, false, 12), ("Liquid", false, true, 12), ("Normal", false, false, 60)] {
        set(|s| (s.frosted_folders, s.liquid_glass) = (frosted, liquid));
        a.apply_appearance();
        (0..5).for_each(|_| {
            cycle();
        });
        quiet();
        run::wait(200.);
        let (handles, gui, memory) = (diagnostics::handles(), sys::gui_resources(), diagnostics::memory().1);
        let mut times: Vec<f64> = (0..n).map(|_| cycle()).collect();
        quiet();
        run::wait(300.);
        times.sort_by(f64::total_cmp);
        let (after, gui2, memory2) = (diagnostics::handles(), sys::gui_resources(), diagnostics::memory().1);
        let grown = (memory2 as f64 - memory as f64) / 1048576.;
        r.check(&format!("{n} Öffnen/Schließen-Zyklen ({name}) schließen vollständig"), !a.has_flyout() && !motion::active() && run::moving() == 0, format!("laufende Bewegungen={}", run::moving()));
        r.check(&format!("Keine wachsenden Handles oder Fensterobjekte ({name})"), after as i32 - (handles as i32) < 25 && gui2.0 as i32 - (gui.0 as i32) < 10 && gui2.1 as i32 - (gui.1 as i32) < 10, format!("Handles {handles}→{after}, GDI {}→{}, USER {}→{}", gui.0, gui2.0, gui.1, gui2.1));
        r.check(&format!("Kein wachsender Speicher ({name})"), grown < 6., format!("{grown:.1} MiB"));
        result = (times[n / 2], times[n - 1], handles, after, grown);
    }
    result
}
fn links(r: &Report, a: &App) -> Res<()> {
    let note = a.state.borrow().groups[0].items[0].target.clone();
    let path = combine(&a.data, "Editor-Test.lnk");
    let _ = std::fs::remove_file(&path);
    shell::create_link(&note, &path)?;
    r.check(".lnk-Ziel aufgelöst", ends_ic(&shell::read_link(&path)?.target, "notepad.exe"), "");
    let blank = combine(&a.data, "\u{A0}\u{A0}.lnk");
    let _ = std::fs::remove_file(&blank);
    shell::create_link(&note, &blank)?;
    let name = shell::friendly_name(&blank).unwrap_or_default();
    r.check("App-Name trotz leerem Verknüpfungsnamen ermittelt", !name.trim().is_empty() && name != "Unbenannt", name);
    r.check("Unbenannte Originalverknüpfung erhalten", files::is_file(&blank), "");
    let (marker, link) = (combine(&a.data, "launch-probe.txt"), probe(&a.data));
    let _ = std::fs::remove_file(&marker);
    shell::create_link_with(&diagnostics::executable(), &format!("--launch-probe \"{marker}\""), &link)?;
    let hash = files::hash(&link)?;
    let entry = targets::create(&link, None)?;
    a.launch(&entry)?;
    let done = wait_until(8000., || files::is_file(&marker));
    run::wait(100.);
    r.check(".lnk startet Ziel mit Originalargumenten", done && std::fs::read_to_string(&marker)? == "DesktopBubbles launch probe", "");
    r.check("Start verändert .lnk nicht", files::hash(&link)? == hash, "");
    Ok(())
}
fn probe(data: &str) -> String {
    combine(data, "Launch-Probe.lnk")
}
fn dragging(r: &Report, a: &App) -> Res<()> {
    let desk = combine(&a.data, "drag-fixture-desktop");
    std::fs::create_dir_all(&desk)?;
    let link = probe(&a.data);
    let (one, two) = first();
    let entry = targets::create(&link, Some("Start-Probe"))?;
    let mut out = Outgoing::new(&a.data, one, &entry, &link, Some(&desk))?;
    r.check("Herausziehen verwendet echte unabhängige .lnk-Kopie", out.file != link && files::is_file(&out.file) && files::hash(&out.file)? == files::hash(&link)?, "");
    let data = out.pack()?;
    r.check("Natives CF_HDROP enthält ausschließlich die Exportkopie", drag::dropped_files(&data) == vec![out.file.clone()], "");
    r.check("Interner Drag-Token wird als native Bytes übertragen", drag::token(&data).as_deref() == Some(&out.token), "");
    r.check("Drag-Abbruch bestätigt keine Entfernung", !out.acknowledged() && !out.on_desktop(), "");
    files::copy_new(&out.file, &out.desktop_path)?;
    r.check("Exportbestätigung prüft tatsächliche Desktop-Datei", out.on_desktop(), "");
    files::write(&out.desktop_path, b"changed", false)?;
    r.check("Veränderte Zieldatei bestätigt keinen Export", !out.on_desktop(), "");
    // Verschieben zwischen eigenen Bubbles
    let moved = a.state.borrow().groups[0].items[0].id;
    a.pretend_drag(Some((out.token.clone(), one, moved)));
    r.check("Ablegen im eigenen Ordner ist ausgeschlossen, in einem anderen verschiebt es", a.drop_effect(&data, one) == 0 && a.drop_effect(&data, two) == 2, "");
    a.receive_drop(two, &data, false, None);
    r.check("Eintrag wechselt die Bubble", order(two).contains(&moved) && !order(one).contains(&moved), "");
    a.pretend_drag(Some((out.token.clone(), two, moved)));
    a.receive_drop(one, &data, false, Some(0));
    r.check("Eintrag landet beim Zurückziehen am gewählten Platz", order(one).first() == Some(&moved) && order(two).is_empty(), "");
    a.pretend_drag(None);
    r.check("Fremde Dateien werden kopiert angenommen", a.drop_effect(&data, two) == 1, "");
    a.receive_drop(two, &data, false, None);
    run::wait(200.);
    let got = a.group(two).unwrap().items;
    r.check("Abgelegte Verknüpfung wird übernommen", got.len() == 1 && targets::is_managed(&got[0].target), format!("{}", got.len()));
    if let Some(e) = got.first() {
        a.delete_entry(two, e.id);
    }
    let note = a.state.borrow().groups[0].items[0].clone();
    let program = Outgoing::new(&a.data, one, &note, &note.target, Some(&desk))?;
    r.check("Programm wird als .lnk exportiert, nicht als EXE verschoben", program.file.ends_with(".lnk") && ends_ic(&shell::read_link(&program.file)?.target, "notepad.exe"), "");
    let back = program.write_to_desktop()?;
    r.check("Desktop-Rückgabe erzeugt eine funktionsfähige Programmverknüpfung", files::is_file(&back) && ends_ic(&shell::read_link(&back)?.target, "notepad.exe"), "");
    r.check("Wiederholte Rückgabe verwendet dieselbe geprüfte Kopie", program.write_to_desktop()? == back, "");
    let back = out.write_to_desktop()?;
    r.check("Desktop-Rückgabe überschreibt keine gleichnamige Datei", back != out.desktop_path && std::fs::read(&out.desktop_path)? == b"changed" && files::hash(&back)? == out.hash, "");
    out.cleanup();
    program.cleanup();
    let web = targets::create("https://example.com", Some("Website"))?;
    let kept = targets::create(&link, Some("Bleibt erhalten"))?;
    a.edit(|s| {
        targets::add(&s.settings, &mut s.groups[1], web.clone())?;
        targets::add(&s.settings, &mut s.groups[1], kept.clone())
    })?;
    let path = a.return_to_desktop(two, web.id, Some(&desk))?;
    r.check("Aus Gruppe entfernen schreibt URL vor dem Entfernen auf den Desktop", std::fs::read_to_string(&path)?.contains("URL=https://example.com") && !order(two).contains(&web.id), "");
    let failed = a.return_to_desktop(two, kept.id, Some(&path)).is_err();
    r.check("Fehlgeschlagene Desktop-Rückgabe erhält den Gruppeneintrag", failed && order(two).contains(&kept.id) && files::is_file(&link), "");
    a.delete_entry(two, kept.id);
    Ok(())
}
fn menus(r: &Report, a: &App) -> Res<()> {
    let (one, _) = first();
    let missing = targets::create(&combine(&a.data, "missing-shortcut.lnk"), Some("Defekter Eintrag"))?;
    a.edit(|s| targets::add(&s.settings, &mut s.groups[0], missing.clone()))?;
    a.changed(false);
    let f = open(0).unwrap();
    let mut items = f.entry_menu(missing.id);
    let names: Vec<&str> = items.iter().map(|i| i.text.as_str()).collect();
    r.check("Symbolmenü bietet Starten, Zurück zum Desktop und Aus Gruppe löschen", names == ["Starten", "Zurück zum Desktop", "Aus Gruppe löschen"], names.join(", "));
    if let Some(act) = items.pop().and_then(|i| i.action) {
        act();
    }
    r.check("Defekter Eintrag lässt sich über das echte Symbolmenü dauerhaft löschen", !order(one).contains(&missing.id) && !on_disk()?.entries().any(|e| e.id == missing.id), "");
    a.close_flyout();
    quiet();
    // Menü der Miniatur wirklich öffnen, mit den Pfeiltasten durchlaufen und wieder schließen
    let b = bubble(0);
    let done = Rc::new(Cell::new((false, 0)));
    let flag = done.clone();
    let rest = Rc::new(Cell::new((0, 0)));
    let after = rest.clone();
    run::after(500., move || {
        flag.set((menu::is_open(), menu::windows().len()));
        if let Some(h) = menu::windows().first() {
            for vk in [VK_DOWN, VK_DOWN, VK_DOWN, VK_DOWN, VK_RIGHT] {
                menu::key(*h, vk);
            }
        }
        let flag = flag.clone();
        run::after(300., move || {
            flag.set((flag.get().0, menu::windows().len()));
            for (i, p) in menu::pictures().iter().enumerate() {
                let _ = save(p, &format!("menu-{i}.png"));
            }
            // Ruhende Maus: Untermenü bleibt offen. Echte Bewegung auf einen anderen Eintrag: Untermenü schließt.
            if let Some(h) = menu::windows().first().copied() {
                let (at, b) = (sys::cursor(), sys::bounds(h));
                mouse(h, WM_MOUSEMOVE, at.0 as f64, at.1 as f64);
                let still = menu::windows().len();
                mouse(h, WM_MOUSEMOVE, b.x + 40., b.y + 14.);
                after.set((still, menu::windows().len()));
            }
            menu::dismiss();
        });
    });
    let c = b.tile_bounds().center();
    sys::pretend_cursor(Some((c.0 as i32, c.1 as i32)));
    menu::show(crate::ui::bubble::actions(one, true));
    sys::pretend_cursor(None);
    r.check("Miniaturmenü öffnet, klappt das Untermenü auf und schließt", done.get() == (true, 2) && !menu::is_open(), format!("{:?}", done.get()));
    r.check("Untermenü bleibt bei ruhender Maus offen und schließt bei echter Bewegung", rest.get() == (2, 1), format!("{:?}", rest.get()));
    Ok(())
}
fn storage(r: &Report, a: &App) -> Res<()> {
    let (source, user) = (combine(&a.data, "read-only-storage"), combine(&a.data, "user-storage"));
    std::fs::create_dir_all(&source)?;
    let path = combine(&source, "groups.json");
    let dead = targets::create(&combine(&a.data, "dead.exe"), None)?;
    let mut state = BubbleState { groups: vec![BubbleGroup { id: Guid::new(), items: vec![dead], ..Default::default() }], ..Default::default() };
    store::StateStore::new(&path).save(&mut state)?;
    let before = std::fs::read(&path)?;
    let protect = |on: bool| -> Res<()> {
        let mut p = std::fs::metadata(&path)?.permissions();
        p.set_readonly(on);
        std::fs::set_permissions(&path, p)?;
        Ok(())
    };
    protect(true)?;
    let work = || -> Res<()> {
        let place = DataLocation::select(&source, &user, &location::is_writable)?;
        place.prepare()?;
        r.check("Echte schreibgeschützte Konfiguration wird ins Benutzerprofil umgeleitet", place.redirected && location::is_writable(&place.path), "");
        let own = Rc::new(store::StateStore::new(&combine(&place.path, "groups.json")));
        let mut s = own.load()?;
        let vault = Rc::new(ShortcutVault::new(&place.path, Rc::new(Platform::new(Some(combine(&a.data, "storage-desktop")))))?);
        let keep = own.clone();
        let at = At { group: s.groups[0].id, entry: s.groups[0].items[0].id };
        ShortcutManager::new(vault, Box::new(move |s| keep.save(s))).remove_from_group(&mut s, at)?;
        r.check("Löschen nach Speicherumleitung bleibt nach Neustart gespeichert", own.load()?.groups[0].items.is_empty() && std::fs::read(&path)? == before, "");
        r.check("Neustart kopiert den entfernten Eintrag nicht aus der geschützten Quelle zurück", DataLocation::select(&source, &user, &location::is_writable)?.path == place.path, "");
        Ok(())
    };
    let result = work();
    protect(false)?;
    result
}
fn vault(r: &Report, a: &App) -> Res<()> {
    let (desk, data) = (combine(&a.data, "fixture-desktop"), combine(&a.data, "fixture-vault"));
    std::fs::create_dir_all(&desk)?;
    let (link, marker) = (probe(&a.data), combine(&a.data, "launch-probe.txt"));
    let original = files::hash(&link)?;
    let platform = Rc::new(Platform::new(Some(desk.clone())));
    let vault = Rc::new(ShortcutVault::new(&data, platform.clone())?);
    let own = store::StateStore::new(&combine(&data, "groups.json"));
    let m = ShortcutManager::new(vault.clone(), Box::new(move |s| own.save(s)));
    let g = Guid::new();
    let mut s = BubbleState { groups: vec![BubbleGroup { id: g, name: "Vault-Test".into(), ..Default::default() }], ..Default::default() };
    let source = combine(&desk, "Launcher.lnk");
    files::copy_new(&link, &source)?;
    r.check("Native Copy-Prüfung erhält Ziel, Argumente und Arbeitsverzeichnis", platform.validate_relocated_shortcut(&link, &source)?, "");
    let warning = m.add(&mut s, g, &source, false)?;
    let entry = s.groups[0].items[0].clone();
    let kept = m.resolve(&entry.target)?;
    r.check("Native Übernahme entfernt genau das gesicherte Desktop-Original", warning.is_none() && !files::is_file(&source) && files::is_file(&kept), warning.unwrap_or_default());
    r.check("Gespeicherte .lnk behält alle Bytes", files::hash(&kept)? == original, "");
    std::fs::remove_file(&marker)?;
    shell::launch(&kept)?;
    r.check("Übernommene .lnk startet nach Entfernen des Originals", wait_until(8000., || files::is_file(&marker)), "");
    m.remove(&mut s, At { group: g, entry: entry.id })?;
    r.check("Native Wiederherstellung erhält Originalbytes", files::is_file(&source) && files::hash(&source)? == original, "");
    let locked = combine(&desk, "Gesperrt.lnk");
    files::copy_new(&link, &locked)?;
    {
        use std::os::windows::fs::OpenOptionsExt;
        let _held = std::fs::OpenOptions::new().read(true).share_mode(1).open(&locked)?;
        let warning = m.add(&mut s, g, &locked, false)?;
        r.check("Gesperrtes Desktop-Original bleibt bei nativer Übernahme erhalten", warning.is_some() && files::is_file(&locked), "");
    }
    let changed = combine(&desk, "Changed.lnk");
    files::copy_new(&link, &changed)?;
    r.check("Native Löschung lehnt geänderten Hash ab", platform.delete_original_if_unchanged(&changed, &"0".repeat(64)).is_err() && files::is_file(&changed), "");
    let web = combine(&desk, "Web.url");
    files::write(&web, b"[InternetShortcut]\r\nURL=https://example.com\r\n", true)?;
    m.add(&mut s, g, &web, false)?;
    r.check(".url wird geprüft und übernommen, ohne sie zu öffnen", !files::is_file(&web), "");
    let outside = combine(&data, "Extern.lnk");
    files::copy_new(&link, &outside)?;
    m.add(&mut s, g, &outside, false)?;
    let target = s.groups[0].items.last().unwrap().target.clone();
    let stayed = files::is_file(&outside);
    std::fs::remove_file(&outside)?;
    r.check("Link außerhalb des persönlichen Desktops wird unabhängig kopiert", stayed && files::is_file(&m.resolve(&target)?) && !vault.owns_desktop_original(&target), "");
    let packed = combine(&data, "roundtrip.bubbles");
    bundle::export(&packed, &mut s, &vault)?;
    let b = bundle::read(&packed)?;
    let second = ShortcutVault::new(&combine(&data, "import"), platform)?;
    let mut usable = true;
    for (target, bytes) in &b.payloads {
        second.import_payload(target, bytes)?;
        usable &= files::is_file(&second.resolve(target)?) && !second.owns_desktop_original(target);
    }
    r.check("Bundle enthält nutzbare .lnk/.url ohne Desktop-Eigentum", b.payloads.len() == 3 && usable, b.payloads.len());
    Ok(())
}
fn rest(r: &Report, a: &App) -> Res<()> {
    let (one, two) = first();
    a.toggle_name(two);
    run::wait(200.);
    r.check("Bubble-Name ausblendbar, interner Name bleibt erhalten", a.group(two).is_some_and(|g| !g.show_name && g.name == "Meine Projekte"), "");
    let found: Rc<RefCell<Option<Vec<AppEntry>>>> = Rc::default();
    let slot = found.clone();
    shell::ask_store_apps(move |x| *slot.borrow_mut() = Some(x.unwrap_or_default()));
    wait_until(20000., || found.borrow().is_some());
    let apps = found.take().unwrap_or_default();
    r.check("Installierte Apps gelesen", !apps.is_empty(), apps.len());
    if let Some(store) = apps.iter().find(|e| targets::is_store(&e.target)) {
        let icon = Rc::new(Cell::new(None));
        let slot = icon.clone();
        let now = shell::icon(&store.target, 48., move |i| slot.set(Some(i.is_some())));
        r.check("Store-Icon abgerufen", now.is_some() || (wait_until(5000., || icon.get().is_some()) && icon.get() == Some(true)), "");
    }
    set(|s| s.theme = "Dark".into());
    a.apply_settings();
    a.show_settings();
    run::wait(450.);
    shot("settings-dark.png")?;
    if let Some(f) = open(0) {
        save(&f.pixels().unwrap(), "flyout-dark.png")?;
    }
    a.close_flyout();
    quiet();
    // Neu verbinden baut alle Miniaturen neu auf und lässt sie sichtbar zurück.
    let old = bubble(0).hwnd();
    a.reconnect();
    run::wait(900.);
    r.check("Neu verbinden baut die Miniaturen neu auf", a.bubbles().len() == 2 && bubble(0).hwnd() != old && unsafe { IsWindowVisible(bubble(0).hwnd()).as_bool() }, "");
    window().close();
    a.changed(false);
    r.check("Persistenz nach UI-Änderungen", on_disk()?.group(one).is_some_and(|g| g.items.len() == 4), order(one).len());
    // Ohne Eingabe und offene Fenster darf nichts mehr laufen.
    run::wait(600.);
    r.check("Ruhe: keine laufende Bewegung", run::moving() == 0, run::moving());
    let (cpu, start) = (diagnostics::cpu_seconds(), Instant::now());
    run::wait(10000.);
    let share = (diagnostics::cpu_seconds() - cpu) / start.elapsed().as_secs_f64() * 100.;
    r.check("Ruhe: unter 0,5 % eines Kerns", share < 0.5, format!("{share:.3} %"));
    Ok(())
}
// ---------------------------------------------------------------- Eigene Fenster, Rückfragen, Abläufe
/// Sichtbares Fenster dieses Programms mit diesem Titel; leerer Titel: die offene Windows-Rückfrage
fn dialog(title: &str) -> Option<HWND> {
    struct Find(String, Option<HWND>);
    unsafe extern "system" fn each(h: HWND, lp: LPARAM) -> windows::core::BOOL {
        let f = unsafe { &mut *(lp.0 as *mut Find) };
        let mut text = [0u16; 200];
        let n = unsafe { GetWindowTextW(h, &mut text) } as usize;
        let hit = if f.0.is_empty() { sys::class_name(h) == "#32770" } else { String::from_utf16_lossy(&text[..n]) == f.0 };
        if hit && unsafe { IsWindowVisible(h).as_bool() } {
            f.1 = Some(h);
        }
        true.into()
    }
    let mut f = Find(title.into(), None);
    unsafe {
        let _ = EnumThreadWindows(windows::Win32::System::Threading::GetCurrentThreadId(), Some(each), LPARAM(&raw mut f as isize));
    }
    f.1
}
/// Beantwortet die nächste Windows-Rückfrage: Ja oder zu
fn answer(yes: bool, seen: &Rc<Cell<u32>>) {
    fn look(yes: bool, seen: Rc<Cell<u32>>, tries: u32) {
        run::after(150., move || match dialog("") {
            Some(h) => {
                seen.set(seen.get() + 1);
                unsafe {
                    let _ = if yes { PostMessageW(Some(h), WM_COMMAND, WPARAM(6), LPARAM(0)) } else { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) };
                }
            }
            None if tries < 40 => look(yes, seen, tries + 1),
            None => {}
        });
    }
    look(yes, seen.clone(), 0);
}
fn write_text(h: HWND, text: &str) {
    for c in text.encode_utf16() {
        unsafe {
            SendMessageW(h, WM_CHAR, Some(WPARAM(c as usize)), Some(LPARAM(0)));
        }
    }
}
fn picture(h: HWND, name: &str) -> Res<()> {
    let b = sys::bounds(h);
    let s = crate::win::gfx::Surface::new(b.width as i32, b.height as i32);
    unsafe {
        let _ = windows::Win32::Storage::Xps::PrintWindow(h, s.dc, windows::Win32::Storage::Xps::PRINT_WINDOW_FLAGS(2));
    }
    let mut p = s.pixels();
    p.data.chunks_exact_mut(4).for_each(|c| c[3] = 255);
    save(&p, name)
}
/// Tippt `text` in das eigene Eingabefenster und bestätigt mit Enter (oder bricht mit Esc ab).
fn reply(title: &'static str, text: &'static str, accept: bool, image: &'static str) {
    run::after(500., move || {
        if let Some(h) = dialog(title) {
            write_text(h, text);
            run::after(150., move || {
                if !image.is_empty() {
                    let _ = picture(h, image);
                }
                key(h, if accept { VK_RETURN } else { VK_ESCAPE });
            });
        }
    });
}
/// Umschalt oder Strg nur für diesen Faden gedrückt; die echte Tastatur bleibt unberührt.
fn holding(vk: VIRTUAL_KEY, body: impl FnOnce()) {
    let mut state = [0u8; 256];
    unsafe {
        let _ = GetKeyboardState(&mut state);
        let old = state;
        state[vk.0 as usize] = 0x80;
        let _ = SetKeyboardState(&state);
        body();
        let _ = SetKeyboardState(&old);
    }
}
fn keyboard(r: &Report, a: &App) {
    a.show_settings();
    let s = window();
    s.select_scope(Scope::Bubble);
    run::wait(700.);
    let (h, k) = (s.hwnd(), s.kit().clone());
    k.set_focus(None);
    let walk = |back: bool| {
        let mut all = vec![];
        for _ in 0..40 {
            if back { holding(VK_SHIFT, || key(h, VK_TAB)) } else { key(h, VK_TAB) }
            // Jeden Abschnitt einzeln neu zeichnen: Die Reihenfolge darf davon nicht abhängen.
            k.invalidate(1 << (all.len() % 5));
            k.paint();
            let id = k.focus();
            if all.first() == Some(&id) {
                break;
            }
            all.push(id);
        }
        all
    };
    let there = walk(false);
    let names: Vec<&str> = there.iter().flatten().map(|i| i.0).collect();
    let want = ["sprache", "schliessen", "buehne", "buehne", "buehne", "kette", "reiter", "reiter", "reiter", "reiter", "reiter", "farbe", "glas", "transparenz", "rundung", "groesse", "haken", "haken", "gruppe", "gruppe", "neu"];
    r.check("Tabulatortaste geht von oben nach unten durch die Verwaltung", names == want, names.join(" "));
    k.set_focus(None);
    let mut back = walk(true);
    back.reverse();
    r.check("Umschalt+Tab geht denselben Weg rückwärts", back == there, back.len());
    k.set_focus(Some(("reiter", 1)));
    key(h, VK_RETURN);
    r.check("Enter betätigt den ausgewählten Knopf", s.scope.get() == Scope::Folder, "");
    s.select_scope(Scope::Window);
    run::wait(700.);
    let blur = stored().blur;
    k.set_focus(Some(("haken", 4)));
    key(h, VK_RETURN);
    let same = stored().blur == blur;
    key(h, VK_SPACE);
    k.paint();
    let changed = stored().blur != blur;
    key(h, if blur { VK_ADD } else { VK_SUBTRACT });
    r.check("Kästchen: Leertaste schaltet, Plus und Minus setzen, Enter nicht", same && changed && stored().blur == blur, format!("{same} {changed}"));
    k.set_focus(Some((settings::THEME, 0)));
    k.paint();
    key(h, VK_RIGHT);
    run::wait(600.);
    k.paint();
    let dark = stored().theme == "Dark" && k.focus() == Some((settings::THEME, 1));
    key(h, VK_LEFT);
    run::wait(600.);
    r.check("Pfeiltasten wechseln zwischen den Werten einer Auswahl", dark && stored().theme == "Light" && k.focus() == Some((settings::THEME, 0)), stored().theme);
    let count = a.state.borrow().groups.len();
    reply("Neue Gruppe", "Tastatur", true, "");
    holding(VK_CONTROL, || key(h, VK_N));
    r.check("Strg+N legt eine neue Bubble an", a.state.borrow().groups.len() == count + 1, "");
    let id = a.state.borrow().groups[count].id;
    answer(true, &Rc::default());
    a.delete(id);
}

// ---- Bildschirmleser: ein zweiter Faden liest und bedient die Fenster nur über Windows
type Seen = windows::core::Result<()>;
struct Reader {
    uia: IUIAutomation,
    all: IUIAutomationCondition,
}
impl Reader {
    fn root(&self, h: HWND) -> windows::core::Result<IUIAutomationElement> {
        unsafe { self.uia.ElementFromHandle(h) }
    }
    fn list(&self, h: HWND) -> windows::core::Result<Vec<IUIAutomationElement>> {
        unsafe {
            let a = self.root(h)?.FindAll(TreeScope_Descendants, &self.all)?;
            (0..a.Length()?).map(|i| a.GetElement(i)).collect()
        }
    }
    fn find(&self, h: HWND, name: &str) -> windows::core::Result<IUIAutomationElement> {
        let fits = |e: &IUIAutomationElement| unsafe { e.CurrentName().is_ok_and(|n| n == name) && e.CurrentControlType().is_ok_and(|t| t != UIA_TextControlTypeId) };
        self.list(h)?.into_iter().find(fits).ok_or_else(|| windows::core::Error::new(windows::Win32::Foundation::E_FAIL, name))
    }
    fn press(&self, h: HWND, name: &str) -> Seen {
        unsafe { self.find(h, name)?.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?.Invoke() }
    }
}
/// Lässt `body` auf einem eigenen Faden laufen, während dieses Programm weiter Nachrichten verarbeitet.
fn reader(body: impl FnOnce(&Reader) -> Seen + Send + 'static) -> std::sync::mpsc::Receiver<Seen> {
    use windows::Win32::System::Com::*;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let result = CoCreateInstance::<_, IUIAutomation2>(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).and_then(|uia| {
            // Sonst holt Windows das Fenster mit einem künstlichen Tastendruck nach vorn.
            uia.SetAutoSetFocus(false)?;
            let uia: IUIAutomation = windows::core::Interface::cast(&uia)?;
            let all = uia.CreateTrueCondition()?;
            body(&Reader { uia, all })
        });
        let _ = tx.send(result);
    });
    rx
}
fn finish(rx: std::sync::mpsc::Receiver<Seen>) -> Result<(), String> {
    let got = RefCell::new(None);
    wait_until(15000., || {
        if let Ok(x) = rx.try_recv() {
            *got.borrow_mut() = Some(x);
        }
        got.borrow().is_some()
    });
    match got.take() {
        Some(x) => x.map_err(|e| e.to_string()),
        None => Err("keine Antwort".into()),
    }
}
#[derive(Clone)]
struct Wire(isize);
impl Wire {
    fn new(h: HWND) -> Self {
        Self(h.0 as isize)
    }
    fn hwnd(&self) -> HWND {
        HWND(self.0 as _)
    }
}
fn readers(r: &Report, a: &App) -> Res<()> {
    use std::sync::{Arc, Mutex};
    let note = |x: &Result<(), String>| x.as_ref().err().cloned().unwrap_or_default();
    a.show_settings();
    window().select_scope(Scope::Bubble);
    run::wait(700.);
    let h = Wire::new(window().hwnd());
    // Verwaltung: Namen, Arten, Werte
    let names: Arc<Mutex<Vec<(String, i32)>>> = Arc::default();
    let (into, w) = (names.clone(), h.clone());
    let done = finish(reader(move |u| {
        for e in u.list(w.hwnd())? {
            unsafe { into.lock().unwrap().push((e.CurrentName()?.to_string(), e.CurrentControlType()?.0)) };
        }
        Ok(())
    }));
    let list = names.lock().unwrap().clone();
    let has = |n: &str, k: UIA_CONTROLTYPE_ID| list.contains(&(n.into(), k.0));
    let (button, slider) = (UIA_ButtonControlTypeId, UIA_SliderControlTypeId);
    let item = UIA_ListItemControlTypeId;
    let whole = ["Verwaltung schließen", "Werkzeuge", "Meine Projekte", "Bubble bearbeiten", "Ordner bearbeiten", "Fenster bearbeiten", "Farbe ändern", "Neu"].iter().all(|n| has(n, button))
        && ["Transparenz · Bubble", "Größe · Bubble", "Eckenrundung · Bubble"].iter().all(|n| has(n, slider))
        && ["Bubble", "Ordner", "Fenster", "Start & Desktop", "Daten", "Glas: Klar", "Glas: Matt", "Glas: Liquid"].iter().all(|n| has(n, item))
        && has("Bubble und Ordner verbinden", UIA_CheckBoxControlTypeId);
    r.check("Bildschirmleser sieht die Verwaltung mit sprechenden Namen", done.is_ok() && whole && list.iter().all(|(n, _)| !n.is_empty()), format!("{} Elemente {}", list.len(), note(&done)));
    let w = h.clone();
    let old = stored();
    let done = finish(reader(move |u| unsafe {
        let s = u.find(w.hwnd(), "Transparenz · Bubble")?.GetCurrentPatternAs::<IUIAutomationRangeValuePattern>(UIA_RangeValuePatternId)?;
        s.SetValue(40.)?;
        if s.CurrentValue()? != 40. { Err(windows::Win32::Foundation::E_FAIL.into()) } else { Ok(()) }
    }));
    r.check("Bildschirmleser stellt einen Regler", done.is_ok() && near(stored().opacity, 0.6, 0.001), format!("{} {}", stored().opacity, note(&done)));
    let w = h.clone();
    let done = finish(reader(move |u| unsafe {
        let c = u.find(w.hwnd(), "Glas: Matt")?.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)?;
        c.Select()?;
        std::thread::sleep(std::time::Duration::from_millis(600));
        let c = u.find(w.hwnd(), "Glas: Matt")?.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)?;
        if c.CurrentIsSelected()?.as_bool() { Ok(()) } else { Err(windows::Win32::Foundation::E_FAIL.into()) }
    }));
    r.check("Bildschirmleser wählt aus einer Liste", done.is_ok() && stored().glass == 0.85, note(&done));
    let w = h.clone();
    let done = finish(reader(move |u| unsafe {
        let tab = |name: &str| {
            u.find(w.hwnd(), name)?.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)?.Select()?;
            std::thread::sleep(std::time::Duration::from_millis(700));
            windows::core::Result::Ok(())
        };
        tab("Fenster")?;
        let c = u.find(w.hwnd(), "Hintergrund weichzeichnen")?.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)?;
        let before = c.CurrentToggleState()?;
        c.Toggle()?;
        std::thread::sleep(std::time::Duration::from_millis(500));
        let same = c.CurrentToggleState()? == before;
        tab("Ordner")?;
        let e = u.find(w.hwnd(), "Eine Sekunde mehr")?;
        if same || e.CurrentIsEnabled()?.as_bool() { Err(windows::Win32::Foundation::E_FAIL.into()) } else { Ok(()) }
    }));
    r.check("Bildschirmleser schaltet einen Schalter und erkennt gesperrte Knöpfe", done.is_ok() && stored().blur != old.blur, note(&done));
    window().select_scope(Scope::Bubble);
    run::wait(700.);
    let w = h.clone();
    let done = finish(reader(move |u| {
        u.press(w.hwnd(), "Farbe ändern")?;
        std::thread::sleep(std::time::Duration::from_millis(900));
        for name in ["Farbkreis", "Sättigung", "Helligkeit", "HEX-Farbe, sechs Stellen", "Farbe vom Bildschirm aufnehmen", "Farbänderung verwerfen · Esc", "Anwenden"] {
            u.find(w.hwnd(), name)?;
        }
        u.press(w.hwnd(), "Farbänderung verwerfen · Esc")
    }));
    run::wait(700.);
    r.check("Bildschirmleser sieht die Farbauswahl mit den Namen des Originals", done.is_ok(), note(&done));
    set(|s| (s.opacity, s.glass, s.blur, s.folder_style) = (old.opacity, old.glass, old.blur, old.folder_style));
    a.apply_settings();
    run::wait(300.);
    // Eingabefenster: Text setzen, bestätigen
    let slot: Rc<RefCell<Option<std::sync::mpsc::Receiver<Seen>>>> = Rc::default();
    let keep = slot.clone();
    run::after(500., move || {
        if let Some(h) = dialog("Neue Gruppe") {
            let w = Wire::new(h);
            *keep.borrow_mut() = Some(reader(move |u| unsafe {
                let edit = u.list(w.hwnd())?.into_iter().find(|e| e.CurrentControlType().is_ok_and(|t| t == UIA_EditControlTypeId)).ok_or(windows::Win32::Foundation::E_FAIL)?;
                edit.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)?.SetValue(&"Vorgelesen".into())?;
                u.press(w.hwnd(), "Übernehmen")
            }));
            run::after(8000., move || {
                if dialog("Neue Gruppe") == Some(h) {
                    key(h, VK_ESCAPE);
                }
            });
        }
    });
    let count = a.state.borrow().groups.len();
    a.create_group();
    let done = slot.take().map_or(Err("Fenster fehlt".into()), finish);
    let made = a.state.borrow().groups.get(count).map(|g| (g.id, g.name.clone()));
    r.check("Bildschirmleser füllt das Eingabefenster aus", done.is_ok() && made.as_ref().is_some_and(|m| m.1 == "Vorgelesen"), note(&done));
    // Menü: Namen, Untermenü aufklappen
    let entries: Arc<Mutex<Vec<String>>> = Arc::default();
    let (into, keep) = (entries.clone(), slot.clone());
    run::after(500., move || {
        let Some(h) = menu::windows().first().copied() else { return };
        let w = Wire::new(h);
        *keep.borrow_mut() = Some(reader(move |u| unsafe {
            for e in u.list(w.hwnd())? {
                into.lock().unwrap().push(e.CurrentName()?.to_string());
            }
            u.find(w.hwnd(), "Hinzufügen")?.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId)?.Expand()
        }));
        run::after(1500., || {
            MENUS.with(|m| m.set(menu::windows().len()));
            menu::dismiss();
        });
    });
    thread_local!(static MENUS: Cell<usize> = const { Cell::new(0) });
    let area = sys::primary().work.center();
    let first = a.state.borrow().groups[0].id;
    menu::show_at(crate::ui::bubble::actions(first, true), area.0, area.1);
    let done = slot.take().map_or(Err("Menü fehlt".into()), finish);
    let list = entries.lock().unwrap().clone();
    r.check("Bildschirmleser liest das Menü und klappt das Untermenü auf", done.is_ok() && MENUS.with(Cell::get) == 2 && list == ["Umbenennen …", "Name unter Bubble anzeigen", "Auf dem Desktop finden", "Hinzufügen", "Bubble entfernen …", "Einstellungen"], format!("{list:?} {}", note(&done)));
    // Ordner: Symbole mit Namen und Hinweis, Start über den Bildschirmleser
    let Some((id, _)) = made else { return Ok(()) };
    a.add_targets(id, vec![probe(&a.data)], true);
    let marker = combine(&a.data, "launch-probe.txt");
    let _ = std::fs::remove_file(&marker);
    if let Some(f) = open(count) {
        let (w, label) = (Wire::new(f.hwnd()), a.group(id).unwrap().items[0].name.clone());
        let tile = tile(&f, 0);
        let done = finish(reader(move |u| unsafe {
            let e = u.find(w.hwnd(), &label)?;
            let b = e.CurrentBoundingRectangle()?;
            let inside = (b.left..b.right).contains(&(tile.0 as i32)) && (b.top..b.bottom).contains(&(tile.1 as i32));
            if u.root(w.hwnd())?.CurrentName()? != "Vorgelesen" || e.CurrentHelpText()? != "Kurz klicken zum Starten · Gedrückt halten zum Sortieren" || !inside {
                return Err(windows::Win32::Foundation::E_FAIL.into());
            }
            u.press(w.hwnd(), &label)
        }));
        r.check("Bildschirmleser liest den offenen Ordner und startet ein Symbol", done.is_ok() && wait_until(8000., || files::is_file(&marker)), note(&done));
    }
    quiet();
    let w = Wire::new(bubble(count).hwnd());
    let done = finish(reader(move |u| unsafe { if u.root(w.hwnd())?.CurrentName()? == "Vorgelesen" { Ok(()) } else { Err(windows::Win32::Foundation::E_FAIL.into()) } }));
    r.check("Miniatur trägt für Bildschirmleser den Gruppennamen", done.is_ok(), note(&done));
    answer(true, &Rc::default());
    a.delete(id);
    // Tray-Menü
    let keep = slot.clone();
    let area = sys::primary().work;
    sys::pretend_cursor(Some((area.center().0 as i32, area.center().1 as i32)));
    window().close();
    run::after(700., move || {
        let Some(h) = tray::opened() else { return };
        let w = Wire::new(h);
        *keep.borrow_mut() = Some(reader(move |u| u.press(w.hwnd(), "Einstellungen öffnen")));
        run::after(4000., tray::dismiss);
    });
    let tray = a.tray.borrow().clone().unwrap();
    tray.menu();
    sys::pretend_cursor(None);
    let done = slot.take().map_or(Err("Menü fehlt".into()), finish);
    r.check("Bildschirmleser bedient das Tray-Menü", done.is_ok() && a.settings().is_some_and(|s| !s.kit().closed.get()), note(&done));
    Ok(())
}
fn flows(r: &Report, a: &App) -> Res<()> {
    let seen = Rc::new(Cell::new(0));
    a.show_settings();
    run::wait(400.);
    let count = || a.state.borrow().groups.len();
    let name = |i: usize| a.state.borrow().groups[i].name.clone();
    reply("Neue Gruppe", "Spiele", true, "ask.png");
    a.create_group();
    r.check("Neue Gruppe über das Eingabefenster", count() == 3 && name(2) == "Spiele" && a.bubbles().len() == 3, name(count() - 1));
    let id = a.state.borrow().groups[2].id;
    reply("Gruppe umbenennen", "Egal", false, "");
    a.rename(id);
    r.check("Esc im Eingabefenster ändert nichts", name(2) == "Spiele", name(2));
    reply("Gruppe umbenennen", "  Launcher ", true, "");
    a.rename(id);
    r.check("Umbenennen übernimmt den bereinigten Namen", name(2) == "Launcher", name(2));
    reply("Webadresse hinzufügen", "nur Text", true, "");
    answer(false, &seen);
    a.add_web(id, None, true);
    r.check("Ungültige Webadresse wird mit Hinweis abgelehnt", seen.get() == 1 && order(id).is_empty(), seen.get());
    reply("Webadresse hinzufügen", "https://example.com/", true, "");
    a.add_web(id, None, true);
    r.check("Webadresse wird hinzugefügt", order(id).len() == 1, order(id).len());
    // Installierte App: suchen, mit den Pfeilen wählen, Enter
    run::after(500., || {
        if let Some(h) = dialog("Installierte App hinzufügen") {
            fn go(h: HWND, tries: u32) {
                run::after(300., move || {
                    if tries < 12 {
                        return go(h, tries + 1);
                    }
                    write_text(h, "e");
                    run::after(300., move || {
                        let _ = picture(h, "picker.png");
                        key(h, VK_TAB);
                        key(h, VK_DOWN);
                        key(h, VK_DOWN);
                        run::after(150., move || {
                            let _ = picture(h, "picker-chosen.png");
                            key(h, VK_RETURN);
                            run::after(600., move || unsafe {
                                if IsWindow(Some(h)).as_bool() {
                                    key(h, VK_ESCAPE);
                                }
                            });
                        });
                    });
                });
            }
            go(h, 0);
        }
    });
    a.pick_app(id, true);
    r.check("Installierte App über Suche und Tastatur hinzugefügt", order(id).len() == 2, order(id).len());
    // Verknüpfung vom (Ersatz-)Desktop übernehmen; danach legt ein „Update“ sie erneut dorthin.
    let desk = combine(&a.data, "desktop-ersatz");
    std::fs::create_dir_all(&desk)?;
    let own = combine(&desk, "Programm.lnk");
    files::copy_new(&probe(&a.data), &own)?;
    a.add_targets(id, vec![own.clone()], true);
    let taken = a.group(id).unwrap().items.last().cloned().unwrap();
    r.check("Desktop-Verknüpfung wird übernommen und verschwindet vom Desktop", targets::is_managed(&taken.target) && !files::is_file(&own), "");
    let d = crate::duplicates::Duplicates::new(desk.clone(), desk.clone());
    *a.duplicates.borrow_mut() = Some(d.clone());
    d.start();
    run::wait(300.);
    files::copy_new(&probe(&a.data), &own)?;
    let back = wait_until(8000., || !files::is_file(&own));
    r.check("Erneut angelegte Desktop-Verknüpfung wandert von selbst zurück in die Bubble", back && order(id).len() == 3 && a.vault.owns_desktop_original(&a.group(id).unwrap().items[2].target), "");
    a.duplicates.borrow_mut().take();
    // Tastatur im Ordner: Tab und Pfeil wählen, Leertaste startet
    let marker = combine(&a.data, "launch-probe.txt");
    let _ = std::fs::remove_file(&marker);
    let f = open(2).unwrap();
    key(f.hwnd(), VK_TAB);
    key(f.hwnd(), VK_RIGHT);
    let at = f.focus.get();
    key(f.hwnd(), VK_LEFT);
    let back = f.focus.get();
    key(f.hwnd(), VK_RIGHT);
    r.check("Tab und Pfeiltasten wandern durch die Symbole", at == 2 && back == 1 && f.focus.get() == 2, format!("{at} {back}"));
    if f.focus.get() == 2 {
        key(f.hwnd(), VK_SPACE);
    }
    r.check("Leertaste startet das gewählte Symbol", wait_until(8000., || files::is_file(&marker)), "");
    let _ = std::fs::remove_file(&marker);
    let f = open(2).unwrap();
    holding(VK_SHIFT, || key(f.hwnd(), VK_TAB));
    let last = f.focus.get();
    key(f.hwnd(), VK_RETURN);
    r.check("Umschalt+Tab geht rückwärts, Enter startet das Symbol", last == 2 && wait_until(8000., || files::is_file(&marker)), last);
    quiet();
    // Sicherung und Import
    let packed = combine(&a.data, "komplett.bubbles");
    a.edit(|s| bundle::export(&packed, s, &a.vault))?;
    let before = a.state.borrow().clone();
    a.import_from(&packed, &|_| false)?;
    r.check("Abgelehnter Import ändert nichts", *a.state.borrow() == before, "");
    answer(true, &seen);
    a.delete(id);
    r.check("Bubble löschen legt die Verknüpfung zurück auf den Desktop", seen.get() == 2 && count() == 2 && files::is_file(&own) && a.bubbles().len() == 2, count());
    let asked = Rc::new(Cell::new(false));
    let flag = asked.clone();
    a.import_from(&packed, &move |text| {
        flag.set(text.starts_with("3 Gruppen importieren"));
        true
    })?;
    let saved = files::list(&a.data)?.iter().any(|f| f.contains("before-import-"));
    r.check("Import stellt alle Gruppen wieder her und sichert den Stand davor", asked.get() && count() == 3 && a.bubbles().len() == 3 && order(id).len() == 3 && saved, count());
    let resolved = a.shortcuts.resolve(&a.group(id).unwrap().items[2].target)?;
    r.check("Importierte Verknüpfung ist nutzbar", files::is_file(&resolved), "");
    answer(false, &seen);
    a.restore_all();
    r.check("Verknüpfungen auf Desktop zurücklegen meldet das Ergebnis", seen.get() == 3 && files::is_file(&own), seen.get());
    // Viele Einträge: Seiten mit Mausrad, Wischen, Punkten und Tastatur
    let full = a.edit(|s| {
        s.settings.extra_pages = 0;
        let r = (0..90).try_for_each(|i| a.shortcuts.add(s, id, &format!("https://example.com/{i}"), false).map(|_| ()));
        Ok((r.is_err(), s.group(id).map_or(0, |g| g.items.len())))
    })?;
    r.check("Volle Bubble nimmt nichts mehr an", full == (true, 9), format!("{full:?}"));
    set(|s| s.extra_pages = 30);
    a.add_targets(id, (0..90).map(|i| format!("https://example.com/{i}")).collect(), true);
    let f = open(2).unwrap();
    let l = f.layout.get();
    let still = || wait_until(3000., || !f.sliding());
    let wheel = |notches: i32| {
        unsafe {
            SendMessageW(f.hwnd(), WM_MOUSEWHEEL, Some(WPARAM(((notches * 120) as i16 as u16 as usize) << 16)), Some(LPARAM(0)));
        }
        run::wait(140.);
    };
    sys::pretend_cursor(Some((-30000, -30000)));
    wheel(-1);
    let one = f.page.get();
    (0..12).for_each(|_| wheel(-1));
    let end = f.page.get();
    (0..12).for_each(|_| wheel(1));
    still();
    r.check("Mausrad blättert je Raste eine Seite bis an beide Enden", l.pages == 11 && one == 1 && end == 10 && f.page.get() == 0 && f.position() == 0., format!("{one} {end} {} von {}", f.page.get(), l.pages));
    let _ = std::fs::remove_file(&marker); // von der Eingabetaste oben
    let (from, by) = (tile(&f, 1), 150. * f.scale.get());
    let swipe = |way: f64| {
        mouse(f.hwnd(), WM_LBUTTONDOWN, from.0, from.1);
        for i in 1..=10 {
            mouse(f.hwnd(), WM_MOUSEMOVE, from.0 + way * by * i as f64 / 10., from.1);
            run::wait(12.);
        }
        let half = f.position();
        mouse(f.hwnd(), WM_LBUTTONUP, from.0 + way * by, from.1);
        still();
        half
    };
    let half = swipe(-1.);
    let next = f.page.get();
    swipe(1.);
    r.check("Wischen über einem Symbol läuft mit, blättert und startet nichts", half > 0.2 && half < 0.5 && next == 1 && f.page.get() == 0 && !f.closed() && !files::is_file(&marker), format!("{half:.2} {next} {}", f.page.get()));
    let d = f.dot(4);
    let at = (f.at.get().0 + d.x * f.scale.get(), f.at.get().1 + d.y * f.scale.get());
    mouse(f.hwnd(), WM_LBUTTONDOWN, at.0, at.1);
    mouse(f.hwnd(), WM_LBUTTONUP, at.0, at.1);
    still();
    r.check("Klick auf einen Punkt öffnet seine Seite", f.page.get() == 4 && !f.closed(), f.page.get());
    for way in [VK_LEFT, VK_LEFT, VK_RIGHT] {
        key(f.hwnd(), way);
    }
    r.check("Pfeil links und rechts blättern", f.page.get() == 3, f.page.get());
    while f.focus.get() != 0 {
        key(f.hwnd(), VK_TAB);
    }
    let seen_all = (0..93).all(|i| {
        let ok = f.focus.get() == i && f.page_of(i) == f.page.get();
        key(f.hwnd(), VK_TAB);
        ok
    });
    r.check("Tab erreicht jedes Symbol auf jeder Seite", seen_all && f.focus.get() == 0, f.focus.get());
    holding(VK_SHIFT, || key(f.hwnd(), VK_TAB));
    still();
    r.check("Die Auswahl der Tastatur ist immer zu sehen", f.focus.get() == 92 && f.page.get() == 10, format!("{} {}", f.focus.get(), f.page.get()));
    sys::pretend_cursor(None);
    let _ = picture(f.hwnd(), "flyout-long.png");
    quiet();
    answer(true, &seen);
    a.delete(id);
    r.check("Aufgeräumt: wieder zwei Gruppen", count() == 2 && seen.get() == 4, count());
    set(|s| s.extra_pages = 3);
    let _ = std::fs::remove_file(&own);
    // Diagnosebericht
    let done: Rc<RefCell<Option<Res<String>>>> = Rc::default();
    let slot = done.clone();
    diagnostics::measure(1., move |x| *slot.borrow_mut() = Some(x));
    wait_until(5000., || done.borrow().is_some());
    let report = done.take();
    r.check("Diagnosebericht wird geschrieben", matches!(&report, Some(Ok(p)) if files::is_file(p)), format!("{report:?}"));
    // Tray-Menü wirklich öffnen und mit Esc schließen
    let shown = Rc::new(Cell::new(false));
    let flag = shown.clone();
    let tray = a.tray.borrow().clone().unwrap();
    let area = sys::primary().work;
    sys::pretend_cursor(Some((area.center().0 as i32, area.center().1 as i32)));
    run::after(700., move || {
        let Some(h) = tray::opened() else { return };
        flag.set(sys::bounds(h).width == 268. && unsafe { IsWindowVisible(h).as_bool() });
        let _ = picture(h, "tray-open.png");
        key(h, VK_ESCAPE);
        // Falls das Menü den Fokus nicht bekam, trotzdem beenden
        run::after(300., tray::dismiss);
    });
    tray.menu();
    sys::pretend_cursor(None);
    r.check("Tray-Menü öffnet am Mauszeiger und schließt mit Esc", shown.get(), "");
    window().close();
    // Mehrere Neuanzeigen und Größen: der Wechsel der Auflösung darf nichts verschieben.
    let spot = bubble(0).window_bounds();
    a.schedule_recovery();
    run::wait(1500.);
    r.check("Nach einem Bildschirmwechsel stehen alle Miniaturen wieder an ihrem Platz", a.bubbles().len() == 2 && same(bubble(0).window_bounds(), spot), "");
    Ok(())
}