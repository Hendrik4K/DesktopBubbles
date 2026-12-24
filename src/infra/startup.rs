//! Autostart-Eintrag: genau diese Ausgabe mit genau ihrem Datenordner.
use crate::core::loc::t;
use crate::core::text::{eq_ic, full_path, fully_qualified, trim_separator, wide};
use crate::core::{Fault, Res};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ, RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegGetValueW, RegSetValueExW};
use windows::core::PCWSTR;

const OPTIONS: &str = " --background --data-dir ";
const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const NAME: &str = "DesktopBubbles";

pub fn command(executable: &str, portable: bool, data: &str) -> Res<String> {
    Ok(format!("{}{OPTIONS}{}{}", quote(executable)?, quote(data)?, if portable { " --portable" } else { "" }))
}
pub fn matches(command: Option<&str>, executable: &str, portable: bool, data: &str) -> Res<bool> {
    let Some(candidate) = command.map(str::trim) else { return Ok(false) };
    let (program, data) = (quote(executable)?, quote(data)?);
    let suffix = if portable { " --portable" } else { "" };
    if candidate.len() != program.len() + OPTIONS.len() + data.len() + suffix.len() {
        return Ok(false);
    }
    let (a, b) = (program.len(), program.len() + OPTIONS.len());
    let c = b + data.len();
    let part = |from: usize, to: usize| candidate.get(from..to).unwrap_or("");
    Ok(eq_ic(part(0, a), &program) && part(a, b) == OPTIONS && eq_ic(part(b, c), &data) && part(c, candidate.len()) == suffix)
}
fn quote(value: &str) -> Res<String> {
    if !fully_qualified(value) || value.chars().any(|c| c == '"' || c.is_control()) {
        return Err(Fault::argument(t("Der Autostart benötigt einen vollständigen gültigen Pfad.", "Starting with Windows needs a complete valid path.")));
    }
    let path = trim_separator(&full_path(value));
    let trailing = path.len() - path.trim_end_matches('\\').len();
    Ok(format!("\"{path}{}\"", "\\".repeat(trailing)))
}
pub fn registered() -> Option<String> {
    let mut buffer = vec![0u16; 40000];
    let mut size = (buffer.len() * 2) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, PCWSTR(wide(RUN).as_ptr()), PCWSTR(wide(NAME).as_ptr()), RRF_RT_REG_SZ, None, Some(buffer.as_mut_ptr().cast()), Some(&mut size)) };
    (r == ERROR_SUCCESS).then(|| crate::core::text::from_wide(&buffer[..size as usize / 2]))
}
/// Schreibt oder entfernt den Eintrag. Nur auf ausdrücklichen Klick des Benutzers.
pub fn set(enabled: bool, executable: &str, portable: bool, data: &str) -> Res<()> {
    let value = if enabled { Some(command(executable, portable, data)?) } else { None };
    unsafe {
        let mut key = HKEY::default();
        RegCreateKeyExW(HKEY_CURRENT_USER, PCWSTR(wide(RUN).as_ptr()), None, None, Default::default(), KEY_READ | KEY_SET_VALUE, None, &mut key, None).ok()?;
        let result = match value {
            Some(v) => {
                let w = wide(&v);
                RegSetValueExW(key, PCWSTR(wide(NAME).as_ptr()), None, REG_SZ, Some(std::slice::from_raw_parts(w.as_ptr().cast(), w.len() * 2))).ok()
            }
            None => {
                let r = RegDeleteValueW(key, PCWSTR(wide(NAME).as_ptr()));
                if r.0 == 2 { Ok(()) } else { r.ok() }
            }
        };
        let _ = RegCloseKey(key);
        result.map_err(Fault::from)
    }
}
