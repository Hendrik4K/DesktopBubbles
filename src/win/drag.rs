//! Ziehen und Ablegen über OLE. Nach außen geht nur eine Wegwerfkopie der Verknüpfung.
use super::{desktop, run, shell};
use crate::core::loc::t;
use crate::core::text::{combine, directory, extension, from_wide, stem, wide};
use crate::core::{AppEntry, Fault, Guid, Res, targets};
use crate::infra::files;
use crate::infra::log;
use crate::infra::vault::MAX_LINK_BYTES;
use std::rc::Rc;
use windows::Win32::Foundation::{DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, GlobalFree, HGLOBAL, HWND, POINTL, S_OK};
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::{DROPFILES, DragQueryFileW, HDROP, SHCreateDataObject};
use windows::core::{BOOL, HRESULT, PCWSTR, Ref, implement};

pub const FORMAT: &str = "DesktopBubbles.Transfer";
fn format(name: &str) -> FORMATETC {
    let id = if name == "HDROP" { CF_HDROP.0 } else { unsafe { RegisterClipboardFormatW(PCWSTR(wide(name).as_ptr())) as u16 } };
    FORMATETC { cfFormat: id, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }
}
pub fn has(data: &IDataObject, name: &str) -> bool {
    unsafe { data.QueryGetData(&format(name)) == S_OK }
}
fn read(data: &IDataObject, name: &str) -> Option<Vec<u8>> {
    unsafe {
        let mut m = data.GetData(&format(name)).ok()?;
        let block = m.u.hGlobal;
        let p = GlobalLock(block);
        let bytes = (!p.is_null()).then(|| std::slice::from_raw_parts(p.cast::<u8>(), GlobalSize(block)).to_vec());
        let _ = GlobalUnlock(block);
        ReleaseStgMedium(&mut m);
        bytes
    }
}
fn write(data: &IDataObject, name: &str, bytes: &[u8]) -> Res<()> {
    unsafe {
        let block: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        let p = GlobalLock(block);
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p.cast(), bytes.len());
        let _ = GlobalUnlock(block);
        let medium = STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: block }, pUnkForRelease: Default::default() };
        if let Err(e) = data.SetData(&format(name), &medium, true) {
            let _ = GlobalFree(Some(block));
            return Err(e.into());
        }
    }
    Ok(())
}
pub fn dropped_files(data: &IDataObject) -> Vec<String> {
    unsafe {
        let Ok(mut m) = data.GetData(&format("HDROP")) else { return vec![] };
        let drop = HDROP(m.u.hGlobal.0);
        let count = DragQueryFileW(drop, u32::MAX, None);
        let list = (0..count)
            .map(|i| {
                let mut b = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
                DragQueryFileW(drop, i, Some(&mut b));
                from_wide(&b)
            })
            .collect();
        ReleaseStgMedium(&mut m);
        list
    }
}
fn effect(data: &IDataObject, name: &str) -> u32 {
    read(data, name).filter(|b| b.len() >= 4).map_or(0, |b| u32::from_le_bytes(b[..4].try_into().unwrap()))
}

