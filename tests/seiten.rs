//! Seiten, Wischen und Schließen am echten Ordnerfenster, auf einem eigenen Windows-Desktop: Nichts erscheint am
//! Bildschirm, und Maus und Tastatur bleiben unberührt. Dort bekommt kein Fenster den Vordergrund. Das ist genau der
//! Zustand, in dem ein Ordner früher nur über die Zeit zuging.
use desktopbubbles::app::{App, app};
use desktopbubbles::core::{AppEntry, BubbleGroup, BubbleSettings, BubbleState, Guid, targets};
use desktopbubbles::ui::flyout::Flyout;
use desktopbubbles::ui::{look, menu, motion, settings};
use desktopbubbles::win::gfx::{Pixels, Rect};
use desktopbubbles::win::{backdrop, mouse, run, shell, sys};
use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

fn until(ms: f64, done: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    while !done() {
        if start.elapsed().as_secs_f64() * 1000. > ms {
            return false;
        }
        run::wait(10.);
    }
    true
}
fn quiet() {
    assert!(until(5000., || !motion::active() && !app().has_flyout()), "Der Ordner geht nicht zu");
}
fn open(i: usize) -> Rc<Flyout> {
    app().close_flyout();
    quiet();
    run::wait(250.);
    app().open(&app().bubbles()[i]);
    assert!(until(5000., || app().flyout().is_some_and(|f| !f.opening())), "Der Ordner geht nicht auf");
    app().flyout().unwrap()
}
fn send(f: &Flyout, message: u32, wp: usize) {
    unsafe {
        SendMessageW(f.hwnd(), message, Some(WPARAM(wp)), Some(LPARAM(0)));
    }
}
/// Maus an einer Stelle des Ordners in DIP
fn at(f: &Flyout, message: u32, (x, y): (f64, f64)) {
    let ((l, t), k) = (f.at.get(), f.scale.get());
    sys::pretend_cursor(Some(((l + x * k).round() as i32, (t + y * k).round() as i32)));
    late(f, message, (x, y));
}
/// Dieselbe Meldung, aber der Zeiger ist inzwischen woanders
fn late(f: &Flyout, message: u32, (x, y): (f64, f64)) {
    let ((l, t), k) = (f.at.get(), f.scale.get());
    let (x, y) = menu::to_client(f.hwnd(), (l + x * k).round() as i32, (t + y * k).round() as i32);
    let lp = ((y as i32 as u32 & 0xFFFF) << 16) | (x as i32 as u32 & 0xFFFF);
    unsafe {
        SendMessageW(f.hwnd(), message, Some(WPARAM(0)), Some(LPARAM(lp as i32 as isize)));
    }
}
fn key(f: &Flyout, k: VIRTUAL_KEY) {
    send(f, WM_KEYDOWN, k.0 as usize);
}
fn wheel(f: &Flyout, delta: i16) {
    send(f, WM_MOUSEWHEEL, (delta as u16 as usize) << 16);
}
fn still(f: &Flyout) {
    assert!(until(3000., || !f.sliding()), "Die Seite rastet nicht ein");
}
/// Drückt, bewegt in Schritten und lässt los; liefert die größte Lage unterwegs.
fn swipe(f: &Flyout, from: (f64, f64), way: (f64, f64), steps: usize) -> f64 {
    at(f, WM_LBUTTONDOWN, from);
    let mut far = f.position();
    for i in 1..=steps {
        let part = i as f64 / steps as f64;
        at(f, WM_MOUSEMOVE, (from.0 + way.0 * part, from.1 + way.1 * part));
        run::wait(12.);
        if (f.position() - f.page.get() as f64).abs() > (far - f.page.get() as f64).abs() {
            far = f.position();
        }
    }
    assert_eq!(faults(|| at(f, WM_LBUTTONUP, (from.0 + way.0, from.1 + way.1))), 0, "Nach dem Wischen startet nichts");
    far
}
/// Zahl der Fehlermeldungen, die `act` auslöst; jede wird gleich geschlossen.
fn faults(act: impl FnOnce()) -> usize {
    let count = Rc::new(Cell::new(0));
    let c = count.clone();
    let watch = run::after(250., move || c.set(dialogs()));
    act();
    run::cancel(watch);
    count.get()
}
fn dialogs() -> usize {
    let found = unsafe { FindWindowW(w!("#32770"), None) };
    found.map_or(0, |h| {
        unsafe {
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        1
    })
}
fn save(p: &Pixels, name: &str) {
    if let Ok(folder) = std::env::var("DB_BILDER") {
        shell::save_png(p, &format!("{folder}\\{name}.png")).unwrap();
    }
}
/// Buntes Hintergrundbild, damit Glas etwas zu biegen hat
fn wallpaper(light: bool) -> Pixels {
    let r = sys::virtual_screen();
    let mut p = Pixels::new((r.right - r.left) as usize, (r.bottom - r.top) as usize);
    let w = p.width;
    let base = if light { 170. } else { 40. };
    for (i, v) in p.data.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i % w) as f64, (i / w) as f64);
        let wave = |a: f64, b: f64| (base + 45. * ((x / a).sin() + (y / b).cos()) / 2. + 30.) as u8;
        v.copy_from_slice(&[wave(90., 70.), wave(130., 50.), wave(60., 110.), 255]);
    }
    p
}

