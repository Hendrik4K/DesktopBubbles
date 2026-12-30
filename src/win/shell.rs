//! Shell: Verknüpfungen lesen und anlegen, Symbole, Namen, Starten, installierte Apps, Dateidialoge.
use super::gfx::{Icon, Pixels};
use super::run;
use crate::core::loc::t;
use crate::core::targets;
use crate::core::text::{combine, directory, ends_ic, extension, from_wide, fully_qualified, starts_ic, stem, upper, wide};
use crate::core::{AppEntry, Fault, Kind, Res};
use crate::infra::{files, log};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use windows::Win32::Foundation::{HWND, SIZE};
use windows::Win32::Graphics::Gdi::{BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDIBits, GetObjectW, HBITMAP};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_NORMAL, GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, SW_HIDE, SW_SHOWNORMAL};
use windows::core::{HSTRING, Interface, PCWSTR, w};

/// Felder einer .lnk-Datei, gelesen ohne sie aufzulösen
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Link {
    pub target: String,
    pub arguments: String,
    pub folder: String,
    pub description: String,
}
pub fn read_link(path: &str) -> Res<Link> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.cast::<IPersistFile>()?.Load(&HSTRING::from(path), STGM_READ)?;
        let mut b = vec![0u16; 32768];
        let mut text = |get: &dyn Fn(&mut [u16]) -> windows::core::Result<()>| {
            b[0] = 0;
            get(&mut b).map(|()| from_wide(&b)).unwrap_or_default()
        };
        let mut out = Link { target: text(&|b| link.GetPath(b, std::ptr::null_mut(), 0)), arguments: text(&|b| link.GetArguments(b)), folder: text(&|b| link.GetWorkingDirectory(b)), description: text(&|b| link.GetDescription(b)) };
        // GetPath kürzt auf 260 Zeichen; längere Ziele stehen in der Kennungsliste.
        if (out.target.is_empty() || out.target.encode_utf16().count() >= 259)
            && let Ok(id) = link.GetIDList()
        {
            if let Ok(name) = SHGetNameFromIDList(id, SIGDN_FILESYSPATH) {
                out.target = name.to_string().unwrap_or_default();
                CoTaskMemFree(Some(name.0.cast()));
            }
            CoTaskMemFree(Some(id.cast()));
        }
        Ok(out)
    }
}
/// Verknüpfung mit eigenen Argumenten, für Prüfläufe
pub fn create_link_with(target: &str, arguments: &str, destination: &str) -> Res<()> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(target))?;
        link.SetArguments(&HSTRING::from(arguments))?;
        link.SetWorkingDirectory(&HSTRING::from(directory(target).unwrap_or("")))?;
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(destination), true)?;
    }
    Ok(())
}
pub fn create_link(target: &str, destination: &str) -> Res<()> {
    if !targets::exists(target) {
        return Err(Fault::new(Kind::NotFound, t("Das Ziel fehlt; es wurde nichts herausgezogen.", "The target is missing; nothing was dragged out.")));
    }
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        if targets::is_store(target) {
            link.SetPath(&HSTRING::from(combine(&super::sys::folder(&FOLDERID_Windows), "explorer.exe")))?;
            link.SetArguments(&HSTRING::from(format!("\"{target}\"")))?;
        } else {
            link.SetPath(&HSTRING::from(target))?;
            link.SetWorkingDirectory(&HSTRING::from(if files::is_dir(target) { target } else { directory(target).unwrap_or("") }))?;
        }
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(destination), true)?;
    }
    Ok(())
}
/// Adresse einer .url-Datei
pub fn read_url(path: &str) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let text = crate::infra::json::decode(&bytes);
    text.lines().map(str::trim).find(|l| starts_ic(l, "URL=")).map(|l| l[4..].to_string())
}

