//! Echter Desktop: Verknüpfungen prüfen und entfernen, Symbolplätze, Beobachtung neuer Verknüpfungen.
use super::{run, shell, sys};
use crate::core::icons::{self, Spot, Stray};
use crate::core::loc::t;
use crate::core::text::{directory, eq_ic, extension, from_wide, full_path, fully_qualified, trim_separator, upper, wide};
use crate::core::{Fault, Res};
use crate::infra::files;
use crate::infra::log;
use crate::infra::vault::{MAX_LINK_BYTES, ShortcutPlatform};
use std::cell::RefCell;
use std::collections::HashSet;
use std::time::Instant;
use windows::Win32::Foundation::{CloseHandle, HANDLE, POINT};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, IServiceProvider};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::Common::{ITEMIDLIST, STRRET};
use windows::Win32::UI::Shell::*;
use windows::core::{Interface, PCWSTR};

pub fn personal_desktop() -> String {
    sys::folder(&FOLDERID_Desktop)
}
pub fn shared_desktop() -> String {
    sys::folder(&FOLDERID_PublicDesktop)
}
pub fn is_link(path: &str) -> bool {
    let e = extension(path);
    eq_ic(e, ".lnk") || eq_ic(e, ".url")
}
fn stamp() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// `fixture` ersetzt den Desktop in Prüfläufen; dann wird Explorer nie gefragt.
#[derive(Default)]
pub struct Platform {
    pub fixture: Option<String>,
    icons: RefCell<Option<(u64, Option<Vec<Spot>>)>>,
}
impl Platform {
    pub fn new(fixture: Option<String>) -> Self {
        Self { fixture, ..Default::default() }
    }
}
impl ShortcutPlatform for Platform {
    fn personal_desktop(&self) -> String {
        self.fixture.clone().unwrap_or_else(personal_desktop)
    }
    fn is_personal_desktop_shortcut(&self, path: &str) -> bool {
        let desktop = self.personal_desktop();
        fully_qualified(path) && !desktop.is_empty() && is_link(path) && directory(&full_path(path)).is_some_and(|d| eq_ic(&trim_separator(d), &trim_separator(&full_path(&desktop))))
    }
    fn validate_relocated_shortcut(&self, source: &str, copy: &str) -> Res<bool> {
        relocated(source, copy)
    }
    fn desktop_icon_position(&self, path: &str) -> Option<(i32, i32)> {
        if self.fixture.is_some() {
            return None;
        }
        let mut cache = self.icons.borrow_mut();
        let now = stamp();
        if cache.as_ref().is_none_or(|c| now - c.0 > 2000) {
            *cache = Some((now, items()));
        }
        cache.as_ref()?.1.as_ref()?.iter().find(|i| eq_ic(&i.path, path)).map(|i| (i.x, i.y))
    }
    fn delete_original_if_unchanged(&self, path: &str, sha256: &str) -> Res<()> {
        if !self.is_personal_desktop_shortcut(path) || files::is_reparse(path)? {
            return Err(Fault::io(t("Diese Datei wird nicht vom Desktop entfernt.", "This file is not removed from the desktop.")));
        }
        let changed = || Fault::io(t("Das Desktop-Original wurde inzwischen verändert.", "The desktop original has changed in the meantime."));
        // Löschen und Lesen; nur Leser dürfen mitlesen, damit zwischen Prüfsumme und Löschen niemand schreibt.
        let handle = unsafe { CreateFileW(PCWSTR(files::long(path).as_ptr()), 0x80010000, FILE_SHARE_READ, None, OPEN_EXISTING, FILE_FLAG_OPEN_REPARSE_POINT | FILE_ATTRIBUTE_NORMAL, None) };
        let Ok(handle) = handle else { return Err(Fault::io(t("Desktop-Original ist gesperrt oder schreibgeschützt.", "The desktop original is locked or read-only."))) };
        let work = || -> Res<()> {
            let mut size = 0i64;
            unsafe { GetFileSizeEx(handle, &mut size)? };
            if size as u64 > MAX_LINK_BYTES {
                return Err(changed());
            }
            let mut data = vec![0u8; size as usize];
            let mut read = 0;
            unsafe { ReadFile(handle, Some(&mut data), Some(&mut read), None)? };
            if read as i64 != size || files::sha256(&data) != sha256 {
                return Err(changed());
            }
            let info = FILE_DISPOSITION_INFO { DeleteFile: true };
            unsafe { SetFileInformationByHandle(handle, FileDispositionInfo, (&raw const info).cast(), size_of::<FILE_DISPOSITION_INFO>() as u32) }.map_err(|_| Fault::io(t("Desktop-Original konnte nicht entfernt werden.", "The desktop original could not be removed.")))
        };
        let result = work();
        unsafe {
            let _ = CloseHandle(handle);
        }
        result
    }
}
/// Zeigt die Kopie an ihrem neuen Ort noch auf dasselbe Ziel?
pub fn relocated(source: &str, copy: &str) -> Res<bool> {
    if eq_ic(extension(source), ".url") {
        return Ok(shell::read_url(copy).is_some_and(|u| absolute_uri(&u)));
    }
    let (a, b) = (shell::read_link(source)?, shell::read_link(copy)?);
    Ok(!a.target.trim().is_empty() && fully_qualified(&a.target) && eq_ic(&a.target, &b.target) && a.arguments == b.arguments && a.folder == b.folder)
}
/// Näherung an Uri.TryCreate(Absolute): Schema und Rest, oder ein vollständiger Pfad
fn absolute_uri(text: &str) -> bool {
    let s = text.trim();
    if fully_qualified(s) {
        return true;
    }
    let Some((scheme, rest)) = s.split_once(':') else { return false };
    scheme.len() > 1 && scheme.starts_with(|c: char| c.is_ascii_alphabetic()) && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) && if ["http", "https", "ftp"].iter().any(|x| eq_ic(x, scheme)) { rest.trim_start_matches('/').len() < rest.len() && !rest.trim_start_matches('/').is_empty() } else { true }
}
/// Was eine Verknüpfung öffnet; nichts, wenn es nicht eindeutig ist
pub fn identity(path: &str) -> Option<String> {
    if eq_ic(extension(path), ".url") {
        return shell::read_url(path).map(|u| format!("url:{}", u.trim()));
    }
    let link = shell::read_link(path).ok()?;
    (!link.target.trim().is_empty() && fully_qualified(&link.target)).then(|| format!("{}|{}", full_path(&link.target), link.arguments.trim()))
}

