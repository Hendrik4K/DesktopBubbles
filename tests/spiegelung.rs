//! Die Spiegelung einer stehenden Bubble folgt dem Desktop. Läuft ohne Maus, Tastatur und sichtbare Fenster:
//! Die Bubbles sind durchsichtig, und das Desktopbild gibt der Test vor.
use desktopbubbles::app::{App, app};
use desktopbubbles::core::{BubbleGroup, BubbleSettings, BubbleState, Guid, Part, geometry};
use desktopbubbles::duplicates::Duplicates;
use desktopbubbles::start;
use desktopbubbles::ui::look;
use desktopbubbles::win::gfx::Pixels;
use desktopbubbles::win::{backdrop, glass, run, sys};
use std::time::Instant;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::UI::WindowsAndMessaging::*;

const TOP: f64 = 120.;
/// Desktop mit Verlauf in einer Grundfarbe, damit jede Stelle anders aussieht
fn paint(color: [u8; 3]) -> Pixels {
    let r = sys::virtual_screen();
    let mut p = Pixels::new((r.right - r.left) as usize, (r.bottom - r.top) as usize);
    let w = p.width;
    for (i, v) in p.data.chunks_exact_mut(4).enumerate() {
        let wave = ((i % w) / 3 + (i / w) / 5) % 60;
        v.copy_from_slice(&[color[0] + wave as u8, color[1] + wave as u8, color[2] + wave as u8, 255]);
    }
    p
}
/// So muss das Glas der Bubble über genau diesem Desktop aussehen.
fn expected(desk: &Pixels, i: usize) -> Vec<u8> {
    let b = app().bubbles()[i].clone();
    let (t, screen, bleed) = (b.tile_bounds(), sys::virtual_screen(), backdrop::BLEED);
    let (l, u) = ((t.x.floor() as i32 - bleed).max(screen.left), (t.y.floor() as i32 - bleed).max(screen.top));
    let (r, d) = ((t.x.floor() as i32 + t.width.ceil() as i32 + bleed).min(screen.right), (t.y.floor() as i32 + t.height.ceil() as i32 + bleed).min(screen.bottom));
    let cut = backdrop::crop(desk, l - screen.left, u - screen.top, r - l, d - u);
    let a = app();
    let s = a.state.borrow();
    let k = sys::scale(b.hwnd());
    let o = look::liquid(&s.settings, Part::Bubble, s.group(b.group), geometry::bubble_radius(&s.settings, s.group(b.group)) * k, k);
    let g = glass::prepare(&cut, k, l as f64, u as f64);
    glass::render(&g, t.x.round_ties_even() - l as f64, t.y.round_ties_even() - u as f64, t.width.ceil() as usize, t.height.ceil() as usize, &o, 1.).data
}
fn right(desk: &Pixels) -> bool {
    (0..2).all(|i| app().bubbles()[i].lens().is_some_and(|l| l.data == expected(desk, i)))
}
/// Wartet, bis beide Bubbles genau diesen Desktop spiegeln.
fn follows(desk: &Pixels, ms: f64) -> bool {
    let start = Instant::now();
    while !right(desk) {
        if start.elapsed().as_secs_f64() * 1000. > ms {
            return false;
        }
        run::wait(40.);
    }
    true
}
fn hide() {
    for b in app().bubbles() {
        b.fade(Some(0.), 0., 1.);
    }
}