fn execute(file: &str, parameters: Option<&str>, verb: Option<&str>, hidden: bool, wait: Option<u32>) -> Res<()> {
    let (file_w, par, verb_w) = (wide(file), parameters.map(wide), verb.map(wide));
    let ptr = |v: &Option<Vec<u16>>| v.as_ref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr()));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_DDEWAIT | SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(file_w.as_ptr()),
        lpParameters: ptr(&par),
        lpVerb: ptr(&verb_w),
        nShow: if hidden { SW_HIDE.0 } else { SW_SHOWNORMAL.0 },
        ..Default::default()
    };
    let result = run::native(|| unsafe { ShellExecuteExW(&mut info) });
    if !info.hProcess.is_invalid() {
        unsafe {
            if let Some(ms) = wait {
                windows::Win32::System::Threading::WaitForSingleObject(info.hProcess, ms);
            }
            let _ = windows::Win32::Foundation::CloseHandle(info.hProcess);
        }
    }
    result.map_err(|e| {
        let f = Fault::from(e);
        Fault::new(f.kind, tr_start(file, &f.message))
    })
}
fn tr_start(file: &str, reason: &str) -> String {
    crate::tr!("„{}“ konnte nicht gestartet werden.\n{}", "“{}” could not be started.\n{}", file, reason)
}
pub fn open(target: &str) -> Res<()> {
    execute(target, None, None, false, None)
}
pub fn run_elevated(file: &str, parameters: &str) -> Res<()> {
    execute(file, Some(parameters), Some("runas"), true, Some(30000))
}
pub fn launch(target: &str) -> Res<()> {
    if !targets::is_allowed(target) {
        return Err(Fault::operation(t("Ungültiges Ziel.", "Invalid target.")));
    }
    if !targets::exists(target) {
        return Err(Fault::new(Kind::NotFound, t("Das Ziel wurde verschoben oder gelöscht. Bitte den Eintrag neu hinzufügen.", "The target was moved or deleted. Please add the entry again.")));
    }
    if targets::is_store(target) { execute("explorer.exe", Some(target), None, false, None) } else { open(target) }
}
/// Nur für den vollen Selbsttest: holt die Fenster nach „Alle minimieren“ zurück.
pub fn undo_minimize_all() -> Res<()> {
    unsafe {
        let shell: IShellDispatch = CoCreateInstance(&Shell, None, CLSCTX_INPROC_SERVER)?;
        shell.UndoMinimizeALL()?;
    }
    Ok(())
}
pub fn minimize_all() -> Res<()> {
    unsafe {
        let shell: IShellDispatch = CoCreateInstance(&Shell, None, CLSCTX_INPROC_SERVER)?;
        shell.MinimizeAll()?;
    }
    Ok(())
}

// ---------------------------------------------------------------- Namen
fn version_text(path: &str) -> Option<String> {
    unsafe {
        let file = HSTRING::from(path);
        let size = GetFileVersionInfoSizeW(&file, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&file, None, size, data.as_mut_ptr().cast()).ok()?;
        let query = |name: &str| -> Option<(*mut core::ffi::c_void, u32)> {
            let (mut p, mut n) = (std::ptr::null_mut(), 0);
            (VerQueryValueW(data.as_ptr().cast(), &HSTRING::from(name), &mut p, &mut n).as_bool() && !p.is_null() && n > 0).then_some((p, n))
        };
        let own = query("\\VarFileInfo\\Translation").filter(|(_, n)| *n >= 4).map(|(p, _)| {
            let p = p.cast::<u16>();
            format!("{:04X}{:04X}", *p, *p.add(1))
        });
        for code in own.into_iter().chain(["040904B0", "040904E4", "04090000"].map(String::from)) {
            let read = |field: &str| {
                let (p, n) = query(&format!("\\StringFileInfo\\{code}\\{field}"))?;
                let text = from_wide(std::slice::from_raw_parts(p.cast::<u16>(), n as usize)).trim().to_string();
                (!text.is_empty()).then_some(text)
            };
            if let Some(name) = read("FileDescription").or_else(|| read("ProductName")) {
                return Some(name);
            }
        }
        None
    }
}
/// Anzeigename eines Eintrags aus Programmdatei, Beschreibung oder Dateiname
pub fn friendly_name(original: &str) -> Option<String> {
    let (mut target, mut description) = (original.to_string(), String::new());
    if ends_ic(original, ".lnk") {
        let link = read_link(original).unwrap_or_default();
        target = link.target;
        description = link.description;
    }
    if ends_ic(&target, ".exe")
        && files::is_file(&target)
        && let Some(name) = version_text(&target)
    {
        return Some(name);
    }
    let description = description.trim();
    if !description.is_empty() {
        if starts_ic(description, "Den ") && ends_ic(description, " starten") && description.len() >= 12 {
            return Some(description[4..description.len() - 8].to_string());
        }
        return Some(description.to_string());
    }
    let s = stem(&target);
    (!s.trim().is_empty()).then(|| s.to_string())
}

