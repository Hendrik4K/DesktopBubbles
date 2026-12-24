//! Textvergleiche und Pfadregeln, wie sie .NET unter Windows anwendet.
use windows::Win32::Globalization::{CSTR_EQUAL, CompareStringOrdinal, LCMAP_UPPERCASE, LCMapStringEx};
use windows::Win32::Storage::FileSystem::GetFullPathNameW;
use windows::core::PCWSTR;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
pub fn from_wide(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}
/// Text als wörtliche PowerShell-Zeichenkette. PowerShell beendet sie auch bei den typografischen
/// Zeichen U+2018 bis U+201B, deshalb werden alle fünf verdoppelt.
pub fn powershell_literal(s: &str) -> String {
    let mut out = String::from("'");
    for c in s.chars() {
        if matches!(c, '\'' | '\u{2018}'..='\u{201B}') {
            out.push(c);
        }
        out.push(c);
    }
    out + "'"
}
/// StringComparison.OrdinalIgnoreCase
pub fn eq_ic(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    if a.is_ascii() && b.is_ascii() {
        return a.eq_ignore_ascii_case(b);
    }
    let (a, b): (Vec<u16>, Vec<u16>) = (a.encode_utf16().collect(), b.encode_utf16().collect());
    unsafe { CompareStringOrdinal(&a, &b, true) == CSTR_EQUAL }
}
/// ToUpperInvariant: einfache Zuordnung, die Länge bleibt gleich.
pub fn upper(s: &str) -> String {
    if s.is_ascii() {
        return s.to_ascii_uppercase();
    }
    let input: Vec<u16> = s.encode_utf16().collect();
    let mut out = vec![0u16; input.len() + 8];
    let n = unsafe { LCMapStringEx(PCWSTR(wide("").as_ptr()), LCMAP_UPPERCASE, &input, Some(&mut out), None, None, windows::Win32::Foundation::LPARAM(0)) };
    if n <= 0 { s.to_uppercase() } else { String::from_utf16_lossy(&out[..n as usize]) }
}
pub fn starts_ic(s: &str, prefix: &str) -> bool {
    s.get(..prefix.len()).is_some_and(|p| p.eq_ignore_ascii_case(prefix))
}
pub fn ends_ic(s: &str, suffix: &str) -> bool {
    s.len() >= suffix.len() && s.get(s.len() - suffix.len()..).is_some_and(|p| p.eq_ignore_ascii_case(suffix))
}
fn sep(b: u8) -> bool {
    b == b'\\' || b == b'/'
}
/// Path.IsPathFullyQualified
pub fn fully_qualified(p: &str) -> bool {
    let b = p.as_bytes();
    if b.len() < 2 {
        return false;
    }
    if sep(b[0]) {
        return b[1] == b'?' || sep(b[1]);
    }
    b.len() >= 3 && b[1] == b':' && sep(b[2]) && b[0].is_ascii_alphabetic()
}
/// Path.GetFullPath
pub fn full_path(p: &str) -> String {
    let w = wide(p);
    let mut buffer = vec![0u16; 1024];
    loop {
        let n = unsafe { GetFullPathNameW(PCWSTR(w.as_ptr()), Some(&mut buffer), None) } as usize;
        if n == 0 {
            return p.to_string();
        }
        if n < buffer.len() {
            return String::from_utf16_lossy(&buffer[..n]);
        }
        buffer.resize(n + 1, 0);
    }
}
/// Path.TrimEndingDirectorySeparator: Wurzeln behalten ihren Strich.
pub fn trim_separator(p: &str) -> String {
    let root = p.len() <= 3 && p.as_bytes().get(1) == Some(&b':');
    if !root && p.len() > 1 && p.ends_with(['\\', '/']) { p[..p.len() - 1].to_string() } else { p.to_string() }
}
pub fn file_name(p: &str) -> &str {
    p.rsplit(['\\', '/', ':']).next().unwrap_or("")
}
/// Path.GetExtension mit Punkt, leer ohne Endung
pub fn extension(p: &str) -> &str {
    let name = file_name(p);
    match name.rfind('.') {
        Some(i) if i + 1 < name.len() => &name[i..],
        _ => "",
    }
}
pub fn stem(p: &str) -> &str {
    let name = file_name(p);
    name.rfind('.').map_or(name, |i| &name[..i])
}
/// Path.GetDirectoryName
pub fn directory(p: &str) -> Option<&str> {
    let i = p.rfind(['\\', '/'])?;
    if i == 2 && p.as_bytes()[1] == b':' {
        return if p.len() > 3 { Some(&p[..3]) } else { None };
    }
    Some(p[..i].trim_end_matches(['\\', '/']))
}
pub fn combine(a: &str, b: &str) -> String {
    if a.is_empty() || fully_qualified(b) {
        return b.to_string();
    }
    if a.ends_with(['\\', '/']) { format!("{a}{b}") } else { format!("{a}\\{b}") }
}
