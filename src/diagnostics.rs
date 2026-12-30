//! Verbrauch dieses Prozesses, Diagnosebericht und die Vorschaubilder für den Bildvergleich.
use crate::app::app;
use crate::core::loc::t;
use crate::core::{BubbleGroup, Fault, Guid, Res};
use crate::infra::json::Writer;
use crate::infra::{files, log};
use crate::ui::look;
use crate::ui::settings::{Scope, Tint};
use crate::win::gfx::Pixels;
use crate::win::{run, shell, sys};
use std::time::Instant;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount, GetProcessTimes};

pub fn executable() -> String {
    std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
}
pub fn processors() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}
/// Rechenzeit seit dem Start in Sekunden
pub fn cpu_seconds() -> f64 {
    let mut t = [FILETIME::default(); 4];
    let [a, b, kernel, user] = &mut t;
    unsafe {
        let _ = GetProcessTimes(GetCurrentProcess(), a, b, kernel, user);
    }
    let s = |f: FILETIME| (((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64) as f64 / 1e7;
    s(t[2]) + s(t[3])
}
/// Belegter und eigener Speicher in Byte
pub fn memory() -> (usize, usize) {
    let mut m = PROCESS_MEMORY_COUNTERS_EX { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
    unsafe {
        let _ = GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut m).cast::<PROCESS_MEMORY_COUNTERS>(), m.cb);
    }
    (m.WorkingSetSize, m.PrivateUsage)
}
pub fn handles() -> u32 {
    let mut n = 0;
    unsafe {
        let _ = GetProcessHandleCount(GetCurrentProcess(), &mut n);
    }
    n
}
/// Misst `seconds` lang und schreibt einen Bericht in den Datenordner.
pub fn measure(seconds: f64, done: impl FnOnce(Res<String>) + 'static) {
    let (cpu, before, start) = (cpu_seconds(), handles(), Instant::now());
    run::after(seconds * 1000., move || {
        let wall = start.elapsed().as_secs_f64();
        let single = (cpu_seconds() - cpu) / wall * 100.;
        done(write(single, wall, before));
    });
}
fn write(single: f64, wall: f64, before: u32) -> Res<String> {
    let a = app();
    let (ws, private) = memory();
    let (gdi, user) = sys::gui_resources();
    let mib = |v: usize| v as f64 / 1048576.;
    let n = unsafe { GetLocalTime() };
    let mut w = Writer::new(true);
    w.object(|w| {
        w.text("Timestamp", &log::now());
        w.text("OS", &format!("Microsoft Windows NT {}", sys::version()));
        w.text("Runtime", concat!("Rust ", env!("CARGO_PKG_VERSION")));
        w.double("DurationSeconds", wall);
        w.int("LogicalProcessors", processors() as i64);
        w.double("CpuPercentOneCore", single);
        w.double("CpuPercentAllCores", single / processors() as f64);
        w.double("WorkingSetMiB", mib(ws));
        w.double("PrivateMiB", mib(private));
        w.double("ManagedMiB", 0.);
        w.int("HandlesBefore", before as i64);
        w.int("HandlesAfter", handles() as i64);
        w.int("GdiObjects", gdi as i64);
        w.int("UserObjects", user as i64);
        w.int("IconCache", shell::cached_icons() as i64);
        w.int("Groups", a.state.borrow().groups.len() as i64);
        w.text("DesktopMode", &a.host.get().status());
        w.flag("PopupOpen", a.has_flyout());
        w.text("Gpu", &t("Nicht gemessen", "Not measured"));
        w.text("GamingFrametimes", &t("Nicht gemessen", "Not measured"));
        w.text("Note", &t("Momentaufnahme dieses Prozesses. Keine Aussage über Spiele-Frametimes oder alle Hardwarekonfigurationen.", "Snapshot of this process. Says nothing about game frame times or every hardware configuration."));
    });
    let name = format!("diagnostics-{:04}{:02}{:02}-{:02}{:02}{:02}-{:03}.json", n.wYear, n.wMonth, n.wDay, n.wHour, n.wMinute, n.wSecond, n.wMilliseconds);
    let path = crate::core::text::combine(&a.data, &name);
    files::write(&path, w.out.as_bytes(), false)?;
    Ok(path)
}

/// Dieselben acht Ansichten wie im Original, aus einer Kopie der Gruppen
pub fn preview() -> Res<()> {
    let a = app();
    if a.state.borrow().groups.is_empty() {
        return Err(Fault::operation("Für die Vorschau eine Kopie der gewünschten Gruppen bereitstellen."));
    }
    {
        let mut s = a.state.borrow_mut();
        s.groups.truncate(1);
        s.groups[0].name = "Gaming".into();
        s.groups[0].show_name = false;
        s.groups.push(BubbleGroup { id: Guid::new(), name: "Arbeit".into(), show_name: false, ..Default::default() });
        (s.settings.theme, s.settings.animations, s.settings.columns) = ("Light".into(), false, 3);
        look::apply(&s.settings, None, None);
    }
    a.rebuild();
    a.show_settings();
    let settings = || a.settings().ok_or_else(|| Fault::operation("Verwaltung fehlt."));
    settings()?.refresh_groups();
    settings()?.refresh_page();
    let save = |p: Option<Pixels>, name: &str| -> Res<()> { shell::save_png(&p.ok_or_else(|| Fault::operation("Bild fehlt."))?, &crate::core::text::combine(&a.data, name)) };
    let shot = |name: &str| -> Res<()> {
        let s = settings()?;
        s.kit().paint();
        save(s.kit().pixels(), name)
    };
    run::wait(2400.);
    shot("host-selected.png")?;
    settings()?.open_colors(Tint::Bubble);
    run::wait(250.);
    shot("picker-selected.png")?;
    settings()?.cancel_colors();
    settings()?.select_scope(Scope::Folder);
    run::wait(150.);
    shot("window-settings.png")?;
    settings()?.select_scope(Scope::Window);
    run::wait(150.);
    shot("app-settings.png")?;
    settings()?.close();
    let b = a.bubbles()[0].clone();
    a.open(&b);
    run::wait(400.);
    let folder = |name: &str| save(a.flyout().and_then(|f| f.pixels()), name);
    folder("folder-selected.png")?;
    for (glass, opacity, name) in [(0.45, None, "folder-clear.png"), (0.85, None, "folder-matte.png"), (0.85, Some(0.), "folder-transparent.png")] {
        {
            let mut s = a.state.borrow_mut();
            s.settings.glass = glass;
            if let Some(o) = opacity {
                s.settings.window_opacity = o;
            }
        }
        a.apply_appearance();
        folder(name)?;
    }
    a.close_flyout();
    Ok(())
}