// ---------------------------------------------------------------- Symbolplätze
struct Pidl(*mut ITEMIDLIST);
impl Drop for Pidl {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0.cast())) }
    }
}
struct View {
    folder: IFolderView,
    shell: IShellFolder,
}
impl View {
    /// Ordnet Explorer die Symbole selbst an? (S_OK)
    fn arranges_itself(&self) -> bool {
        unsafe { (Interface::vtable(&self.folder).GetAutoArrange)(Interface::as_raw(&self.folder)).0 == 0 }
    }
    fn open() -> windows::core::Result<View> {
        unsafe {
            let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
            let (location, root) = (VARIANT::from(0i32), VARIANT::default());
            let mut hwnd = 0;
            let dispatch = windows.FindWindowSW(&location, &root, SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH)?;
            let browser: IShellBrowser = dispatch.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
            let folder: IFolderView = browser.QueryActiveShellView()?.cast()?;
            let shell: IShellFolder = folder.GetFolder()?;
            Ok(View { folder, shell })
        }
    }
    fn all(&self) -> Vec<(String, Pidl, POINT)> {
        unsafe {
            let count = self.folder.ItemCount(SVGIO_ALLVIEW).unwrap_or(0);
            (0..count)
                .filter_map(|i| {
                    let p = Pidl(self.folder.Item(i).ok().filter(|p| !p.is_null())?);
                    let mut name = STRRET::default();
                    self.shell.GetDisplayNameOf(p.0, SHGDN_FORPARSING, &mut name).ok()?;
                    let mut b = [0u16; 1024];
                    StrRetToBufW(&mut name, Some(p.0), &mut b).ok()?;
                    let point = self.folder.GetItemPosition(p.0).ok()?;
                    Some((from_wide(&b), p, point))
                })
                .collect()
        }
    }
}
pub fn items() -> Option<Vec<Spot>> {
    match View::open() {
        Ok(v) => Some(v.all().into_iter().map(|(path, _, p)| Spot { path, x: p.x, y: p.y }).collect()),
        Err(e) => {
            log::write(&format!("Desktop icon positions unavailable: {e}"));
            None
        }
    }
}
/// Schiebt Symbole auf ihren Platz, wenn dort keines liegt. Liefert (verschoben, erledigt) als Pfade in Großschrift.
pub fn place_icons(wanted: &[(String, i32, i32)]) -> (HashSet<String>, HashSet<String>) {
    let (mut placed, mut settled) = (HashSet::new(), HashSet::new());
    let view = match View::open() {
        Ok(v) => v,
        Err(e) => {
            log::write(&format!("Desktop icons could not be positioned: {e}"));
            return (placed, settled);
        }
    };
    unsafe {
        if view.arranges_itself() {
            settled.extend(wanted.iter().map(|w| upper(&w.0)));
            return (placed, settled);
        }
        let mut spacing = POINT::default();
        let _ = view.folder.GetSpacing(&mut spacing);
        let mut others = view.all();
        for (path, x, y) in wanted {
            let Some(index) = others.iter().position(|o| eq_ic(&o.0, path)) else { continue };
            let taken = others.iter().any(|o| !eq_ic(&o.0, path) && (o.2.x - x).abs() < (spacing.x / 2).max(8) && (o.2.y - y).abs() < (spacing.y / 2).max(8));
            settled.insert(upper(path));
            if taken {
                continue;
            }
            let point = POINT { x: *x, y: *y };
            let pidl = others[index].1.0 as *const ITEMIDLIST;
            if view.folder.SelectAndPositionItems(1, &pidl, Some(&point), SVSI_POSITIONITEM.0 as u32).is_ok() {
                placed.insert(upper(path));
                others[index].2 = point;
            }
        }
    }
    (placed, settled)
}
/// Schiebt verdrängte Symbole zurück, soweit ihr Platz frei ist. Liefert, was danach noch nicht dort liegt;
/// nichts, wenn Explorer nicht antwortet.
pub fn return_icons(wanted: &[Stray]) -> Option<Vec<Stray>> {
    let view = View::open().inspect_err(|e| log::write(&format!("Desktop icons could not be returned: {e}"))).ok()?;
    if view.arranges_itself() {
        return Some(vec![]);
    }
    let spots = |all: &[(String, Pidl, POINT)]| all.iter().map(|(path, _, p)| Spot { path: path.clone(), x: p.x, y: p.y }).collect::<Vec<_>>();
    let all = view.all();
    let mut cell = POINT::default();
    let _ = unsafe { view.folder.GetSpacing(&mut cell) };
    let live = spots(&all);
    let moves = icons::moves(wanted, &live, (cell.x, cell.y));
    for to in &moves {
        let Some(item) = all.iter().find(|a| eq_ic(&a.0, &to.path)) else { continue };
        let pidl = item.1.0 as *const ITEMIDLIST;
        let _ = unsafe { view.folder.SelectAndPositionItems(1, &pidl, Some(&POINT { x: to.x, y: to.y }), SVSI_POSITIONITEM.0 as u32) };
    }
    let left = icons::strays(wanted, &live);
    if left.is_empty() {
        return Some(left);
    }
    log::write(&format!("Desktop icons returned: {} of {} displaced", moves.len(), left.len()));
    // Nur was eben verdrängt war, zählt weiter; die Lage ist die von jetzt.
    let left: Vec<Stray> = left.into_iter().map(|s| Stray { now: None, ..s }).collect();
    Some(icons::strays(&left, &spots(&view.all())))
}
/// Für den Installer: merkt sich alle Plätze, bevor er eine ältere App beendet, die das noch nicht selbst tut.
pub fn remember_icons(file: &str) -> Res<()> {
    let list = items().ok_or_else(|| Fault::io("Explorer nennt keine Symbolplätze."))?;
    crate::infra::icons::write(file, &list.into_iter().map(|home| Stray { home, now: None }).collect::<Vec<_>>())
}

