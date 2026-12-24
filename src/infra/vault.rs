//! Gesicherte Desktop-Verknüpfungen samt Wiederherstellungsdaten.
use super::json::{Reader, Writer, decode, parse};
use super::{files, store};
use crate::core::loc::t;
use crate::core::model::Guid;
use crate::core::targets::{MANAGED_PREFIX, is_managed, managed_file};
use crate::core::text::{combine, eq_ic, extension, file_name, full_path, fully_qualified, stem};
use crate::core::{Fault, Kind, Res};
use std::rc::Rc;

pub const MAX_LINK_BYTES: u64 = 1024 * 1024;

/// Was der Speicher von Windows braucht; in Tests ersetzt.
pub trait ShortcutPlatform {
    fn personal_desktop(&self) -> String;
    fn is_personal_desktop_shortcut(&self, path: &str) -> bool;
    fn validate_relocated_shortcut(&self, source: &str, copy: &str) -> Res<bool>;
    fn delete_original_if_unchanged(&self, path: &str, sha256: &str) -> Res<()>;
    fn desktop_icon_position(&self, _path: &str) -> Option<(i32, i32)> {
        None
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PreparedShortcut {
    pub target: String,
    pub remove_original: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ParkedShortcut {
    pub target: String,
    pub path: String,
    pub spot: Option<(i32, i32)>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShortcutRecord {
    pub file_name: String,
    pub source: String,
    pub sha256: String,
    pub phase: String,
    pub move_requested: bool,
    pub restored_path: Option<String>,
    pub desktop_x: Option<i32>,
    pub desktop_y: Option<i32>,
    pub parked_path: Option<String>,
    pub parked_x: Option<i32>,
    pub parked_y: Option<i32>,
}
impl ShortcutRecord {
    fn spot(&self) -> Option<(i32, i32)> {
        self.desktop_x.zip(self.desktop_y)
    }
}

pub struct ShortcutVault {
    root: String,
    platform: Rc<dyn ShortcutPlatform>,
}
fn bad_entry() -> Fault {
    Fault::data(t("Ungültiger Wiederherstellungseintrag.", "Invalid recovery entry."))
}
fn matches(path: &str, hash: &str) -> bool {
    files::is_file(path) && files::length(path).is_ok_and(|l| l <= MAX_LINK_BYTES) && files::is_reparse(path).is_ok_and(|r| !r) && files::hash(path).is_ok_and(|h| h == hash)
}

impl ShortcutVault {
    pub fn new(data_directory: &str, platform: Rc<dyn ShortcutPlatform>) -> Res<Self> {
        let root = combine(&full_path(data_directory), "shortcuts");
        std::fs::create_dir_all(&root)?;
        if files::is_reparse(&root)? {
            return Err(Fault::io(t("Der Verknüpfungsspeicher darf kein Dateisystem-Link sein.", "The shortcut storage must not be a file system link.")));
        }
        Ok(Self { root, platform })
    }
    pub fn resolve(&self, target: &str) -> Res<String> {
        if !target.starts_with(MANAGED_PREFIX) {
            return Ok(target.to_string());
        }
        let name = managed_file(target).ok_or_else(|| Fault::data(t("Ungültige gespeicherte Verknüpfung.", "Invalid saved shortcut.")))?;
        let path = combine(&self.root, name);
        if files::is_file(&path) && files::is_reparse(&path)? {
            return Err(Fault::io(t("Verknüpfungsspeicher enthält einen Dateisystem-Link.", "The shortcut storage contains a file system link.")));
        }
        Ok(path)
    }
    pub fn record(&self, target: &str) -> Res<Option<ShortcutRecord>> {
        if !is_managed(target) {
            return Ok(None);
        }
        let path = self.resolve(target)? + ".json";
        if !files::is_file(&path) {
            return Ok(None);
        }
        if files::length(&path)? > 65536 || files::is_reparse(&path)? {
            return Err(bad_entry());
        }
        let value = parse(&decode(&std::fs::read(&path)?))?;
        if value.is_null() {
            return Err(Fault::data(t("Leerer Wiederherstellungseintrag.", "Empty recovery entry.")));
        }
        let r = Reader::of(&value, "")?;
        let mut x = ShortcutRecord { phase: "Prepared".into(), ..Default::default() };
        r.text("FileName", &mut x.file_name)?;
        r.text("Source", &mut x.source)?;
        r.text("Sha256", &mut x.sha256)?;
        r.text("Phase", &mut x.phase)?;
        r.flag("MoveRequested", &mut x.move_requested)?;
        x.restored_path = r.text_opt("RestoredPath")?;
        x.desktop_x = r.int_opt("DesktopX")?;
        x.desktop_y = r.int_opt("DesktopY")?;
        x.parked_path = r.text_opt("ParkedPath")?;
        x.parked_x = r.int_opt("ParkedX")?;
        x.parked_y = r.int_opt("ParkedY")?;
        if format!("{MANAGED_PREFIX}{}", x.file_name) != target || x.sha256.len() != 64 || r.get("Source").is_some_and(|v| v.is_null()) {
            return Err(bad_entry());
        }
        Ok(Some(x))
    }
    fn write_record(&self, x: &ShortcutRecord) -> Res<()> {
        let path = self.resolve(&format!("{MANAGED_PREFIX}{}", x.file_name))? + ".json";
        let mut w = Writer::new(true);
        w.object(|w| {
            w.text("FileName", &x.file_name);
            w.text("Source", &x.source);
            w.text("Sha256", &x.sha256);
            w.text("Phase", &x.phase);
            w.flag("MoveRequested", x.move_requested);
            w.text_opt("RestoredPath", x.restored_path.as_deref());
            w.int_opt("DesktopX", x.desktop_x);
            w.int_opt("DesktopY", x.desktop_y);
            w.text_opt("ParkedPath", x.parked_path.as_deref());
            w.int_opt("ParkedX", x.parked_x);
            w.int_opt("ParkedY", x.parked_y);
        });
        let temp = format!("{path}.tmp");
        files::write(&temp, w.out.as_bytes(), false)?;
        files::rename(&temp, &path, true)
    }
    fn record_targets(&self) -> Res<Vec<String>> {
        Ok(files::list(&self.root)?.iter().filter(|f| f.to_ascii_lowercase().ends_with(".json")).map(|f| format!("{MANAGED_PREFIX}{}", stem(f))).filter(|t| is_managed(t)).collect())
    }
    pub fn find_by_source(&self, source: &str) -> Res<Option<String>> {
        for target in self.record_targets()? {
            if let Some(r) = self.record(&target)? {
                if eq_ic(&r.source, source) && matches(&self.resolve(&target)?, &r.sha256) && (!files::is_file(source) || matches(source, &r.sha256)) {
                    return Ok(Some(target));
                }
            }
        }
        Ok(None)
    }
    pub fn original_source(&self, target: &str) -> Option<String> {
        self.record(target).ok().flatten().map(|r| r.source)
    }
    pub fn confirm_export(&self, target: &str) -> Res<()> {
        if let Some(mut r) = self.record(target)? {
            r.move_requested = false;
            r.phase = "Exported".into();
            self.write_record(&r)?;
        }
        Ok(())
    }
    pub fn restore_all(&self) -> Res<Vec<String>> {
        let mut paths = vec![];
        for target in self.record_targets()? {
            paths.extend(self.restore(&target)?);
        }
        Ok(paths)
    }
    pub fn prepare(&self, source: &str, take: bool) -> Res<PreparedShortcut> {
        let ext = extension(source).to_lowercase();
        if !fully_qualified(source) || !matches!(ext.as_str(), ".lnk" | ".url") {
            return Ok(PreparedShortcut { target: source.to_string(), remove_original: false });
        }
        let take = take && self.platform.is_personal_desktop_shortcut(source);
        if let Some(existing) = self.find_by_source(source)? {
            if take {
                let mut previous = self.record(&existing)?.ok_or_else(bad_entry)?;
                previous.move_requested = true;
                previous.phase = "Prepared".into();
                if previous.desktop_x.is_none() {
                    self.remember_position(&mut previous, source);
                }
                self.write_record(&previous)?;
            }
            return Ok(PreparedShortcut { target: existing, remove_original: take });
        }
        if !files::is_file(source) {
            return Err(Fault::new(Kind::NotFound, t("Desktop-Verknüpfung wurde nicht gefunden.", "Desktop shortcut not found.")));
        }
        if files::is_reparse(source)? {
            return Err(Fault::io(t("Diese Datei ist ein Dateisystem-Link und kann nicht sicher übernommen werden. Das Original bleibt erhalten.", "This file is a file system link and cannot be adopted safely. The original stays.")));
        }
        if files::length(source)? > MAX_LINK_BYTES {
            return Err(Fault::io(t("Diese Verknüpfung überschreitet 1 MB und wird nicht übernommen.", "This shortcut exceeds 1 MB and is not adopted.")));
        }
        let name = Guid::new().n() + &ext;
        let target = format!("{MANAGED_PREFIX}{name}");
        let destination = self.resolve(&target)?;
        files::copy_new(source, &destination)?;
        let sha256 = files::hash(&destination)?;
        if files::hash(source)? != sha256 || !self.platform.validate_relocated_shortcut(source, &destination)? {
            files::discard(&destination);
            return Err(Fault::io(t("Diese Verknüpfung lässt sich nicht sicher umziehen. Das Original bleibt erhalten. Bitte die Anwendung direkt über „Installierte App“ oder ihre Programmdatei hinzufügen.", "This shortcut cannot be moved safely. The original stays. Please add the application directly via “Installed app” or its program file.")));
        }
        let mut r = ShortcutRecord { file_name: name, source: source.into(), sha256, phase: "Prepared".into(), move_requested: take, ..Default::default() };
        if take {
            self.remember_position(&mut r, source);
        }
        self.write_record(&r)?;
        Ok(PreparedShortcut { target, remove_original: take })
    }
    fn remember_position(&self, r: &mut ShortcutRecord, path: &str) {
        if let Some((x, y)) = self.platform.desktop_icon_position(path) {
            r.desktop_x = Some(x);
            r.desktop_y = Some(y);
        }
    }
    pub fn complete(&self, prepared: &PreparedShortcut) -> Res<()> {
        let Some(mut r) = self.record(&prepared.target)? else { return Ok(()) };
        if prepared.remove_original && files::is_file(&r.source) {
            if !self.platform.is_personal_desktop_shortcut(&r.source) {
                return Err(Fault::io(t("Nur eigene Desktop-Verknüpfungen können übernommen werden.", "Only your own desktop shortcuts can be adopted.")));
            }
            self.verify(&prepared.target, &r)?;
            self.platform.delete_original_if_unchanged(&r.source, &r.sha256)?;
        }
        r.phase = if prepared.remove_original { "Owned" } else { "Copied" }.into();
        self.write_record(&r)
    }
    fn verify(&self, target: &str, r: &ShortcutRecord) -> Res<()> {
        if matches(&self.resolve(target)?, &r.sha256) {
            return Ok(());
        }
        Err(Fault::io(t("Die gesicherte Verknüpfung fehlt oder wurde verändert. Das Desktop-Original bleibt erhalten.", "The saved shortcut is missing or was changed. The desktop original stays.")))
    }
    pub fn owns_desktop_original(&self, target: &str) -> bool {
        matches!(self.record(target), Ok(Some(r)) if r.move_requested)
    }
    /// Ein geparktes Exemplar, das unverändert auf dem Desktop liegt
    fn parked(&self, r: &ShortcutRecord) -> Option<String> {
        r.parked_path.clone().filter(|p| r.phase == "Parked" && self.platform.is_personal_desktop_shortcut(p) && matches(p, &r.sha256))
    }
    pub fn restore(&self, target: &str) -> Res<Option<String>> {
        let Some(mut r) = self.record(target)?.filter(|r| r.move_requested) else { return Ok(None) };
        self.verify(target, &r)?;
        if let Some(p) = r.restored_path.clone().filter(|p| self.platform.is_personal_desktop_shortcut(p) && matches(p, &r.sha256)) {
            return Ok(Some(p));
        }
        let destination = match self.parked(&r) {
            Some(p) => p,
            None => self.place_on_desktop(target, &r)?,
        };
        r.restored_path = Some(destination.clone());
        r.phase = "Restored".into();
        r.parked_path = None;
        self.write_record(&r)?;
        Ok(Some(destination))
    }
    pub fn park(&self, target: &str) -> Res<Option<ParkedShortcut>> {
        let Some(mut r) = self.record(target)?.filter(|r| r.move_requested) else { return Ok(None) };
        if let Some(path) = self.parked(&r) {
            return Ok(Some(ParkedShortcut { target: target.into(), path, spot: r.spot() }));
        }
        if r.phase != "Owned" {
            return Ok(None);
        }
        self.verify(target, &r)?;
        let path = self.place_on_desktop(target, &r)?;
        r.phase = "Parked".into();
        r.parked_path = Some(path.clone());
        r.parked_x = None;
        r.parked_y = None;
        self.write_record(&r)?;
        Ok(Some(ParkedShortcut { target: target.into(), path, spot: r.spot() }))
    }
    pub fn supersede(&self, old: &str, replacement: &str) -> Res<()> {
        let previous = self.record(old)?;
        let next = self.record(replacement)?;
        let Some(mut previous) = previous else { return Ok(()) };
        if let Some(mut next) = next.filter(|_| previous.desktop_x.is_some()) {
            next.desktop_x = previous.desktop_x;
            next.desktop_y = previous.desktop_y;
            self.write_record(&next)?;
        }
        previous.move_requested = false;
        previous.phase = "Superseded".into();
        self.write_record(&previous)
    }
    pub fn placed_by_request(&self, path: &str) -> Res<bool> {
        for target in self.record_targets()? {
            if let Ok(Some(r)) = self.record(&target) {
                if r.phase == "Restored" && r.restored_path.as_deref().is_some_and(|p| eq_ic(p, path)) || r.phase == "Copied" && eq_ic(&r.source, path) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
    pub fn confirm_placement(&self, target: &str, x: i32, y: i32) -> Res<()> {
        if let Some(mut r) = self.record(target)?.filter(|r| r.phase == "Parked") {
            r.parked_x = Some(x);
            r.parked_y = Some(y);
            self.write_record(&r)?;
        }
        Ok(())
    }
    pub fn unpark(&self, target: &str) -> Res<Option<String>> {
        let Some(mut r) = self.record(target)?.filter(|r| r.phase == "Parked") else { return Ok(None) };
        let path = r.parked_path.clone().filter(|p| self.platform.is_personal_desktop_shortcut(p) && files::is_file(p));
        let Some(path) = path else {
            r.phase = "Owned".into();
            r.parked_path = None;
            self.write_record(&r)?;
            return Ok(Some(t("Geparkte Desktop-Verknüpfung fehlt; die Bubble verwendet ihre Kopie: ", "Parked desktop shortcut missing; the bubble uses its copy: ") + file_name(&r.source)));
        };
        if !matches(&path, &r.sha256) {
            r.phase = "Copied".into();
            r.move_requested = false;
            r.parked_path = None;
            self.write_record(&r)?;
            return Ok(Some(t("Desktop-Verknüpfung wurde verändert und bleibt auf dem Desktop: ", "The desktop shortcut was changed and stays on the desktop: ") + &path));
        }
        if let Some(now) = self.platform.desktop_icon_position(&path) {
            let moved = match r.parked_x.zip(r.parked_y) {
                None => r.desktop_x.is_none(),
                Some(placed) => now != placed,
            };
            if moved {
                r.desktop_x = Some(now.0);
                r.desktop_y = Some(now.1);
            }
        }
        self.platform.delete_original_if_unchanged(&path, &r.sha256)?;
        r.phase = "Owned".into();
        r.parked_path = None;
        r.parked_x = None;
        r.parked_y = None;
        self.write_record(&r)?;
        Ok(None)
    }
    /// Legt die Kopie unter ihrem alten oder einem freien Namen auf den Desktop, ohne etwas zu überschreiben.
    fn place_on_desktop(&self, target: &str, r: &ShortcutRecord) -> Res<String> {
        let desktop = self.platform.personal_desktop();
        std::fs::create_dir_all(&desktop)?;
        let original = file_name(&r.source);
        for i in 0.. {
            let candidate = if i == 0 {
                combine(&desktop, original)
            } else {
                let short: String = stem(original).chars().take(200).collect();
                combine(&desktop, &format!("{short} (Bubble {i}){}", extension(original)))
            };
            if matches(&candidate, &r.sha256) {
                return Ok(candidate);
            }
            if std::path::Path::new(&candidate).exists() {
                continue;
            }
            let temp = combine(&desktop, &format!(".DesktopBubbles-restore-{}.tmp", Guid::new().n()));
            let placed = (|| {
                files::copy_new(&self.resolve(target)?, &temp)?;
                if files::hash(&temp)? != r.sha256 {
                    return Err(Fault::io(t("Wiederherstellung konnte nicht geprüft werden.", "Recovery could not be verified.")));
                }
                match files::rename(&temp, &candidate, false) {
                    Ok(()) => Ok(true),
                    Err(_) if std::path::Path::new(&candidate).exists() => Ok(false),
                    Err(e) => Err(e),
                }
            })();
            files::discard(&temp);
            if placed? {
                return Ok(candidate);
            }
        }
        unreachable!()
    }
    pub fn recover(&self, referenced: &[String]) -> Vec<String> {
        let mut notices = vec![];
        for target in referenced.iter().filter(|t| is_managed(t)) {
            let one = (|| -> Res<Option<String>> {
                let Some(mut r) = self.record(target)? else { return Ok(Some(t("Wiederherstellungsdaten fehlen: ", "Recovery data missing: ") + target)) };
                self.verify(target, &r)?;
                if r.phase != "Prepared" {
                    return Ok(None);
                }
                r.phase = if files::is_file(&r.source) { "Copied" } else { "Owned" }.into();
                self.write_record(&r)?;
                Ok(Some(t("Unterbrochene Übernahme wiederhergestellt. Vorhandene Desktop-Originale wurden beibehalten.", "Interrupted takeover restored. Existing desktop originals were kept.")))
            })();
            match one {
                Ok(n) => notices.extend(n),
                Err(e) => notices.push(format!("{}{target} · {e}", t("Gespeicherte Verknüpfung prüfen: ", "Check saved shortcut: "))),
            }
        }
        notices
    }
    pub fn export_payload(&self, target: &str) -> Res<Vec<u8>> {
        let r = self.record(target)?.ok_or_else(|| Fault::io(t("Verknüpfung fehlt.", "Shortcut missing.")))?;
        self.verify(target, &r)?;
        Ok(std::fs::read(self.resolve(target)?)?)
    }
    pub fn import_payload(&self, target: &str, bytes: &[u8]) -> Res<()> {
        let name = managed_file(target).filter(|_| bytes.len() as u64 <= MAX_LINK_BYTES).ok_or_else(|| Fault::data(t("Ungültige Verknüpfung im Archiv.", "Invalid shortcut in the archive.")))?;
        let path = self.resolve(target)?;
        let sha256 = files::sha256(bytes);
        if files::is_file(&path) {
            if files::hash(&path)? != sha256 {
                return Err(Fault::io(t("Konflikt mit einer vorhandenen gespeicherten Verknüpfung.", "Conflict with an existing saved shortcut.")));
            }
            if self.record(target)?.is_some() {
                return Ok(());
            }
        } else {
            files::write(&path, bytes, true)?;
        }
        self.write_record(&ShortcutRecord { file_name: name.into(), sha256, phase: "Imported".into(), ..Default::default() })
    }
}
pub use store::clean_name;