// ---------------------------------------------------------------- Ausgehend
pub struct Outgoing {
    pub token: String,
    pub group: Guid,
    pub entry: Guid,
    pub name: String,
    pub file: String,
    pub desktop_path: String,
    pub hash: String,
    pub data: Option<IDataObject>,
}
pub fn safe_name(name: &str) -> String {
    let kept: String = name.chars().filter(|c| !c.is_control() && !"\"<>|:*?\\/".contains(*c)).take(80).collect();
    let mut value = kept.trim().trim_end_matches('.').to_string();
    if value.trim().is_empty() {
        value = "Anwendung".into();
    }
    let first = value.split('.').next().unwrap_or("").to_uppercase();
    let port = first.chars().count() == 4 && (first.starts_with("COM") || first.starts_with("LPT")) && first.chars().nth(3).is_some_and(|c| c.is_ascii_digit());
    if ["CON", "PRN", "AUX", "NUL"].contains(&first.as_str()) || port { format!("App {value}") } else { value }
}
impl Outgoing {
    /// `source` ist das aufgelöste Ziel des Eintrags.
    pub fn new(data_folder: &str, group: Guid, entry: &AppEntry, source: &str, desktop_folder: Option<&str>) -> Res<Self> {
        let token = Guid::new().n();
        let own = extension(source).to_lowercase();
        let copy = (own == ".lnk" || own == ".url") && files::is_file(source);
        let ext = if copy { own } else if targets::is_web(source) { ".url".into() } else { ".lnk".into() };
        let name = safe_name(&entry.name);
        let folder = desktop_folder.map_or_else(desktop::personal_desktop, String::from);
        let taken = |n: &str| std::path::Path::new(&combine(&folder, n)).exists();
        let mut candidate = format!("{name}{ext}");
        let mut i = 1;
        while taken(&candidate) {
            candidate = format!("{name} (Bubble {i}){ext}");
            i += 1;
        }
        let staging = combine(&combine(data_folder, "drag-out"), &token);
        std::fs::create_dir_all(&staging)?;
        let file = combine(&staging, &candidate);
        if copy {
            if files::length(source)? > MAX_LINK_BYTES {
                return Err(Fault::io(t("Die Verknüpfung ist größer als 1 MB.", "The shortcut is larger than 1 MB.")));
            }
            files::copy_new(source, &file)?;
            if !desktop::relocated(source, &file)? || files::hash(source)? != files::hash(&file)? {
                return Err(Fault::io(t("Diese Verknüpfung lässt sich nicht sicher herausziehen. Sie bleibt in der Bubble.", "This shortcut can't be dragged out safely. It stays in the bubble.")));
            }
        } else if targets::is_web(source) {
            files::write(&file, format!("[InternetShortcut]\r\nURL={source}\r\n").as_bytes(), true)?;
        } else {
            shell::create_link(source, &file)?;
        }
        let hash = files::hash(&file)?;
        Ok(Self { token, group, entry: entry.id, name: entry.name.clone(), desktop_path: combine(&folder, &candidate), file, hash, data: None })
    }
    /// Datenobjekt mit eigenem Merkmal und der Exportkopie
    pub fn pack(&mut self) -> Res<IDataObject> {
        let data: IDataObject = unsafe { SHCreateDataObject(None, None, None)? };
        write(&data, FORMAT, self.token.as_bytes())?;
        let head = DROPFILES { pFiles: size_of::<DROPFILES>() as u32, fWide: true.into(), ..Default::default() };
        let mut block = unsafe { std::slice::from_raw_parts((&raw const head).cast::<u8>(), size_of::<DROPFILES>()) }.to_vec();
        block.extend(wide(&self.file).iter().chain(&[0u16]).flat_map(|c| c.to_le_bytes()));
        write(&data, "HDROP", &block)?;
        write(&data, "Preferred DropEffect", &DROPEFFECT_COPY.0.to_le_bytes())?;
        self.data = Some(data.clone());
        Ok(data)
    }
    /// Lässt ziehen; liefert die Wirkung (0 = abgebrochen).
    pub fn drag(&mut self) -> Res<u32> {
        let data = self.pack()?;
        let source: IDropSource = Source.into();
        let mut result = DROPEFFECT_NONE;
        let r = run::native(|| unsafe { DoDragDrop(&data, &source, DROPEFFECT_COPY | DROPEFFECT_MOVE, &mut result) });
        if r == DRAGDROP_S_DROP {
            Ok(result.0)
        } else if r.is_err() {
            Err(windows::core::Error::from_hresult(r).into())
        } else {
            Ok(0)
        }
    }
    /// Bestätigung durch das Ziel über die Shell-Formate
    pub fn acknowledged(&self) -> bool {
        let Some(data) = &self.data else { return false };
        let accepted = DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0;
        ["Logical Performed DropEffect", "Performed DropEffect", "Paste Succeeded"].iter().any(|n| effect(data, n) & accepted != 0)
    }
    fn same(&self, path: &str) -> bool {
        files::is_file(path) && files::length(path).is_ok_and(|l| l <= MAX_LINK_BYTES) && files::is_reparse(path).is_ok_and(|r| !r) && files::hash(path).is_ok_and(|h| h == self.hash)
    }
    pub fn on_desktop(&self) -> bool {
        self.same(&self.desktop_path)
    }
    /// Legt die geprüfte Kopie auf den Desktop, ohne etwas zu überschreiben.
    pub fn write_to_desktop(&self) -> Res<String> {
        let folder = directory(&self.desktop_path).unwrap_or("").to_string();
        std::fs::create_dir_all(&folder)?;
        let (name, ext) = (safe_name(&self.name), extension(&self.file));
        let temporary = combine(&folder, &format!(".DesktopBubbles-return-{}.tmp", self.token));
        let matches = |p: &str| -> Res<bool> { Ok(self.same(p) && desktop::relocated(&self.file, p)?) };
        let work = || -> Res<String> {
            files::copy_new(&self.file, &temporary)?;
            if files::hash(&temporary)? != self.hash {
                return Err(Fault::io(t("Die Desktop-Kopie konnte nicht geprüft werden.", "The desktop copy could not be verified.")));
            }
            for i in 0..10000 {
                let destination = combine(&folder, &if i == 0 { format!("{name}{ext}") } else { format!("{name} (Bubble {i}){ext}") });
                if matches(&destination)? {
                    return Ok(destination);
                }
                let exists = || std::path::Path::new(&destination).exists();
                if exists() {
                    continue;
                }
                if let Err(e) = files::rename(&temporary, &destination, false) {
                    if exists() {
                        continue;
                    }
                    return Err(e);
                }
                if !matches(&destination)? {
                    return Err(Fault::io(t("Die Desktop-Verknüpfung konnte nicht geprüft werden. Der Eintrag bleibt in der Gruppe.", "The desktop shortcut could not be verified. The entry stays in the group.")));
                }
                return Ok(destination);
            }
            Err(Fault::io(t("Kein freier Dateiname auf dem Desktop gefunden.", "No free file name found on the desktop.")))
        };
        let result = work();
        files::discard(&temporary);
        result
    }
    /// Entfernt nur die eigene Kopie und ihren leeren Ordner.
    pub fn cleanup(&self) {
        let done = std::fs::remove_file(&self.file).and_then(|()| std::fs::remove_dir(directory(&self.file).unwrap_or("")));
        if let Err(e) = done {
            log::write(&format!("Kept outgoing staging file: {e}"));
        }
    }
    pub fn file_stem(&self) -> &str {
        stem(&self.file)
    }
}
#[implement(IDropSource)]
struct Source;
impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape.as_bool() {
            DRAGDROP_S_CANCEL
        } else if keys.0 & MK_LBUTTON.0 == 0 {
            DRAGDROP_S_DROP
        } else {
            S_OK
        }
    }
    fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

