//! .bubbles-Sicherung: begrenzter ZIP-Leser, der nie Pfade aus dem Archiv entpackt.
use super::json::{Writer, decode, parse, write_state};
use super::vault::{MAX_LINK_BYTES, ShortcutVault};
use super::{files, store};
use crate::core::loc::t;
use crate::core::model::BubbleState;
use crate::core::targets::{MANAGED_PREFIX, is_managed, managed_file};
use crate::core::{Fault, Kind, Res};
use std::collections::HashSet;
use std::io::{Read, Seek, SeekFrom, Write};
use zip::write::SimpleFileOptions;

const MAX_ARCHIVE: u64 = 128 * 1024 * 1024;
const MAX_ENTRY: u64 = 8 * 1024 * 1024;

fn targets_of(state: &BubbleState) -> Vec<String> {
    let mut seen = HashSet::new();
    state.entries().map(|e| &e.target).filter(|t| is_managed(t) && seen.insert(t.as_str())).cloned().collect()
}
fn archive_error(e: zip::result::ZipError) -> Fault {
    match e {
        zip::result::ZipError::Io(e) => e.into(),
        e => Fault::data(e.to_string()),
    }
}
fn too_big() -> Fault {
    Fault::io(t("Die Sicherung überschreitet 128 MB.", "The backup exceeds 128 MB."))
}

pub fn export(path: &str, state: &mut BubbleState, vault: &ShortcutVault) -> Res<()> {
    store::validate(state)?;
    let manifest = write_state(state);
    if manifest.len() as u64 > MAX_ENTRY {
        return Err(Fault::io(t("Die Konfiguration überschreitet 8 MB.", "The configuration exceeds 8 MB.")));
    }
    let temp = format!("{path}.tmp");
    let result = (|| {
        let file = files::create(&temp, false)?;
        let mut zip = zip::ZipWriter::new(file);
        let now = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        let time = zip::DateTime::from_date_and_time(now.wYear, now.wMonth as u8, now.wDay as u8, now.wHour as u8, now.wMinute as u8, now.wSecond as u8).unwrap_or_default();
        let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).last_modified_time(time);
        let put = |zip: &mut zip::ZipWriter<std::fs::File>, name: &str, bytes: &[u8]| -> Res<()> {
            zip.start_file(name, options).map_err(archive_error)?;
            Ok(zip.write_all(bytes)?)
        };
        put(&mut zip, "groups.json", manifest.as_bytes())?;
        let mut total = manifest.len() as u64;
        let mut hashes = vec![];
        for target in targets_of(state) {
            let name = managed_file(&target).unwrap_or_default().to_string();
            let bytes = vault.export_payload(&target)?;
            total += bytes.len() as u64;
            if total > MAX_ARCHIVE {
                return Err(too_big());
            }
            put(&mut zip, &format!("shortcuts/{name}"), &bytes)?;
            hashes.push((name, files::sha256(&bytes)));
        }
        let mut w = Writer::new(false);
        w.object(|w| hashes.iter().for_each(|(n, h)| w.text(n, h)));
        if total + w.out.len() as u64 > MAX_ARCHIVE {
            return Err(too_big());
        }
        put(&mut zip, "sha256.json", w.out.as_bytes())?;
        let file = zip.finish().map_err(archive_error)?;
        if file.metadata()?.len() > MAX_ARCHIVE {
            return Err(too_big());
        }
        file.sync_all()?;
        drop(file);
        files::rename(&temp, path, true)
    })();
    files::discard(&temp);
    result
}

pub struct ImportData {
    pub state: BubbleState,
    pub payloads: Vec<(String, Vec<u8>)>,
}
/// Zahl der Einträge laut Archivende; das Zip-Modul fasst doppelte Namen sonst still zusammen.
fn declared_entries(file: &mut std::fs::File) -> Res<Option<u16>> {
    let length = file.metadata()?.len();
    let tail = length.min(65557);
    file.seek(SeekFrom::Start(length - tail))?;
    let mut buffer = vec![0; tail as usize];
    file.read_exact(&mut buffer)?;
    file.rewind()?;
    Ok(buffer.windows(12).rposition(|w| w[..4] == *b"PK\x05\x06").map(|i| u16::from_le_bytes([buffer[i + 10], buffer[i + 11]])))
}
pub fn read(path: &str) -> Res<ImportData> {
    if files::length(path)? > MAX_ARCHIVE {
        return Err(Fault::data(t("Das Archiv überschreitet 128 MB.", "The archive exceeds 128 MB.")));
    }
    let invalid = || Fault::data(t("Ungültiger oder zu großer Archiveintrag.", "Invalid or oversized archive entry."));
    let mut file = std::fs::File::open(path)?;
    let declared = declared_entries(&mut file)?;
    let mut zip = zip::ZipArchive::new(file).map_err(archive_error)?;
    if zip.len() > 30002 {
        return Err(Fault::data(t("Zu viele Archiveinträge.", "Too many archive entries.")));
    }
    if declared.is_some_and(|n| n as usize != zip.len()) {
        return Err(invalid());
    }
    let (mut total, mut names) = (0u64, HashSet::new());
    for i in 0..zip.len() {
        let entry = zip.by_index_raw(i).map_err(archive_error)?;
        let name = entry.name().map_err(archive_error)?.into_owned();
        total = total.saturating_add(entry.size());
        let allowed = matches!(name.as_str(), "groups.json" | "sha256.json") || name.strip_prefix("shortcuts/").is_some_and(|n| is_managed(&format!("{MANAGED_PREFIX}{n}")));
        if !allowed || !names.insert(name.to_ascii_lowercase()) || entry.size() > MAX_ENTRY || total > MAX_ARCHIVE {
            return Err(invalid());
        }
    }
    let mut actual = 0u64;
    let mut bytes = |name: &str, limit: u64| -> Res<Vec<u8>> {
        let large = || Fault::data(t("Archiveintrag zu groß.", "Archive entry too large."));
        let entry = match zip.by_name(name) {
            Ok(e) => e,
            Err(zip::result::ZipError::FileNotFound) => return Err(Fault::data(t("Archiveintrag fehlt: ", "Archive entry missing: ") + name)),
            Err(e) => return Err(archive_error(e)),
        };
        if entry.size() > limit {
            return Err(large());
        }
        let mut out = vec![];
        entry.take(limit + 1).read_to_end(&mut out).map_err(|e| Fault::data(e.to_string()))?;
        actual += out.len() as u64;
        if out.len() as u64 > limit || actual > MAX_ARCHIVE {
            return Err(large());
        }
        Ok(out)
    };
    let state = store::parse(&decode(&bytes("groups.json", MAX_ENTRY)?), &t("Konfiguration fehlt.", "Configuration missing."))?;
    let hashes = parse(&decode(&bytes("sha256.json", 4 * 1024 * 1024)?))?;
    if hashes.is_null() {
        return Err(Fault::data(t("Prüfsummen fehlen.", "Checksums missing.")));
    }
    let hashes = hashes.as_object().ok_or_else(|| Fault::new(Kind::Json, "sha256.json"))?;
    let mut payloads = vec![];
    for target in targets_of(&state) {
        let name = managed_file(&target).unwrap_or_default().to_string();
        let content = bytes(&format!("shortcuts/{name}"), MAX_LINK_BYTES)?;
        if hashes.get(&name).and_then(|h| h.as_str()) != Some(files::sha256(&content).as_str()) {
            return Err(Fault::data(t("Prüfsumme stimmt nicht: ", "Checksum does not match: ") + &name));
        }
        payloads.push((target, content));
    }
    Ok(ImportData { state, payloads })
}
