//! Ziele der Einträge: Pfade, Webadressen, Store-Apps und verwaltete Verknüpfungen.
use super::fault::{Fault, Res};
use super::loc::t;
use super::model::{AppEntry, BubbleGroup, Guid};
use super::text::{eq_ic, fully_qualified, starts_ic, stem};

pub const APPS_PREFIX: &str = "shell:AppsFolder\\";
pub const MANAGED_PREFIX: &str = "bubble-link:";

/// Nur undurchsichtige Kennungen, nie vom Benutzer bestimmte relative Pfade.
pub fn managed_file(target: &str) -> Option<&str> {
    let name = target.strip_prefix(MANAGED_PREFIX)?;
    (name.len() == 36 && name.is_ascii() && Guid::parse_n(&name[..32]).is_some() && (name.ends_with(".lnk") || name.ends_with(".url"))).then_some(name)
}
pub fn is_managed(target: &str) -> bool {
    managed_file(target).is_some()
}
pub fn is_store(target: &str) -> bool {
    starts_ic(target, APPS_PREFIX) && target.len() > APPS_PREFIX.len() && !target.contains(['"', '\n'])
}
/// Rechnername einer vollständigen http- oder https-Adresse, sonst nichts.
pub fn web_host(target: &str) -> Option<String> {
    let s = target.trim();
    let rest = if starts_ic(s, "https://") {
        &s[8..]
    } else if starts_ic(s, "http://") {
        &s[7..]
    } else {
        return None;
    };
    let authority = rest.split(['/', '?', '#', '\\']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    let (name, port) = if host.starts_with('[') {
        let end = host.find(']')?;
        let inner = &host[1..end];
        inner.split('%').next()?.parse::<std::net::Ipv6Addr>().ok()?;
        (&host[..=end], host[end + 1..].strip_prefix(':'))
    } else {
        match host.split_once(':') {
            Some((n, p)) => (n, Some(p)),
            None => (host, None),
        }
    };
    if port.is_some_and(|p| !p.is_empty() && p.parse::<u16>().is_err()) {
        return None;
    }
    let bad = |c: char| c.is_whitespace() || c.is_control() || "<>\"{}|^`%!$&'()*+,;=".contains(c);
    if name.is_empty() || (!name.starts_with('[') && (name.contains(bad) || name.starts_with('.') || name.contains(".."))) {
        return None;
    }
    Some(name.to_lowercase())
}
pub fn is_web(target: &str) -> bool {
    web_host(target).is_some()
}
pub fn is_allowed(target: &str) -> bool {
    !target.trim().is_empty() && target.encode_utf16().count() <= 32767 && !target.chars().any(char::is_control) && (is_managed(target) || is_store(target) || is_web(target) || fully_qualified(target))
}
pub fn exists(target: &str) -> bool {
    is_store(target) || is_web(target) || std::path::Path::new(target).exists()
}
pub fn needs_friendly_name(entry: &AppEntry) -> bool {
    entry.name.trim().is_empty() || (entry.name == "Unbenannt" && (is_managed(&entry.target) || stem(&entry.target).trim().is_empty()))
}
pub fn create(target: &str, name: Option<&str>) -> Res<AppEntry> {
    let target = target.trim().trim_matches('"').to_string();
    if !is_allowed(&target) {
        return Err(Fault::argument(t("Bitte eine Datei, einen Ordner, eine https-Adresse oder eine Store-App wählen.", "Please choose a file, a folder, an https address or a Store app.")));
    }
    let name = match name.map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) => n.to_string(),
        None => web_host(&target).unwrap_or_else(|| stem(target.trim_end_matches('\\')).to_string()),
    };
    Ok(AppEntry { target, name, ..Default::default() })
}
pub fn add(group: &mut BubbleGroup, entry: AppEntry) -> Res<bool> {
    if group.items.len() >= 300 {
        return Err(Fault::operation(t("Eine Gruppe kann höchstens 300 Einträge enthalten.", "A group can hold at most 300 entries.")));
    }
    if group.items.iter().any(|e| eq_ic(&e.target, &entry.target)) {
        return Ok(false);
    }
    group.items.push(entry);
    Ok(true)
}
pub fn move_to(group: &mut BubbleGroup, id: Guid, destination: usize) {
    let Some(source) = group.index_of(id) else { return };
    if group.items.len() < 2 {
        return;
    }
    let entry = group.items.remove(source);
    let at = destination.min(group.items.len());
    group.items.insert(at, entry);
}
