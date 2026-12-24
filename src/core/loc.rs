//! Deutsch oder Englisch; beide Fassungen stehen dort, wo sie gebraucht werden.
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Globalization::GetUserDefaultUILanguage;

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}
pub fn t(german: &str, english_text: &str) -> String {
    if english() { english_text.to_string() } else { german.to_string() }
}
pub fn use_language(language: Option<&str>) {
    let english = match language {
        Some("en") => true,
        Some("de") => false,
        _ => unsafe { GetUserDefaultUILanguage() & 0x3FF != 0x07 },
    };
    ENGLISH.store(english, Ordering::Relaxed);
}
