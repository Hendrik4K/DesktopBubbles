//! Die Verwaltungsteile des Selbsttests auf einem eigenen Windows-Desktop: Nichts erscheint am Bildschirm, und Maus
//! und Tastatur bleiben unberührt.
use desktopbubbles::app::App;
use desktopbubbles::smoke;
use desktopbubbles::win::gfx::Pixels;
use desktopbubbles::win::{backdrop, run, sys};
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::System::StationsAndDesktops::*;
use windows::core::w;

#[test]
fn verwaltung() {
    unsafe {
        let desktop = CreateDesktopW(w!("DesktopBubblesVerwaltung"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x01FF, None).unwrap();
        SetThreadDesktop(desktop).unwrap();
        let _ = OleInitialize(None);
    }
    let data = std::env::temp_dir().join(format!("DesktopBubbles-verwaltung-{}", std::process::id()));
    std::fs::create_dir_all(&data).unwrap();
    run::start();
    let a = App::install(&data.to_string_lossy(), true, Some(data.join("ersatz").to_string_lossy().into_owned())).ok().unwrap();
    let r = sys::virtual_screen();
    let mut p = Pixels::new((r.right - r.left) as usize, (r.bottom - r.top) as usize);
    let w = p.width;
    for (i, v) in p.data.chunks_exact_mut(4).enumerate() {
        let wave = ((i % w) / 6 + (i / w) / 9) % 120;
        v.copy_from_slice(&[90 + wave as u8, 60 + wave as u8, 40 + wave as u8, 255]);
    }
    backdrop::pretend(Some(p));
    let done = smoke::management();
    if let Ok(folder) = std::env::var("DB_BILDER") {
        for f in std::fs::read_dir(&data).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "png")) {
            std::fs::copy(f.path(), format!("{folder}\\{}", f.file_name().to_string_lossy())).unwrap();
        }
    }
    backdrop::pretend(None);
    sys::pretend_cursor(None);
    a.finish();
    let _ = std::fs::remove_dir_all(&data);
    let failed = done.map_err(|e| e.to_string()).unwrap();
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}