#[test]
fn spiegelung_folgt_dem_desktop() {
    let data = std::env::temp_dir().join(format!("DesktopBubbles-spiegelung-{}", std::process::id()));
    let (mine, shared) = (data.join("desktop"), data.join("gemeinsam"));
    std::fs::create_dir_all(&mine).unwrap();
    std::fs::create_dir_all(&shared).unwrap();
    let text = |p: &std::path::Path| p.to_string_lossy().into_owned();
    unsafe {
        let _ = OleInitialize(None);
    }
    run::start();
    let a = App::install(&text(&data), true, Some(text(&data.join("ersatz")))).ok().unwrap();
    if sys::high_contrast() || !sys::transparency() {
        return eprintln!("Übersprungen: Windows zeigt hier keine Transparenz.");
    }
    let work = sys::primary().work;
    // Dicht nebeneinander: Der Nachbar liegt im Überstand, den das Glas nach innen biegt.
    let group = |x: f64| BubbleGroup { id: Guid::new(), name: "Test".into(), x: work.x + x, y: work.y + TOP, ..Default::default() };
    *a.state.borrow_mut() = BubbleState { settings: BubbleSettings { liquid_glass: true, animations: false, ..Default::default() }, groups: vec![group(200.), group(290.)], ..Default::default() };

    // Programmstart: Explorer zeigt noch die alten Symbole und nimmt sie erst später vom Bild, ohne Meldung.
    let (old, new) = (paint([10, 20, 180]), paint([150, 60, 20]));
    backdrop::pretend(Some(old.clone()));
    let listener = start::listen("DesktopBubbles.Spiegelung.Test");
    a.rebuild_as(true);
    assert!(follows(&old, 3000.), "Nach dem Start fehlt die Spiegelung, oder sie zeigt mehr als den Desktop");
    run::wait(400.);
    let place = a.bubbles()[0].window_bounds();
    backdrop::pretend(Some(new.clone()));
    assert!(follows(&new, 6000.), "Nach dem Start blieb die alte Spiegelung stehen");
    assert_eq!(a.bubbles()[0].window_bounds().x, place.x, "Die Bubble darf sich dafür nicht bewegen");

    // Gleiches Bild: nachsehen ja, neu zeichnen nein.
    let send = |message: u32, wp: usize| unsafe {
        SendMessageW(listener, message, Some(WPARAM(wp)), Some(LPARAM(0)));
    };
    let (drawn, taken) = (a.bubbles()[0].samples.get(), backdrop::taken());
    send(WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC as usize);
    run::wait(1600.);
    assert_eq!(a.bubbles()[0].samples.get(), drawn, "Ohne Änderung darf keine Bubble neu rechnen");
    assert_eq!(backdrop::taken() - taken, 2, "Zwei Blicke in den ersten 1,6 Sekunden");

    // Aufwachen aus dem Ruhezustand
    let desk = paint([20, 150, 40]);
    backdrop::pretend(Some(desk.clone()));
    send(WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC as usize);
    assert!(follows(&desk, 1000.), "Nach dem Aufwachen blieb die alte Spiegelung stehen");

    // Etwas verschwindet vom Desktop
    let file = mine.join("Notiz.txt");
    std::fs::write(&file, "x").unwrap();
    let d = Duplicates::new(text(&mine), text(&shared));
    *a.duplicates.borrow_mut() = Some(d.clone());
    d.start();
    run::wait(1500.);
    let desk = paint([90, 90, 90]);
    backdrop::pretend(Some(desk.clone()));
    std::fs::remove_file(&file).unwrap();
    assert!(follows(&desk, 1000.), "Nach einer Änderung auf dem Desktop blieb die alte Spiegelung stehen");

    // Hintergrundwechsel und andere Auflösung: Die Meldung kommt, bevor das neue Bild ganz zu sehen ist.
    for (message, color) in [(WM_SETTINGCHANGE, [160, 160, 20]), (WM_DISPLAYCHANGE, [30, 120, 190])] {
        send(message, 0);
        run::wait(1000.);
        hide(); // Danach baut das Programm die Bubbles sichtbar neu auf.
        run::wait(1000.);
        let desk = paint(color);
        backdrop::pretend(Some(desk.clone()));
        assert!(follows(&desk, 5000.), "Nach Meldung {message:#x} blieb die alte Spiegelung stehen");
    }

    // Im Ruhezustand ist Schluss: Nach dem letzten Blick holt das Programm kein Bild mehr.
    let start = Instant::now();
    let before = backdrop::taken();
    while start.elapsed().as_secs() < 46 {
        run::wait(500.);
    }
    let after = backdrop::taken();
    assert!(after - before <= 3, "{} Blicke statt höchstens 3", after - before);
    run::wait(12000.);
    assert_eq!(backdrop::taken(), after, "Das Programm sieht dauernd nach");
    backdrop::pretend(None);
    a.finish();
    let _ = std::fs::remove_dir_all(&data);
}
