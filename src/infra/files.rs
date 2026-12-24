//! Dateigriffe mit denselben Zusagen wie im Original: neu anlegen, auf die Platte schreiben, nie still überschreiben.
use crate::core::text::wide;
use crate::core::{Fault, Res};
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;
use windows::Win32::Storage::FileSystem::{MOVEFILE_COPY_ALLOWED, MOVEFILE_REPLACE_EXISTING, MoveFileExW, REPLACEFILE_IGNORE_MERGE_ERRORS, ReplaceFileW};
use windows::core::PCWSTR;

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}
pub fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}
pub fn hash(path: &str) -> Res<String> {
    let mut file = File::open(path)?;
    let mut sha = Sha256::new();
    let mut buffer = [0u8; 16384];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            return Ok(hex(&sha.finalize()));
        }
        sha.update(&buffer[..n]);
    }
}
pub fn is_file(path: &str) -> bool {
    Path::new(path).is_file()
}
pub fn is_dir(path: &str) -> bool {
    Path::new(path).is_dir()
}
pub fn length(path: &str) -> Res<u64> {
    Ok(std::fs::metadata(path)?.len())
}
pub fn is_reparse(path: &str) -> Res<bool> {
    Ok(std::fs::symlink_metadata(path)?.file_attributes() & 0x400 != 0)
}
/// FileShare.None beim Schreiben
pub fn create(path: &str, new_only: bool) -> Res<File> {
    let mut o = OpenOptions::new();
    o.write(true).share_mode(0);
    if new_only { o.create_new(true) } else { o.create(true).truncate(true) };
    Ok(o.open(path)?)
}
pub fn write(path: &str, bytes: &[u8], new_only: bool) -> Res<()> {
    let mut f = create(path, new_only)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    Ok(())
}
pub fn copy_new(source: &str, destination: &str) -> Res<()> {
    let mut input = OpenOptions::new().read(true).share_mode(1).open(source)?;
    let mut output = create(destination, true)?;
    std::io::copy(&mut input, &mut output)?;
    output.sync_all()?;
    Ok(())
}
/// Lange Pfade wie .NET mit \\?\ an Windows geben
pub fn long(path: &str) -> Vec<u16> {
    if path.len() < 248 || path.starts_with("\\\\?\\") {
        wide(path)
    } else if let Some(share) = path.strip_prefix("\\\\") {
        wide(&format!("\\\\?\\UNC\\{share}"))
    } else {
        wide(&format!("\\\\?\\{path}"))
    }
}
pub fn rename(from: &str, to: &str, overwrite: bool) -> Res<()> {
    let flags = if overwrite { MOVEFILE_COPY_ALLOWED | MOVEFILE_REPLACE_EXISTING } else { MOVEFILE_COPY_ALLOWED };
    unsafe { MoveFileExW(PCWSTR(long(from).as_ptr()), PCWSTR(long(to).as_ptr()), flags) }.map_err(Fault::from)
}
pub fn replace(temp: &str, path: &str, backup: Option<&str>) -> Res<()> {
    let backup = backup.map(long);
    let backup = backup.as_ref().map_or(PCWSTR::null(), |b| PCWSTR(b.as_ptr()));
    unsafe { ReplaceFileW(PCWSTR(long(path).as_ptr()), PCWSTR(long(temp).as_ptr()), backup, REPLACEFILE_IGNORE_MERGE_ERRORS, None, None) }.map_err(Fault::from)
}
/// Löscht nur eigene, gerade angelegte Zwischendateien.
pub fn discard(path: &str) {
    if is_file(path) {
        let _ = std::fs::remove_file(path);
    }
}
pub fn list(folder: &str) -> Res<Vec<String>> {
    let mut out = vec![];
    for e in std::fs::read_dir(folder)? {
        out.push(e?.path().to_string_lossy().into_owned());
    }
    Ok(out)
}