#[test]
fn seiten_wischen_und_schliessen() {
    unsafe {
        let desktop = CreateDesktopW(w!("DesktopBubblesTest"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x01FF, None).unwrap();
        SetThreadDesktop(desktop).unwrap();
        let _ = OleInitialize(None);
    }
    let data = std::env::temp_dir().join(format!("DesktopBubbles-seiten-{}", std::process::id()));
    std::fs::create_dir_all(&data).unwrap();
    run::start();
    let text = |p: &Path| p.to_string_lossy().into_owned();
    let a = App::install(&text(&data), true, Some(text(&data.join("ersatz")))).ok().unwrap();
    let work = sys::primary().work;
    // Verweise auf fehlende Kopien: Starten und Herausziehen enden sofort mit einer Fehlermeldung, nie mit einem Programm.
    let entries = |n: usize| (0..n).map(|i| AppEntry { id: Guid::new(), name: format!("Eintrag {i}"), target: format!("{}{:032x}.lnk", targets::MANAGED_PREFIX, i + 1), ..Default::default() }).collect::<Vec<_>>();
    let group = |x: f64, n: usize| BubbleGroup { id: Guid::new(), name: "Test".into(), x: work.x + x, y: work.y + 300., items: entries(n), ..Default::default() };
    *a.state.borrow_mut() = BubbleState { settings: BubbleSettings { auto_close_folders: false, ..Default::default() }, groups: vec![group(500., 5), group(800., 40)], ..Default::default() };
    a.rebuild_as(false);
    run::wait(300.);
    let nowhere = (work.right() as i32 - 5, work.bottom() as i32 - 5);
    sys::pretend_cursor(Some(nowhere));

    // ---- Schließen: ohne Vordergrund kommt nie ein WM_ACTIVATE, also hört der Ordner selbst zu.
    let f = open(0);
    assert!(!f.is_active(), "Auf diesem Desktop darf der Ordner nicht aktiv sein");
    assert!(mouse::listening(f.hwnd()), "Ein Ordner ohne Vordergrund muss auf Klicks daneben hören");
    run::wait(600.);
    assert!(!f.folding(), "Ohne Klick bleibt der Ordner offen");
    let own = f.at.get();
    f.clicked(own.0 as i32 + 40, own.1 as i32 + 40);
    assert!(!f.folding(), "Ein Klick in den Ordner schließt ihn nicht");
    let other = a.bubbles()[1].tile_bounds().center();
    f.clicked(other.0 as i32, other.1 as i32);
    assert!(!f.folding(), "Über den Klick auf eine Bubble entscheidet die Bubble");
    f.clicked(nowhere.0, nowhere.1);
    assert!(f.folding() && !mouse::listening(f.hwnd()), "Ein Klick auf den leeren Desktop schließt sofort");
    quiet();
    // Ein Klick auf den Desktop meldet erst „inaktiv“, und Windows nennt den Ordner noch kurz als Vordergrund.
    let f = open(0);
    sys::pretend_foreground(Some(f.hwnd()));
    send(&f, WM_ACTIVATE, 1);
    assert!(f.is_active() && !mouse::listening(f.hwnd()), "Ein aktiver Ordner hört nicht selbst auf Klicks");
    run::wait(50.);
    assert!(!f.folding());
    send(&f, WM_ACTIVATE, 0);
    run::wait(50.);
    assert!(f.folding(), "Die Meldung zählt sofort, auch wenn der Vordergrund noch nicht umgestellt ist");
    sys::pretend_foreground(None);
    quiet();
    // Klick, während der Ordner noch aufgeht: Er schließt, sobald er offen ist.
    run::wait(250.);
    a.open(&a.bubbles()[0]);
    run::wait(60.);
    let f = a.flyout().unwrap();
    f.clicked(nowhere.0, nowhere.1);
    quiet();
    assert!(f.closed());
    // Der alte Ordner darf das Zuhören des neuen nicht beenden.
    let old = open(0);
    a.open(&a.bubbles()[1]);
    assert!(until(5000., || old.closed() && a.flyout().is_some_and(|f| !f.opening())));
    assert!(mouse::listening(a.flyout().unwrap().hwnd()));

    // ---- Eine Seite: Pfeile wandern durch die Symbole, waagerechtes Ziehen löst weiter sofort heraus.
    let f = open(0);
    assert_eq!(f.layout.get().pages, 1);
    key(&f, VK_RIGHT);
    assert_eq!((f.focus.get(), f.page.get()), (1, 0));
    let (x, y) = f.tile_rect(1).center();
    at(&f, WM_LBUTTONDOWN, (x, y));
    assert_eq!(faults(|| at(&f, WM_MOUSEMOVE, (x + 5., y))), 0);
    assert_eq!(faults(|| at(&f, WM_MOUSEMOVE, (x + 12., y))), 1, "Bei einer Seite zieht auch waagerecht heraus");
    assert!(!f.swiping());

    // ---- Mehrere Seiten
    let f = open(1);
    let l = f.layout.get();
    assert_eq!((l.pages, l.per_page), (5, 9), "40 Einträge brauchen fünf Seiten, auch wenn nur vier erlaubt sind");
    let icon = f.tile_rect(4).center();
    // Mitlaufen und Blättern über einem Symbol, beide Richtungen
    let far = swipe(&f, icon, (-170., 0.), 12);
    assert!(far > 0.3 && far < 0.5, "Die Seite läuft mit dem Zeiger: {far}");
    still(&f);
    assert_eq!(f.page.get(), 1);
    swipe(&f, icon, (170., 0.), 12);
    still(&f);
    assert_eq!(f.page.get(), 0);
    // Kurzer Weg bleibt, kurzer Schwung blättert
    at(&f, WM_LBUTTONDOWN, icon);
    at(&f, WM_MOUSEMOVE, (icon.0 - 10., icon.1));
    at(&f, WM_MOUSEMOVE, (icon.0 - 60., icon.1));
    run::wait(120.);
    at(&f, WM_LBUTTONUP, (icon.0 - 60., icon.1));
    still(&f);
    assert_eq!(f.page.get(), 0, "Ein kurzer langsamer Weg rastet zurück");
    swipe(&f, icon, (-75., 0.), 5);
    still(&f);
    assert_eq!(f.page.get(), 1, "Ein kurzer Schwung blättert");
    // Eine schnelle Maus meldet den ganzen Weg in einem Schritt, danach steht sie beim Loslassen still.
    f.turn(0, 0.);
    still(&f);
    at(&f, WM_LBUTTONDOWN, icon);
    run::wait(120.);
    at(&f, WM_MOUSEMOVE, (icon.0 - 160., icon.1));
    let far = f.position();
    assert!(far > 0.35 && far < 0.42, "Der Weg zählt ab dem Druckpunkt: {far}");
    run::wait(120.);
    at(&f, WM_LBUTTONUP, (icon.0 - 160., icon.1));
    still(&f);
    assert_eq!(f.page.get(), 1, "Auch ein Wischen in einem Schritt blättert");
    // Hin und zurück bis zum Anfang ist trotzdem kein Klick.
    at(&f, WM_LBUTTONDOWN, icon);
    for x in [-20., -60., -20., 0.] {
        at(&f, WM_MOUSEMOVE, (icon.0 + x, icon.1));
        run::wait(100.);
    }
    assert_eq!(faults(|| at(&f, WM_LBUTTONUP, icon)), 0);
    still(&f);
    assert_eq!(f.page.get(), 1);
    // Stockt das Programm während der ganzen Geste, steht der Zeiger beim Abarbeiten schon am Ende: trotzdem kein Klick.
    let end = f.tile_rect(12).center();
    at(&f, WM_MOUSEMOVE, end);
    assert_eq!(faults(|| {
        late(&f, WM_LBUTTONDOWN, (end.0 + 170., end.1));
        late(&f, WM_MOUSEMOVE, end);
        late(&f, WM_LBUTTONUP, end);
    }), 0, "Ein verspätet abgearbeitetes Wischen startet etwas");
    still(&f);
    assert_eq!(f.page.get(), 2, "Verspätet abgearbeitet blättert es trotzdem");
    f.turn(1, 0.);
    still(&f);
    // Fehlt die Bewegung dazwischen ganz, zählt der Weg beim Loslassen, auch über demselben Symbol.
    assert_eq!(faults(|| {
        late(&f, WM_LBUTTONDOWN, (icon.0 - 10., icon.1));
        late(&f, WM_LBUTTONUP, (icon.0 + 10., icon.1));
    }), 0, "Zwanzig Punkte Weg sind kein Klick");
    assert!(!f.folding() && f.page.get() == 1);
    // Am Ende federt die Seite und kommt zurück.
    f.turn(0, 0.);
    still(&f);
    let far = swipe(&f, icon, (200., 0.), 10);
    assert!(far < -0.1 && far > -0.3, "Widerstand am Anfang: {far}");
    still(&f);
    assert_eq!(f.page.get(), 0);
    // Auch auf leerem Glas wischen; danach bleibt der Ordner offen.
    swipe(&f, (12., 200.), (-170., 5.), 10);
    still(&f);
    assert!(f.page.get() == 1 && !f.folding());
    // Ein Griff in die laufende Seite startet nichts. Ohne Windows-Animationen (etwa auf einem Server) läuft keine.
    let moving = sys::system_animations();
    f.turn(2, 0.);
    if moving {
        run::wait(40.);
        at(&f, WM_LBUTTONDOWN, icon);
        assert!(f.swiping());
        assert_eq!(faults(|| at(&f, WM_LBUTTONUP, icon)), 0);
    }
    still(&f);
    assert_eq!(f.page.get(), 2);
    assert!(!f.folding(), "Nach dem Wischen wurde etwas gestartet oder geschlossen");

    // Senkrecht heraus, und waagerecht gewischt bis deutlich neben den Ordner
    at(&f, WM_LBUTTONDOWN, icon);
    assert_eq!(faults(|| at(&f, WM_MOUSEMOVE, (icon.0 + 3., icon.1 + 12.))), 1, "Senkrecht zieht das Symbol heraus");
    let f = open(1);
    at(&f, WM_LBUTTONDOWN, icon);
    assert_eq!(faults(|| at(&f, WM_MOUSEMOVE, (icon.0 - 40., icon.1))), 0);
    assert_eq!(faults(|| at(&f, WM_MOUSEMOVE, (-60., icon.1))), 0, "Knapp daneben ist noch Wischen");
    assert!(f.swiping());
    assert_eq!(faults(|| at(&f, WM_MOUSEMOVE, (-80., icon.1))), 1, "Deutlich neben dem Ordner löst sich das Symbol");
    assert!(!f.swiping());

    // ---- Punkte, Mausrad und Tastatur
    let f = open(1);
    let d = f.dot(3);
    at(&f, WM_LBUTTONDOWN, (d.x, d.y));
    at(&f, WM_LBUTTONUP, (d.x, d.y));
    still(&f);
    assert!(f.page.get() == 3 && !f.folding());
    wheel(&f, 120);
    still(&f);
    assert_eq!(f.page.get(), 2, "Mausrad nach oben geht zurück");
    run::wait(130.);
    for _ in 0..3 {
        wheel(&f, -40);
    }
    still(&f);
    assert_eq!(f.page.get(), 3, "Feine Schritte zählen erst zusammen als eine Raste");
    f.turn(0, 0.);
    still(&f);
    let mut seen = vec![];
    for _ in 0..40 {
        assert_eq!(f.page_of(f.focus.get()), f.page.get(), "Die Auswahl liegt immer auf der sichtbaren Seite");
        seen.push(f.focus.get());
        key(&f, VK_TAB);
    }
    assert!(seen == (0..40).collect::<Vec<_>>() && f.focus.get() == 0, "Tab erreicht jedes Symbol: {seen:?}");
    key(&f, VK_RIGHT);
    assert_eq!((f.page.get(), f.focus.get()), (1, 9));
    key(&f, VK_LEFT);
    key(&f, VK_LEFT);
    assert_eq!((f.page.get(), f.focus.get()), (0, 0), "Am Anfang ist Schluss");
    key(&f, VK_TAB);
    key(&f, VK_TAB);
    let mut rows = vec![];
    for _ in 0..20 {
        rows.push(f.focus.get());
        key(&f, VK_DOWN);
    }
    assert!(rows.starts_with(&[2, 5, 8, 11]) && f.focus.get() == 39, "Pfeil runter geht über die Seiten bis zum letzten: {rows:?}");
    key(&f, VK_UP);
    assert_eq!(f.focus.get(), 36);
    // Enter startet das gewählte Symbol; das Ziel fehlt hier, also kommt eine Meldung.
    assert_eq!(faults(|| key(&f, VK_RETURN)), 1, "Gegenprobe: Ein echter Start wäre aufgefallen");

    // ---- Sortieren über Seitengrenzen: am Rand halten blättert.
    f.turn(0, 0.);
    still(&f);
    let order = || app().group(f.group).unwrap().items.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
    let was = order();
    f.sorting.set(true);
    let (from, to) = (f.tile_rect(0).center(), f.tile_rect(4).center());
    at(&f, WM_LBUTTONDOWN, from);
    assert_eq!(f.picked.get(), Some(0));
    at(&f, WM_MOUSEMOVE, (from.0 + 30., from.1));
    at(&f, WM_MOUSEMOVE, (l_width(&f) - 8., to.1));
    run::wait(400.);
    assert_eq!(f.page.get(), 0, "Kurzes Streifen am Rand blättert nicht");
    assert!(until(1500., || f.page.get() == 1), "Halten am Rand blättert");
    at(&f, WM_MOUSEMOVE, to);
    still(&f);
    at(&f, WM_MOUSEMOVE, to);
    save(&f.pixels().unwrap(), "sortieren");
    at(&f, WM_LBUTTONUP, to);
    let mut want = was.clone();
    want.swap(0, 13);
    assert_eq!(order(), want, "Getauscht wird über die Seitengrenze hinweg");
    assert_eq!(f.page.get(), 1);
    // Das Mausrad blättert mit getragenem Symbol. Gleich losgelassen darf es nicht mit dem Symbol der alten Seite tauschen.
    // Ohne Animationen steht die neue Seite sofort, dann zählt das Symbol, das dort zu sehen ist.
    run::wait(500.);
    at(&f, WM_LBUTTONDOWN, to);
    at(&f, WM_MOUSEMOVE, from);
    wheel(&f, -120);
    assert_eq!(f.page.get(), 2);
    at(&f, WM_LBUTTONUP, from);
    if !moving {
        want.swap(13, 18);
    }
    assert_eq!(order(), want, "Beim Blättern abgelegt, tauscht das Symbol mit einem unsichtbaren");
    if !moving {
        f.turn(1, 0.);
    }
    still(&f);
    assert_eq!(f.page.get(), 1, "Ohne Ziel kommt die Seite des Symbols zurück");
    // Ohne Ziel losgelassen: nichts ändert sich, und die Seite des Symbols kommt zurück.
    run::wait(500.);
    at(&f, WM_LBUTTONDOWN, to);
    at(&f, WM_MOUSEMOVE, (5., to.1));
    assert!(until(1500., || f.page.get() == 0));
    still(&f);
    at(&f, WM_LBUTTONUP, (5., to.1));
    still(&f);
    assert!(order() == want && f.page.get() == 1 && f.sorting.get());
    // Auf dem Glas wischen beendet das Sortieren nicht, ein Klick darauf schon.
    swipe(&f, (12., 200.), (-170., 0.), 10);
    still(&f);
    assert!(f.sorting.get() && f.page.get() == 2);
    at(&f, WM_LBUTTONDOWN, (12., 200.));
    at(&f, WM_LBUTTONUP, (12., 200.));
    assert!(!f.sorting.get() && !f.folding());

    // Halten beginnt das Sortieren. Die Punkte ragen in den Rand der untersten Kachel; dort abgelegt zählt sie.
    f.turn(0, 0.);
    still(&f);
    let was = order();
    let (from, dot) = (f.tile_rect(0).center(), f.dot(1));
    sys::pretend_foreground(Some(f.hwnd())); // Halten zählt nur im aktiven Ordner.
    send(&f, WM_ACTIVATE, 1);
    at(&f, WM_LBUTTONDOWN, from);
    assert!(!f.sorting.get() && until(900., || f.sorting.get()) && f.picked.get() == Some(0), "Halten greift das Symbol");
    at(&f, WM_MOUSEMOVE, (from.0 + 30., from.1 + 60.));
    at(&f, WM_MOUSEMOVE, (dot.x, dot.y - 3.));
    at(&f, WM_LBUTTONUP, (dot.x, dot.y - 3.));
    let mut want = was.clone();
    want.swap(0, 7);
    assert_eq!(order(), want, "Auf den Punkten abgelegt, tauscht das Symbol mit der Kachel darunter");
    assert!(f.sorting.get() && f.page.get() == 0);
    key(&f, VK_ESCAPE);
    assert!(!f.sorting.get() && !f.folding(), "Esc beendet zuerst das Sortieren");
    sys::pretend_foreground(None);

    // Neue Einträge zeigen sich gleich; wird es weniger, bleibt keine leere Seite stehen.
    f.turn(0, 0.);
    still(&f);
    a.state.borrow_mut().groups[1].items.push(AppEntry { id: Guid::new(), name: "Neu".into(), target: text(&data.join("neu.exe")), ..Default::default() });
    f.refresh();
    still(&f);
    assert_eq!(f.page.get(), 4);
    a.state.borrow_mut().groups[1].items.truncate(12);
    f.refresh();
    assert_eq!((f.page.get(), f.layout.get().pages), (1, 2));

    // ---- Der Ordner ist immer gleich groß und füllt sich von oben links; erst der zehnte Eintrag bringt eine zweite Seite.
    let size = (f.bounds().width, f.bounds().height);
    for n in [0, 1, 4, 9, 10, 18, 19] {
        a.state.borrow_mut().groups[1].items = entries(n);
        f.refresh();
        f.turn(0, 0.);
        still(&f);
        assert_eq!((f.bounds().width, f.bounds().height), size, "{n} Einträge ändern die Größe nicht");
        assert_eq!(f.layout.get().pages, n.div_ceil(9).max(1), "{n} Einträge");
        let first = f.tile_rect(0);
        for i in 0..n.min(9) {
            let r = f.tile_rect(i);
            assert_eq!(((r.x - first.x) / r.width, (r.y - first.y) / r.height), ((i % 3) as f64, (i / 3) as f64), "Platz {i} von {n}");
        }
        if n > 9 {
            assert!(f.tile_rect(9).x > f.layout.get().width, "Der zehnte liegt rechts auf der nächsten Seite");
        }
    }
    a.state.borrow_mut().groups[1].items = entries(12);
    f.refresh();

    // ---- Auf- und Zugehen von einer hinteren Seite, reduzierte Bewegung, Aussehen
    a.close_flyout();
    quiet();
    a.state.borrow_mut().settings.animations = false;
    let f = open(1);
    key(&f, VK_RIGHT);
    assert!(f.page.get() == 1 && !f.sliding(), "Ohne Bewegung steht die Seite sofort");
    swipe(&f, icon, (170., 0.), 12);
    assert!(f.page.get() == 0 && !f.sliding());
    a.state.borrow_mut().groups[1].items = entries(31);
    if std::env::var("DB_BILDER").is_ok() {
        let root = std::env::var("SystemRoot").unwrap();
        let apps = ["notepad", "regedit", "System32\\taskmgr", "System32\\charmap", "explorer", "System32\\mstsc", "System32\\cleanmgr", "System32\\magnify", "System32\\msinfo32", "System32\\osk", "System32\\cmd", "System32\\perfmon", "System32\\control"];
        for (i, e) in a.state.borrow_mut().groups[1].items.iter_mut().enumerate() {
            e.target = format!("{root}\\{}.exe", apps[(i + i / 13 * 5) % 13]);
        }
    }
    for (name, liquid, frosted, light) in [("matt", false, false, true), ("milchglas", false, true, true), ("liquid-hell", true, false, true), ("liquid-dunkel", true, false, false)] {
        backdrop::pretend(Some(wallpaper(light)));
        let s = BubbleSettings { liquid_glass: liquid, frosted_folders: frosted, animations: false, ..Default::default() };
        look::apply(&s, None, None);
        a.state.borrow_mut().settings = s;
        let f = open(1);
        assert_eq!(f.layout.get().pages, 4);
        run::wait(if std::env::var("DB_BILDER").is_ok() { 1200. } else { 0. });
        save(&f.pixels().unwrap(), name);
        key(&f, VK_RIGHT);
        key(&f, VK_TAB);
        save(&f.pixels().unwrap(), &format!("{name}-fokus"));
        at(&f, WM_LBUTTONDOWN, icon);
        at(&f, WM_MOUSEMOVE, (icon.0 - 10., icon.1));
        at(&f, WM_MOUSEMOVE, (icon.0 - 160., icon.1));
        save(&f.pixels().unwrap(), &format!("{name}-wischen"));
        at(&f, WM_LBUTTONUP, (icon.0 - 160., icon.1));
    }
    a.close_flyout();

    // ---- Hoher Kontrast, andere Skalierung, kleiner Bildschirm
    sys::pretend_contrast(true);
    let s = a.state.borrow().settings.clone();
    look::apply(&s, None, None);
    let f = open(1);
    run::wait(if std::env::var("DB_BILDER").is_ok() { 1200. } else { 0. });
    key(&f, VK_TAB);
    save(&f.pixels().unwrap(), "kontrast");
    a.close_flyout();
    sys::pretend_contrast(false);
    look::apply(&s, None, None);
    let f = open(1);
    run::wait(if std::env::var("DB_BILDER").is_ok() { 1200. } else { 0. });
    for (k, w, h, columns, per_page, pages) in [(1.5, 2560., 1400., 3, 9, 4), (2., 3840., 2100., 3, 9, 4), (1., 1024., 380., 3, 6, 6), (2., 700., 900., 2, 6, 6), (1., 300., 200., 1, 1, 31)] {
        f.place_in(Rect::new(0., 0., w, h), k);
        let l = f.layout.get();
        assert_eq!((l.columns, l.per_page, l.pages), (columns, per_page, pages), "{k} {w}×{h}");
        let (b, last) = (f.bounds(), f.dot(pages - 1));
        assert!(b.width <= w && b.height <= h, "Der Ordner passt auf den Bildschirm: {k} {w}×{h}");
        assert!(f.dot(0).x > 0. && last.x < l.width && last.y < l.height, "Alle Punkte liegen im Glas");
        let lowest = (0..31).filter(|i| f.page_of(*i) == 0).map(|i| f.icon_rect(i).bottom()).fold(0., f64::max);
        assert!((last.y - (lowest + l.height) / 2.).abs() < 1., "Die Punkte stehen mittig zwischen Symbolen und Rand: {k} {w}×{h}");
        for page in 0..pages {
            f.turn(page, 0.);
            let here = (0..31).filter(|i| f.page_of(*i) == page);
            assert!(here.clone().count() > 0 && here.map(|i| f.tile_rect(i)).all(|r| r.x >= 0. && r.right() <= l.width && r.y >= 0. && r.bottom() <= l.height + 1.), "Jedes Symbol ist auf seiner Seite ganz zu sehen: {k} {w}×{h}, Seite {page}");
        }
        f.turn(0, 0.);
        save(&f.pixels().unwrap(), &format!("groesse-{k}-{w}"));
    }
    a.close_flyout();

    // ---- Einstellung: Schritte ändern nur die Grenze, nie den Inhalt.
    a.show_settings();
    run::wait(600.);
    let w = a.settings().unwrap();
    w.select_scope(settings::Scope::Folder);
    run::wait(600.);
    let extra = || app().state.borrow().settings.extra_pages;
    assert!(w.kit().press((settings::EXTRA, 1)), "Der Schritt fehlt in den Einstellungen");
    assert_eq!(extra(), 4);
    w.kit().paint();
    save(&w.kit().pixels().unwrap(), "einstellungen");
    for _ in 0..4 {
        run::wait(30.);
        w.kit().paint();
        w.kit().press((settings::EXTRA, 0));
    }
    w.kit().paint();
    w.kit().press((settings::EXTRA, 0));
    assert_eq!(extra(), 0, "Weniger als keine zusätzliche Seite gibt es nicht");
    assert_eq!(a.state.borrow().groups[1].items.len(), 31, "Eine kleinere Grenze nimmt nichts weg");
    assert_eq!(open(1).layout.get().pages, 4, "und zeigt weiter alles");
    a.close_flyout();
    a.state.borrow_mut().settings.columns = 5;
    let f = open(1);
    assert_eq!((f.layout.get().per_page, f.layout.get().pages), (15, 3), "Fünf Spalten, drei Seiten");
    a.close_flyout();
    backdrop::pretend(None);
    sys::pretend_cursor(None);
    a.finish();
    let _ = std::fs::remove_dir_all(&data);
}
fn l_width(f: &Flyout) -> f64 {
    sys::bounds(f.hwnd()).width / f.scale.get()
}