// ---------------------------------------------------------------- Symbole
fn premultiply(data: &mut [u8]) {
    for p in data.chunks_exact_mut(4) {
        let a = p[3] as u32;
        for c in &mut p[..3] {
            *c = ((*c as u32 * a + 127) / 255) as u8;
        }
    }
}
fn from_bitmap(bitmap: HBITMAP) -> Option<Pixels> {
    unsafe {
        let mut b = BITMAP::default();
        GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some((&raw mut b).cast()));
        if b.bmWidth <= 0 || b.bmHeight == 0 {
            return None;
        }
        let mut p = Pixels::new(b.bmWidth as usize, b.bmHeight.unsigned_abs() as usize);
        let mut info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: b.bmWidth, biHeight: -b.bmHeight.abs(), biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let dc = CreateCompatibleDC(None);
        let lines = GetDIBits(dc, bitmap, 0, p.height as u32, Some(p.data.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        if lines == 0 {
            return None;
        }
        if p.data.chunks_exact(4).all(|c| c[3] == 0) {
            p.data.chunks_exact_mut(4).for_each(|c| c[3] = 255);
        }
        // Das Original liest die Bilder der Shell als nicht vormultipliziert; so bleiben die Ränder gleich.
        premultiply(&mut p.data);
        Some(p)
    }
}
fn from_source(factory: &IWICImagingFactory, source: &IWICBitmapSource) -> windows::core::Result<Pixels> {
    unsafe {
        let c = factory.CreateFormatConverter()?;
        c.Initialize(source, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0., WICBitmapPaletteTypeCustom)?;
        let (mut width, mut height) = (0, 0);
        c.GetSize(&mut width, &mut height)?;
        let mut p = Pixels::new(width as usize, height as usize);
        c.CopyPixels(std::ptr::null(), width * 4, &mut p.data)?;
        Ok(p)
    }
}
pub fn load_image(path: &str, width: Option<u32>) -> Res<Pixels> {
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let d = f.CreateDecoderFromFilename(&HSTRING::from(path), None, windows::Win32::Foundation::GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        let frame: IWICBitmapSource = d.GetFrame(0)?.cast()?;
        let Some(width) = width else { return Ok(from_source(&f, &frame)?) };
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let s = f.CreateBitmapScaler()?;
        s.Initialize(&frame, width, ((h as f64 * width as f64 / w.max(1) as f64).round() as u32).max(1), WICBitmapInterpolationModeFant)?;
        Ok(from_source(&f, &s.cast()?)?)
    }
}
/// Eingebettetes Bild (PNG)
pub fn decode_image(bytes: &'static [u8]) -> Res<Pixels> {
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = f.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let d = f.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        Ok(from_source(&f, &d.GetFrame(0)?.cast()?)?)
    }
}
pub fn save_png(p: &Pixels, path: &str) -> Res<()> {
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = f.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(path), windows::Win32::Foundation::GENERIC_WRITE.0)?;
        let e = f.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        e.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        e.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(|| Fault::io("PNG"))?;
        frame.Initialize(None)?;
        let b = f.CreateBitmapFromMemory(p.width as u32, p.height as u32, &GUID_WICPixelFormat32bppPBGRA, p.width as u32 * 4, &p.data)?;
        let c = f.CreateFormatConverter()?;
        c.Initialize(&b, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0., WICBitmapPaletteTypeCustom)?;
        frame.WriteSource(&c, std::ptr::null())?;
        frame.Commit()?;
        e.Commit()?;
        Ok(())
    }
}
/// Vorlagen für Symbole: Die große braucht nur, wer mehr Bildpunkte zeichnet, als die übliche hat.
const EDGES: (i32, i32) = (128, 256);
/// Kante der Vorlage für ein Symbol, das `width` Bildpunkte breit erscheint
pub fn icon_edge(width: f64) -> i32 {
    if width > EDGES.0 as f64 { EDGES.1 } else { EDGES.0 }
}
/// Hat ein Programm nur ein kleines Symbol, setzt Windows es unvergrößert in die Mitte: In der großen Vorlage wäre
/// es dann halb so groß wie in der üblichen.
fn only_small(usual: &Pixels, large: &Pixels) -> bool {
    const CORE: usize = 48;
    let core = |p: &Pixels| -> Option<Vec<u8>> {
        let (x, y) = (p.width.checked_sub(CORE)? / 2, p.height.checked_sub(CORE)? / 2);
        Some((y..y + CORE).flat_map(|row| p.row(row)[x * 4..(x + CORE) * 4].to_vec()).collect())
    };
    core(usual).is_some_and(|c| c.chunks_exact(4).any(|v| v != &c[..4]) && core(large).as_ref() == Some(&c))
}
fn extract(target: &str, edge: i32) -> Option<Pixels> {
    let found = extract_at(target, edge);
    if edge > EDGES.0
        && let Some(large) = &found
        && let Some(usual) = extract_at(target, EDGES.0).filter(|u| only_small(u, large))
    {
        return Some(usual);
    }
    found
}
fn extract_at(target: &str, edge: i32) -> Option<Pixels> {
    let ext = extension(target).to_lowercase();
    if [".png", ".jpg", ".jpeg", ".ico", ".bmp"].contains(&ext.as_str()) && files::is_file(target) {
        return load_image(target, Some(edge as u32)).map_err(|e| log::write(&format!("Icon: {e}"))).ok();
    }
    let name = HSTRING::from(if targets::is_web(target) { ".url" } else { target });
    unsafe {
        if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItemImageFactory>(&name, None)
            && let Ok(bitmap) = item.GetImage(SIZE { cx: edge, cy: edge }, SIIGBF_ICONONLY)
        {
            let p = from_bitmap(bitmap);
            let _ = DeleteObject(bitmap.into());
            if p.is_some() {
                return p;
            }
        }
        let mut info = SHFILEINFOW::default();
        if SHGetFileInfoW(&name, FILE_ATTRIBUTE_NORMAL, Some(&mut info), size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_USEFILEATTRIBUTES) == 0 || info.hIcon.is_invalid() {
            return None;
        }
        let picture = CoCreateInstance::<_, IWICImagingFactory>(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).and_then(|f| from_source(&f, &f.CreateBitmapFromHICON(info.hIcon)?.cast()?));
        let _ = DestroyIcon(info.hIcon);
        picture.ok()
    }
}
/// Alle Apps aus dem Startmenü, nach Namen sortiert
pub fn store_apps() -> Res<Vec<AppEntry>> {
    unsafe {
        let folder: IShellItem = SHCreateItemFromParsingName(w!("shell:AppsFolder"), None)?;
        let list: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut out = vec![];
        loop {
            let mut one = [None];
            if list.Next(&mut one, None).is_err() {
                break;
            }
            let Some(item) = one[0].take() else { break };
            let text = |kind| -> String {
                item.GetDisplayName(kind).map_or(String::new(), |p| {
                    let s = p.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(p.0.cast()));
                    s
                })
            };
            let (name, path) = (text(SIGDN_NORMALDISPLAY), text(SIGDN_PARENTRELATIVEPARSING));
            if path.trim().is_empty() {
                continue;
            }
            let target = if fully_qualified(&path) || targets::is_store(&path) { path } else { format!("{}{path}", targets::APPS_PREFIX) };
            if let Ok(entry) = targets::create(&target, Some(&name)) {
                out.push(entry);
            }
        }
        out.sort_by(|a, b| compare(&a.name, &b.name));
        Ok(out)
    }
}
/// Sprachliche Reihenfolge ohne Groß- und Kleinschreibung
pub fn compare(a: &str, b: &str) -> std::cmp::Ordering {
    use windows::Win32::Globalization::{COMPARE_STRING_FLAGS, CompareStringEx, LINGUISTIC_IGNORECASE};
    let (x, y): (Vec<u16>, Vec<u16>) = (a.encode_utf16().collect(), b.encode_utf16().collect());
    let r = unsafe { CompareStringEx(PCWSTR::null(), COMPARE_STRING_FLAGS(LINGUISTIC_IGNORECASE.0), &x, &y, None, None, None) };
    match r.0 {
        1 => std::cmp::Ordering::Less,
        2 => std::cmp::Ordering::Equal,
        3 => std::cmp::Ordering::Greater,
        _ => a.cmp(b),
    }
}

