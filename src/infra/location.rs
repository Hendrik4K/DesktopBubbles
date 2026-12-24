//! Wahl des Datenordners; geschützte Ordner werden einmalig ins Benutzerprofil kopiert.
use super::json::{Reader, Writer, decode, parse};
use super::{files, store};
use crate::core::loc::t;
use crate::core::model::Guid;
use crate::core::text::{combine, directory, ends_ic, eq_ic, file_name, full_path, starts_ic, trim_separator, upper};
use crate::core::{Fault, Res};
use std::fs::OpenOptions;
use std::io::Write;
use std::os::windows::fs::OpenOptionsExt;

const MARKER: &str = ".storage-origin.json";

#[derive(Clone, Debug, PartialEq)]
pub struct DataLocation {
    pub requested: String,
    pub path: String,
    pub redirected: bool,
}

pub fn is_writable(folder: &str) -> bool {
    let probe = || -> Res<()> {
        std::fs::create_dir_all(folder)?;
        const DELETE_ON_CLOSE: u32 = 0x0400_0000;
        let mut p = OpenOptions::new()
            .access_mode(0xC001_0000) // GENERIC_READ | GENERIC_WRITE | DELETE
            .write(true)
            .create_new(true)
            .share_mode(0)
            .custom_flags(DELETE_ON_CLOSE)
            .open(combine(folder, &format!(".write-probe-{}", Guid::new().n())))?;
        p.write_all(&[0])?;
        p.sync_all()?;
        drop(p);
        for name in ["groups.json", "groups.json.bak"] {
            let path = combine(folder, name);
            if files::is_file(&path) {
                OpenOptions::new().read(true).write(true).share_mode(1).open(path)?;
            }
        }
        Ok(())
    };
    probe().is_ok()
}

impl DataLocation {
    pub fn select(requested: &str, user_root: &str, can_write: &dyn Fn(&str) -> bool) -> Res<Self> {
        let requested = trim_separator(&full_path(requested));
        let key = &files::sha256(upper(&requested).as_bytes())[..32];
        let parent = combine(&full_path(user_root), "profiles");
        let fallback = combine(&parent, key);
        // Einmal umgeleitet bleiben die neueren Benutzerdaten maßgeblich.
        if files::is_dir(&fallback) {
            verify_origin(&fallback, &requested)?;
            if !can_write(&fallback) {
                return Err(Fault::io(t("Der Benutzerdatenordner ist nicht beschreibbar: ", "The user data folder is not writable: ") + &fallback));
            }
            return Ok(Self { requested, path: fallback, redirected: true });
        }
        if can_write(&requested) {
            return Ok(Self { path: requested.clone(), requested, redirected: false });
        }
        if !can_write(&parent) {
            return Err(Fault::io(t("Kein beschreibbarer Datenspeicher verfügbar. Bitte einen eigenen Datenordner mit Schreibrechten wählen.", "No writable data storage available. Please choose your own data folder with write access.")));
        }
        Ok(Self { requested, path: fallback, redirected: true })
    }