// ---------------------------------------------------------------- Eingehend
pub trait DropZone {
    /// Wirkung am Bildschirmpunkt
    fn over(&self, data: &IDataObject, x: i32, y: i32) -> u32;
    fn dropped(&self, data: &IDataObject, x: i32, y: i32);
    fn left(&self) {}
}
#[implement(IDropTarget)]
struct Target {
    zone: Rc<dyn DropZone>,
    data: std::cell::RefCell<Option<IDataObject>>,
}
fn allow(want: u32, allowed: *mut DROPEFFECT) {
    unsafe {
        if !allowed.is_null() {
            *allowed = DROPEFFECT((*allowed).0 & want);
        }
    }
}
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, p: &POINTL, e: *mut DROPEFFECT) -> windows::core::Result<()> {
        *self.data.borrow_mut() = data.cloned();
        allow(data.as_ref().map_or(0, |d| self.zone.over(d, p.x, p.y)), e);
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, p: &POINTL, e: *mut DROPEFFECT) -> windows::core::Result<()> {
        let data = self.data.borrow().clone();
        allow(data.map_or(0, |d| self.zone.over(&d, p.x, p.y)), e);
        Ok(())
    }
    fn DragLeave(&self) -> windows::core::Result<()> {
        self.data.borrow_mut().take();
        self.zone.left();
        Ok(())
    }
    fn Drop(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, p: &POINTL, e: *mut DROPEFFECT) -> windows::core::Result<()> {
        self.data.borrow_mut().take();
        if let Some(d) = data.as_ref() {
            allow(self.zone.over(d, p.x, p.y), e);
            self.zone.dropped(d, p.x, p.y);
        }
        Ok(())
    }
}
pub fn token(data: &IDataObject) -> Option<String> {
    has(data, FORMAT).then(|| read(data, FORMAT)).flatten().filter(|b| b.len() == 32).and_then(|b| String::from_utf8(b).ok())
}
pub fn has_files(data: &IDataObject) -> bool {
    has(data, "HDROP")
}
pub fn accept_drops(h: HWND, zone: Rc<dyn DropZone>) {
    let target: IDropTarget = Target { zone, data: Default::default() }.into();
    if let Err(e) = unsafe { RegisterDragDrop(h, &target) } {
        log::write(&format!("Drop target: {e}"));
    }
}
pub fn refuse_drops(h: HWND) {
    unsafe {
        let _ = RevokeDragDrop(h);
    }
}