type Job = Box<dyn FnOnce() + Send>;
type Waiting = Vec<Box<dyn FnOnce(Option<Rc<Icon>>)>>;
/// Symbole im Hintergrund; der Speicher gehört dem Oberflächenfaden.
#[derive(Default)]
pub struct Icons {
    worker: RefCell<Option<Sender<Job>>>,
    cache: RefCell<HashMap<String, Option<Rc<Icon>>>>,
    order: RefCell<VecDeque<String>>,
    waiting: RefCell<HashMap<String, Waiting>>,
}
thread_local! {
    static ICONS: Icons = Icons::default();
}
fn work(jobs: Receiver<Job>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    for job in jobs {
        job();
    }
}
fn queue(job: Job) {
    ICONS.with(|i| {
        let mut worker = i.worker.borrow_mut();
        let sender = worker.get_or_insert_with(|| {
            let (s, r) = channel();
            let _ = std::thread::Builder::new().name("Symbole".into()).stack_size(512 * 1024).spawn(move || work(r));
            s
        });
        let _ = sender.send(job);
    });
}
pub fn cached_icons() -> usize {
    ICONS.with(|i| i.cache.borrow().len())
}
/// Liefert das Symbol sofort aus dem Speicher oder später über `ready`. `width` ist die gezeichnete Breite in
/// Bildpunkten. Fehlt die große Vorlage noch, kommt bis dahin die übliche.
pub fn icon(target: &str, width: f64, ready: impl FnOnce(Option<Rc<Icon>>) + 'static) -> Option<Rc<Icon>> {
    let (edge, usual) = (icon_edge(width), upper(target));
    let key = if edge == EDGES.0 { usual.clone() } else { format!("{usual}|{edge}") };
    let small = move || ICONS.with(|i| i.cache.borrow().get(&usual).cloned().flatten());
    let meanwhile = small();
    let found = ICONS.with(|i| i.cache.borrow().get(&key).cloned());
    if let Some(found) = found {
        return found;
    }
    let first = ICONS.with(|i| {
        let mut w = i.waiting.borrow_mut();
        let list = w.entry(key.clone()).or_default();
        list.push(Box::new(ready));
        list.len() == 1
    });
    if first {
        let target = target.to_string();
        queue(Box::new(move || {
            let pixels = extract(&target, edge);
            run::remote(move || {
                let icon = pixels.map(|p| Rc::new(Icon::new(p))).or_else(small);
                let waiting = ICONS.with(|i| {
                    i.order.borrow_mut().push_back(key.clone());
                    i.cache.borrow_mut().insert(key.clone(), icon.clone());
                    while i.order.borrow().len() > 384 {
                        let old = i.order.borrow_mut().pop_front();
                        i.cache.borrow_mut().remove(&old.unwrap_or_default());
                    }
                    i.waiting.borrow_mut().remove(&key).unwrap_or_default()
                });
                for ready in waiting {
                    ready(icon.clone());
                }
            });
        }));
    }
    meanwhile
}
fn ask<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static, ready: impl FnOnce(T) + 'static) {
    thread_local! {
        static ANSWERS: RefCell<HashMap<u64, Box<dyn FnOnce(Box<dyn std::any::Any>)>>> = RefCell::default();
        static NEXT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    }
    let id = NEXT.with(|n| {
        n.set(n.get() + 1);
        n.get()
    });
    ANSWERS.with(|a| {
        a.borrow_mut().insert(id, Box::new(move |v| if let Ok(v) = v.downcast::<T>() { ready(*v) }))
    });
    queue(Box::new(move || {
        let value = work();
        run::remote(move || {
            if let Some(f) = ANSWERS.with(|a| a.borrow_mut().remove(&id)) {
                f(Box::new(value));
            }
        });
    }));
}
pub fn ask_name(target: String, ready: impl FnOnce(Option<String>) + 'static) {
    ask(move || friendly_name(&target), ready);
}
pub fn ask_store_apps(ready: impl FnOnce(Res<Vec<AppEntry>>) + 'static) {
    ask(store_apps, ready);
}