/// Meldet auf dem Oberflächenfaden, wenn in einem Ordner etwas dazukommt, verschwindet oder den Namen wechselt
/// (`false`) oder eine Verknüpfung neu oder geändert ist (`true`); mit `every` auch jede andere Änderung.
pub fn watch(folder: String, every: bool, changed: fn(bool)) {
    let _ = std::thread::Builder::new().name("Desktop".into()).stack_size(128 * 1024).spawn(move || unsafe {
        let path = wide(&folder);
        let handle: HANDLE = match CreateFileW(PCWSTR(path.as_ptr()), FILE_LIST_DIRECTORY.0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, None) {
            Ok(h) => h,
            Err(e) => return log::write(&format!("Desktop watch unavailable: {e}")),
        };
        let mut buffer = vec![0u32; 2048];
        loop {
            let mut size = 0;
            if ReadDirectoryChangesW(handle, buffer.as_mut_ptr().cast(), 8192, false, FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE, Some(&mut size), None, None).is_err() {
                break;
            }
            let (mut hit, mut moved) = (size == 0, false); // Übergelaufen: lieber einmal zu viel nachsehen
            let bytes = buffer.as_ptr().cast::<u8>();
            let mut at = 0usize;
            while (at as u32) < size {
                let info = &*bytes.add(at).cast::<FILE_NOTIFY_INFORMATION>();
                let name = String::from_utf16_lossy(std::slice::from_raw_parts(info.FileName.as_ptr(), info.FileNameLength as usize / 2));
                hit |= is_link(&name) && info.Action != FILE_ACTION_REMOVED && info.Action != FILE_ACTION_RENAMED_OLD_NAME;
                moved |= every || info.Action != FILE_ACTION_MODIFIED;
                if info.NextEntryOffset == 0 {
                    break;
                }
                at += info.NextEntryOffset as usize;
            }
            if hit || moved {
                run::remote(move || changed(hit));
            }
        }
        let _ = CloseHandle(handle);
    });
}