    /// Erst nach dem Sperren des Datenordners aufrufen. Die geschützte Quelle bleibt unverändert.
    pub fn prepare(&self) -> Res<()> {
        if !self.redirected {
            return Ok(std::fs::create_dir_all(&self.path)?);
        }
        if files::is_dir(&self.path) {
            return verify_origin(&self.path, &self.requested);
        }
        let parent = directory(&self.path).unwrap_or_default().to_string();
        std::fs::create_dir_all(&parent)?;
        let staging = combine(&parent, &format!(".migration-{}", Guid::new().n()));
        std::fs::create_dir_all(&staging)?;
        let result = self.migrate(&staging);
        // Nur die eigene Zwischenablage, deren Name hier gerade erzeugt wurde.
        if files::is_dir(&staging) {
            let _ = std::fs::remove_dir_all(&staging);
        }
        result
    }
    fn migrate(&self, staging: &str) -> Res<()> {
        let mut sources = self.source_files()?;
        sources.sort();
        let mut hashes = vec![];
        for source in &sources {
            let relative = source[self.requested.len()..].trim_start_matches('\\');
            let destination = combine(staging, relative);
            std::fs::create_dir_all(directory(&destination).unwrap_or(staging))?;
            let before = files::hash(source)?;
            files::copy_new(source, &destination)?;
            if files::hash(&destination)? != before {
                return Err(Fault::io(t("Datenkopie konnte nicht geprüft werden.", "The data copy could not be verified.")));
            }
            hashes.push(before);
        }
        let mut now = self.source_files()?;
        now.sort();
        let mut same = now == sources;
        for (s, h) in sources.iter().zip(&hashes) {
            same = same && files::hash(s)? == *h;
        }
        if !same {
            return Err(Fault::io(t("Die bisherigen Daten wurden während der Übernahme geändert. Bitte die alte App beenden und erneut starten.", "The previous data changed during the takeover. Please quit the old app and start again.")));
        }
        let state = combine(staging, "groups.json");
        if files::is_file(&state) {
            if let Err(e) = store::read(&state) {
                let backup = format!("{state}.bak");
                if !files::is_file(&backup) {
                    return Err(e);
                }
                store::read(&backup)?;
            }
        }
        let mut w = Writer::new(false);
        w.object(|w| w.text("SourceDirectory", &self.requested));
        std::fs::write(combine(staging, MARKER), w.out)?;
        // Windows hält frisch geprüfte Dateien kurz fest; nur das Umbenennen wird wiederholt.
        let mut attempt = 0;
        loop {
            match std::fs::rename(staging, &self.path) {
                Ok(()) => return Ok(()),
                Err(e) if attempt >= 4 => return Err(e.into()),
                Err(_) => std::thread::sleep(std::time::Duration::from_millis((attempt + 1) * 100)),
            }
            attempt += 1;
        }
    }
    fn source_files(&self) -> Res<Vec<String>> {
        let mut out = vec![];
        if !files::is_dir(&self.requested) {
            return Ok(out);
        }
        reject_reparse(&self.requested)?;
        for file in files::list(&self.requested)?.into_iter().filter(|f| !files::is_dir(f)) {
            let name = file_name(&file);
            if starts_ic(name, "groups.json") && !ends_ic(name, ".tmp") || starts_ic(name, "before-import-") && ends_ic(name, ".json") || ends_ic(name, ".bubbles") {
                reject_reparse(&file)?;
                out.push(file);
            }
        }
        let shortcuts = combine(&self.requested, "shortcuts");
        if files::is_dir(&shortcuts) {
            tree(&shortcuts, &mut out)?;
        }
        Ok(out)
    }
}
fn tree(folder: &str, out: &mut Vec<String>) -> Res<()> {
    reject_reparse(folder)?;
    for path in files::list(folder)? {
        reject_reparse(&path)?;
        if files::is_dir(&path) {
            tree(&path, out)?;
        } else if !ends_ic(&path, ".tmp") {
            out.push(path);
        }
    }
    Ok(())
}
fn reject_reparse(path: &str) -> Res<()> {
    if files::is_reparse(path)? {
        return Err(Fault::io(t("Der Datenspeicher enthält einen Dateisystem-Link und kann nicht automatisch kopiert werden.", "The data storage contains a file system link and cannot be copied automatically.")));
    }
    Ok(())
}
fn verify_origin(folder: &str, requested: &str) -> Res<()> {
    let value = parse(&decode(&std::fs::read(combine(folder, MARKER))?))?;
    let source = if value.is_null() { None } else { Reader::of(&value, "")?.text_opt("SourceDirectory")? };
    if source.is_some_and(|s| eq_ic(&s, requested)) {
        return Ok(());
    }
    Err(Fault::io(t("Vorhandene Benutzerdaten gehören zu einem anderen Speicherort; sie werden nicht überschrieben.", "Existing user data belongs to another location; it is not overwritten.")))
}