// ---------------------------------------------------------------- Dateidialoge
pub struct Dialog<'a> {
    pub title: String,
    /// Paare aus Bezeichnung und Muster
    pub filters: &'a [(String, &'a str)],
    pub many: bool,
    pub folders: bool,
    pub save_as: Option<String>,
}
pub fn choose(owner: Option<HWND>, d: Dialog) -> Vec<String> {
    let work = || -> windows::core::Result<Vec<String>> {
        unsafe {
            let dialog: IFileDialog = if d.save_as.is_some() { CoCreateInstance::<_, IFileSaveDialog>(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?.cast()? } else { CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?.cast()? };
            dialog.SetTitle(&HSTRING::from(d.title.as_str()))?;
            let mut options = dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR;
            if d.many {
                options |= FOS_ALLOWMULTISELECT;
            }
            if d.folders {
                options |= FOS_PICKFOLDERS | FOS_PATHMUSTEXIST;
            } else {
                options |= FOS_PATHMUSTEXIST | if d.save_as.is_some() { FOS_OVERWRITEPROMPT } else { FOS_FILEMUSTEXIST };
            }
            dialog.SetOptions(options)?;
            let names: Vec<(HSTRING, HSTRING)> = d.filters.iter().map(|(n, p)| (HSTRING::from(n.as_str()), HSTRING::from(*p))).collect();
            let specs: Vec<COMDLG_FILTERSPEC> = names.iter().map(|(n, p)| COMDLG_FILTERSPEC { pszName: PCWSTR(n.as_ptr()), pszSpec: PCWSTR(p.as_ptr()) }).collect();
            if !specs.is_empty() {
                dialog.SetFileTypes(&specs)?;
            }
            if let Some(name) = &d.save_as {
                dialog.SetFileName(&HSTRING::from(name.as_str()))?;
                dialog.SetDefaultExtension(&HSTRING::from(extension(name).trim_start_matches('.')))?;
            }
            dialog.Show(owner)?;
            let path = |item: IShellItem| -> windows::core::Result<String> {
                let p = item.GetDisplayName(SIGDN_FILESYSPATH)?;
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0.cast()));
                Ok(s)
            };
            if let Ok(open) = dialog.cast::<IFileOpenDialog>() {
                let list = open.GetResults()?;
                return (0..list.GetCount()?).map(|i| path(list.GetItemAt(i)?)).collect();
            }
            Ok(vec![path(dialog.GetResult()?)?])
        }
    };
    run::native(work).unwrap_or_default()
}
