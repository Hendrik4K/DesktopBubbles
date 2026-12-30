//! Programmstart: Argumente, einzige Instanz, Nachrichtenfenster, Ablauf und Ende.
use crate::app::{App, VERSION, app, running};
use crate::core::loc::t;
use crate::core::text::{combine, directory, full_path, upper, wide};
use crate::core::{Fault, Res};
use crate::duplicates::Duplicates;
use crate::infra::location::{self, DataLocation};
use crate::infra::{files, log};
use crate::ui::tray::Tray;
use crate::win::run::{self, Window};
use crate::win::{desktop, sys};
use crate::diagnostics;
use std::cell::Cell;
use std::rc::Rc;
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::{FOLDERID_LocalAppData, FOLDERID_RoamingAppData};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

struct Listener {
    show: u32,
    quit: u32,
    taskbar: u32,
}
impl Window for Listener {
    fn message(self: Rc<Self>, _: HWND, message: u32, wp: WPARAM, _: LPARAM) -> Option<LRESULT> {
        if !running() {
            return None;
        }
        match message {
            WM_DISPLAYCHANGE => {
                app().desktop_changed();
                run::post(|| app().schedule_recovery());
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE => {
                // Windows meldet eine Umstellung oft mehrfach; einmal genügt.
                thread_local!(static WAITING: Cell<bool> = const { Cell::new(false) });
                if !WAITING.with(|w| w.replace(true)) {
                    run::post(|| {
                        WAITING.with(|w| w.set(false));
                        if !app().exiting() {
                            app().preferences_changed();
                        }
                    });
                }
            }
            // Während der Ruhe kann der Hintergrund gewechselt haben.
            WM_POWERBROADCAST if wp.0 as u32 == PBT_APMRESUMEAUTOMATIC => {
                app().desktop_changed();
                return Some(LRESULT(1));
            }
            WM_QUERYENDSESSION => {
                app().session_ending.set(true);
                app().flush();
                return Some(LRESULT(1));
            }
            WM_ENDSESSION => {
                if wp.0 != 0 {
                    app().finish();
                } else {
                    app().session_ending.set(false);
                }
            }
            m if m == self.taskbar => {
                log::write("TaskbarCreated: recovering desktop windows.");
                let tray = app().tray.borrow().clone();
                if let Some(t) = tray {
                    t.add();
                }
                app().desktop_changed();
                run::post(|| app().schedule_recovery());
            }
            m if m == self.show => run::post(|| app().show_settings()),
            m if m == self.quit => {
                log::write("Quit requested by setup.");
                run::post(|| app().quit());
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }
}
/// Nachrichtenfenster für andere Instanzen, den Installer und Meldungen von Windows
pub fn listen(title: &str) -> HWND {
    let (show, quit, taskbar) = (register(w!("DesktopBubbles.ShowSettings")), register(w!("DesktopBubbles.Quit")), register(w!("TaskbarCreated")));
    app().desktop_changed();
    run::window(Rc::new(Listener { show, quit, taskbar }), title, WS_POPUP, WINDOW_EX_STYLE(0), (0, 0, 0, 0), None)
}
fn register(name: PCWSTR) -> u32 {
    unsafe { RegisterWindowMessageW(name) }
}
struct Mutex(HANDLE);
impl Drop for Mutex {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
/// Kennung des Datenordners für Sperre und Nachrichtenfenster
pub fn hash(data: &str) -> String {
    files::sha256(upper(data).as_bytes())[..16].to_uppercase()
}
pub fn run(args: Vec<String>) -> i32 {
    std::panic::set_hook(Box::new(|p| log::write(&format!("FATAL {p}"))));
    run::start();
    unsafe {
        let _ = OleInitialize(None);
    }
    let code = Rc::new(Cell::new(0));
    let result = launch(&args, &code);
    let code = match result {
        Ok(()) => code.get(),
        Err(e) => {
            sys::error(&e);
            1
        }
    };
    if running() {
        app().finish();
    }
    unsafe {
        OleUninitialize();
    }
    code
}
fn launch(args: &[String], code: &Rc<Cell<i32>>) -> Res<()> {
    if let [a, file] = args
        && a == "--launch-probe"
    {
        return files::write(file, b"DesktopBubbles launch probe", false);
    }
    if let [a, file] = args
        && a == "--remember-icons"
    {
        // Der Installer wartet darauf; antwortet Explorer nicht, geht es ohne weiter.
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(5));
            std::process::exit(3);
        });
        code.set(if desktop::remember_icons(file).is_ok() { 0 } else { 3 });
        return Ok(());
    }
    let has = |name: &str| args.iter().any(|a| a == name);
    let (smoke, visual, idle) = (has("--smoke-test"), has("--design-preview"), has("--measure-idle"));
    let program = diagnostics::executable();
    let base = directory(&program).unwrap_or(".");
    let portable = has("--portable") || files::is_file(&combine(base, "portable.flag"));
    let given = args.iter().position(|a| a == "--data-dir").and_then(|i| args.get(i + 1));
    let local = combine(&sys::folder(&FOLDERID_LocalAppData), "DesktopBubbles");
    let requested = match given {
        Some(p) => full_path(p),
        None if portable => combine(base, "data"),
        None => local.clone(),
    };
    for (on, name) in [(smoke, "--smoke-test"), (visual, "--design-preview")] {
        if on && given.is_none() {
            return Err(Fault::operation(format!("{name} benötigt ein separates --data-dir.")));
        }
    }
    let place = DataLocation::select(&requested, &local, &location::is_writable)?;
    if (smoke || visual) && place.redirected {
        return Err(Fault::io("Der ausdrücklich gewählte Testdatenordner ist nicht beschreibbar."));
    }
    let data = place.path.clone();
    let id = hash(&data);
    let name = wide(&format!("Local\\DesktopBubbles-{id}"));
    let mutex = unsafe { CreateMutexW(None, true, PCWSTR(name.as_ptr())) };
    let taken = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let _mutex = Mutex(mutex?);
    let title = format!("DesktopBubbles.Message.{id}");
    if taken {
        let title = wide(&title);
        let show = register(w!("DesktopBubbles.ShowSettings"));
        unsafe {
            if let Ok(h) = FindWindowW(None, PCWSTR(title.as_ptr())) {
                let _ = SendNotifyMessageW(h, show, WPARAM(0), LPARAM(0));
            }
        }
        return Ok(());
    }
    place.prepare()?;
    log::set_folder(&data);
    if place.redirected {
        log::write(&format!("Benutzerdaten statt geschütztem Ordner: {}", place.requested));
    }
    let a = App::install(&data, portable, smoke.then(|| combine(&data, "desktop-ersatz")))?;
    let notices = a.shortcuts.recover(&a.state.borrow());
    notices.iter().for_each(|n| log::write(n));
    // Prüf- und Messläufe fassen den echten Desktop nie an.
    a.park.set(!smoke && !visual && !idle);
    if a.park.get() {
        let state = a.state.borrow().clone();
        a.shortcuts.unpark(&state)?.iter().for_each(|n| log::write(n));
        a.return_icons_after_start();
        let d = Duplicates::new(desktop::personal_desktop(), desktop::shared_desktop());
        *a.duplicates.borrow_mut() = Some(d.clone());
        run::post(move || run::post(move || d.start()));
        // Hier legt Windows das Hintergrundbild ab, auch beim automatischen Wechsel.
        let themes = combine(&sys::folder(&FOLDERID_RoamingAppData), "Microsoft\\Windows\\Themes");
        if files::is_dir(&themes) {
            desktop::watch(themes, true, |_| app().desktop_changed());
        }
    }
    listen(&title);
    *a.tray.borrow_mut() = Some(Tray::new());
    if smoke {
        let failed = combine(&data, "smoke-failure.txt");
        let code = code.clone();
        run::post(move || {
            if let Err(e) = crate::smoke::run(has_flag("--appearance-only")) {
                log::write(&format!("SMOKE FAILED {}", e.message));
                let _ = files::write(&failed, e.message.as_bytes(), false);
                code.set(2);
            }
            app().quit();
        });
    } else {
        a.rebuild();
        a.resolve_names();
        if !has("--background") || a.state.borrow().groups.is_empty() {
            a.show_settings();
        }
        if visual {
            let failed = combine(&data, "preview-failure.txt");
            let code = code.clone();
            run::post(move || {
                if let Err(e) = diagnostics::preview() {
                    log::write(&e.message);
                    let _ = files::write(&failed, e.message.as_bytes(), false);
                    code.set(4);
                }
                app().quit();
            });
        }
        if let Some(text) = a.store.recovery_notice.borrow().clone() {
            sys::inform(&text, &t("DesktopBubbles · Wiederherstellung", "DesktopBubbles · Recovery"));
        }
        if !notices.is_empty() {
            let mut distinct: Vec<&str> = vec![];
            notices.iter().for_each(|n| {
                if !distinct.contains(&n.as_str()) {
                    distinct.push(n);
                }
            });
            sys::inform(&distinct.join("\n"), &t("DesktopBubbles · Verknüpfungen wiederhergestellt", "DesktopBubbles · Shortcuts restored"));
        }
        if idle {
            let code = code.clone();
            run::after(2000., move || {
                diagnostics::measure(15., move |r| {
                    if let Err(e) = r {
                        log::write(&e.message);
                        code.set(3);
                    }
                    app().quit();
                })
            });
        }
    }
    log::write(&format!("Started {}, Rust {VERSION}, portable={portable}, data={data}", sys::version()));
    run::pump(|| false);
    Ok(())
}
fn has_flag(name: &str) -> bool {
    std::env::args().any(|a| a == name)
}
