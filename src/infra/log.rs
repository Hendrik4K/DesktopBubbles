//! DesktopBubbles.log im Datenordner, ab 1 MB nach .old verschoben.
use super::files;
use crate::core::text::combine;
use std::io::Write;
use std::sync::Mutex;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};

static FOLDER: Mutex<String> = Mutex::new(String::new());

pub fn set_folder(path: &str) {
    *FOLDER.lock().unwrap() = path.to_string();
}
/// Ortszeit im Format "O" samt Abstand zur Weltzeit
pub fn now() -> String {
    let s = unsafe { GetLocalTime() };
    let mut zone = TIME_ZONE_INFORMATION::default();
    let kind = unsafe { GetTimeZoneInformation(&mut zone) };
    let bias = -(zone.Bias + if kind == 2 { zone.DaylightBias } else { zone.StandardBias });
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}0000{}{:02}:{:02}",
        s.wYear, s.wMonth, s.wDay, s.wHour, s.wMinute, s.wSecond, s.wMilliseconds, if bias < 0 { '-' } else { '+' }, bias.abs() / 60, bias.abs() % 60
    )
}
pub fn write(message: &str) {
    let folder = FOLDER.lock().unwrap().clone();
    if folder.is_empty() {
        return;
    }
    let path = combine(&folder, "DesktopBubbles.log");
    if files::length(&path).is_ok_and(|l| l > 1024 * 1024) {
        let _ = files::rename(&path, &format!("{path}.old"), true);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(path) {
        let _ = f.write_all(format!("{} {message}\r\n", now()).as_bytes());
    }
}
