//! groups.json: laden, prüfen, umstellen, sicher speichern.
use super::{files, json};
use crate::core::color::ColorValue;
use crate::core::geometry::radius;
use crate::core::loc::t;
use crate::core::model::{BubbleGroup, BubbleState, Guid, Part, SIZES, Style, TILES, USUAL_SIZE, USUAL_TILE};
use crate::core::text::{directory, full_path};
use crate::core::{Fault, Res, pages, targets};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;

pub const MAX_BYTES: u64 = 8 * 1024 * 1024;

pub struct StateStore {
    pub path: String,
    pub recovery_notice: RefCell<Option<String>>,
    preserve_backup: Cell<bool>,
}
/// Ortszeit als yyyyMMdd-HHmmss-ffff (vier Nachkommastellen) oder mit eigener Stellenzahl
pub fn stamp(digits: usize) -> String {
    let s = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    let fraction = format!("{:03}{:06}", s.wMilliseconds, nanos % 1_000_000);
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}-{}", s.wYear, s.wMonth, s.wDay, s.wHour, s.wMinute, s.wSecond, &fraction[..digits])
}

impl StateStore {
    pub fn new(path: &str) -> Self {
        Self { path: full_path(path), recovery_notice: RefCell::new(None), preserve_backup: Cell::new(false) }
    }
    fn backup(&self) -> String {
        format!("{}.bak", self.path)
    }
    pub fn load(&self) -> Res<BubbleState> {
        if !files::is_file(&self.path) {
            return Ok(fresh());
        }
        match read(&self.path) {
            Ok(s) => Ok(s),
            Err(e) if e.is_readable_state() => {
                if files::is_file(&self.backup()) {
                    if let Ok(recovered) = read(&self.backup()) {
                        self.preserve_damaged()?;
                        self.preserve_backup.set(true);
                        *self.recovery_notice.borrow_mut() = Some(t("Die Konfiguration war beschädigt. Die letzte Sicherung wurde geladen.", "The configuration was damaged. The last backup was loaded."));
                        return Ok(recovered);
                    }
                }
                self.preserve_damaged()?;
                *self.recovery_notice.borrow_mut() = Some(t("Die Konfiguration konnte nicht gelesen werden. Eine Kopie bleibt als .damaged-Datei erhalten.", "The configuration could not be read. A copy is kept as a .damaged file."));
                Ok(fresh())
            }
            Err(e) => Err(e),
        }
    }
    fn preserve_damaged(&self) -> Res<()> {
        let copy = format!("{}.damaged-{}", self.path, stamp(4));
        if files::is_file(&copy) {
            return Err(Fault::io(copy));
        }
        std::fs::copy(&self.path, copy)?;
        Ok(())
    }
    pub fn save(&self, state: &mut BubbleState) -> Res<()> {
        validate(state)?;
        if let Some(d) = directory(&self.path) {
            std::fs::create_dir_all(d)?;
        }
        let temp = format!("{}.{}.tmp", self.path, Guid::new().n());
        let result = (|| {
            let text = json::write_state(state);
            if text.len() as u64 > MAX_BYTES {
                return Err(Fault::data(t("Die Konfiguration überschreitet die maximalen 8 MB. Bitte weniger oder kürzere Einträge verwenden.", "The configuration exceeds the maximum of 8 MB. Please use fewer or shorter entries.")));
            }
            files::write(&temp, text.as_bytes(), false)?;
            if files::is_file(&self.path) {
                let backup = self.backup();
                files::replace(&temp, &self.path, (!self.preserve_backup.get()).then_some(backup.as_str()))?;
            } else {
                files::rename(&temp, &self.path, false)?;
            }
            self.preserve_backup.set(false);
            Ok(())
        })();
        files::discard(&temp);
        result
    }
}

pub fn read(path: &str) -> Res<BubbleState> {
    if files::length(path)? > MAX_BYTES {
        return Err(Fault::data(t("Die Konfiguration ist größer als 8 MB.", "The configuration is larger than 8 MB.")));
    }
    parse(&json::decode(&std::fs::read(path)?), &t("Leere Konfiguration.", "Empty configuration."))
}
/// Erster Start: Bubble und Ordner gehören zusammen, bis man sie trennt.
fn fresh() -> BubbleState {
    let mut state = BubbleState::default();
    state.settings.link_folder = true;
    state
}
fn invalid_groups() -> Fault {
    Fault::data(t("Ungültige Gruppen oder Einstellungen (maximal 100 Gruppen).", "Invalid groups or settings (at most 100 groups)."))
}
pub fn parse(text: &str, empty: &str) -> Res<BubbleState> {
    let raw = json::read_state(text)?.ok_or_else(|| Fault::data(empty))?;
    if !(1..=6).contains(&raw.version) {
        return Err(unsupported());
    }
    let (Some(settings), Some(groups)) = (raw.settings, raw.groups) else { return Err(invalid_groups()) };
    let groups: Option<Vec<BubbleGroup>> = groups.into_iter().collect();
    let groups = groups.ok_or_else(|| Fault::data(t("Ungültige oder doppelte Gruppe.", "Invalid or duplicate group.")))?;
    let mut state = BubbleState { version: raw.version, settings, groups };
    validate(&mut state)?;
    Ok(state)
}
fn unsupported() -> Fault {
    Fault::data(t("Diese Konfigurationsversion wird nicht unterstützt.", "This configuration version is not supported."))
}
fn within(v: f64, low: f64, high: f64, fallback: f64) -> f64 {
    if v.is_finite() { v.clamp(low, high) } else { fallback }
}

pub fn validate(state: &mut BubbleState) -> Res<()> {
    if !(1..=6).contains(&state.version) {
        return Err(unsupported());
    }
    let version = state.version;
    if version < 3 {
        let s = &mut state.settings;
        if (s.opacity - 0.78).abs() < 0.0001 {
            s.opacity = 0.35;
        }
        if s.columns == 4 {
            s.columns = 3;
        }
        if (s.tile_size - 92.).abs() < 0.0001 {
            s.tile_size = 116.;
        }
        if s.theme == "System" {
            s.theme = "Light".into();
        }
    }
    if state.groups.len() > 100 {
        return Err(invalid_groups());
    }
    if !matches!(state.settings.language.as_deref(), None | Some("de" | "en")) {
        state.settings.language = None;
    }
    let split_window = version < 4;
    if split_window {
        state.settings.window_color = state.settings.bubble_color.clone();
        state.settings.window_opacity = state.settings.opacity;
    }
    let unify = version < 5;
    if unify {
        let s = &mut state.settings;
        let width = within(s.tile_size, 76., 160., 116.) * s.columns.clamp(2, 8) as f64 + 48.;
        s.corner_roundness = if s.window_corner_radius.is_finite() { s.window_corner_radius / width * 100. } else { 14. };
        if s.bubble_color == "#7B6BFF" && s.window_color != "#7B6BFF" {
            s.bubble_color = s.window_color.clone();
        }
    }
    if state.settings.link_folder {
        state.settings.folder_style = None;
        state.settings.window_opacity = state.settings.opacity;
    }
    let follows = state.settings.folder_style.is_none();
    let mut ids = HashSet::new();
    for g in &mut state.groups {
        if !ids.insert(g.id) || g.id == Guid::EMPTY || g.items.len() > pages::MOST {
            return Err(Fault::data(t("Ungültige oder doppelte Gruppe.", "Invalid or duplicate group.")));
        }
        g.name = clean_name(&g.name);
        if split_window {
            g.window_color = g.color.clone();
            g.window_opacity = g.opacity;
        }
        if unify && g.color.is_none() {
            g.color = g.window_color.clone();
        }
        g.color = g.color.as_deref().map(ColorValue::normalize);
        g.window_color = if follows { g.color.clone() } else { g.window_color.as_deref().map(ColorValue::normalize) };
        g.opacity = g.opacity.filter(|v| v.is_finite()).map(|v| v.clamp(0., 0.95));
        g.window_opacity = g.window_opacity.filter(|v| v.is_finite()).map(|v| v.clamp(0., 0.95));
        if !g.x.is_finite() || !g.y.is_finite() || g.x.abs() > 1_000_000. || g.y.abs() > 1_000_000. {
            return Err(Fault::data(t("Ungültige Desktop-Position.", "Invalid desktop position.")));
        }
        if g.custom_icon.as_deref().is_some_and(|i| !targets::is_allowed(i)) {
            return Err(Fault::data(t("Ungültiges Gruppensymbol.", "Invalid group icon.")));
        }
        let mut entries = HashSet::new();
        for e in &mut g.items {
            if e.id == Guid::EMPTY || !entries.insert(e.id) || !targets::is_allowed(&e.target) {
                return Err(Fault::data(t("Ungültiger Eintrag.", "Invalid entry.")));
            }
            e.name = clean_name(&e.name);
        }
    }
    if version < 6 {
        if let Some(first) = state.groups.first() {
            state.settings.opacity = first.opacity.unwrap_or(state.settings.opacity);
            state.settings.window_opacity = first.window_opacity.unwrap_or(state.settings.window_opacity);
        }
    }
    let linked = state.settings.link_bubble_colors;
    for g in &mut state.groups {
        g.opacity = None;
        g.window_opacity = None;
        if linked {
            g.color = None;
            g.window_color = None;
        }
    }
    state.version = 6;
    let s = &mut state.settings;
    if !matches!(s.theme.as_str(), "System" | "Light" | "Dark") {
        s.theme = "System".into();
    }
    s.app_color = ColorValue::normalize(&s.app_color);
    s.bubble_color = ColorValue::normalize(&s.bubble_color);
    s.light_mode_color = s.light_mode_color.as_deref().and_then(ColorValue::parse).map(ColorValue::hex);
    s.dark_mode_color = s.dark_mode_color.as_deref().and_then(ColorValue::parse).map(ColorValue::hex);
    s.light_mode_opacity = within(s.light_mode_opacity, 0., 1., 1.);
    s.dark_mode_opacity = within(s.dark_mode_opacity, 0., 1., 1.);
    s.window_color = if follows { s.bubble_color.clone() } else { ColorValue::normalize(&s.window_color) };
    s.window_opacity = within(s.window_opacity, 0., 0.95, 0.35);
    s.frosted_folder_opacity = within(s.frosted_folder_opacity, 0., 1., 0.55);
    s.liquid_strength = within(s.liquid_strength, 0., 1., 0.6);
    s.auto_close_seconds = s.auto_close_seconds.clamp(1, 120);
    s.app_corner_radius = 8.;
    s.corner_roundness = within(s.corner_roundness, 0., 50., 14.);
    s.app_opacity = within(s.app_opacity, 0.2, 0.95, 0.65);
    s.opacity = within(s.opacity, 0., 0.95, 0.35);
    s.glass = within(s.glass, 0., 1., 0.55);
    s.tile_size = within(s.tile_size, TILES.0, TILES.1, USUAL_TILE);
    s.miniature_size = within(s.miniature_size, SIZES.0, SIZES.1, USUAL_SIZE);
    for g in &mut state.groups {
        g.size = g.size.map(|v| within(v, SIZES.0, SIZES.1, s.miniature_size));
    }
    if let Some(f) = &mut s.folder_style {
        *f = Style { glass: within(f.glass, 0., 1., s.glass), liquid: f.liquid, strength: within(f.strength, 0., 1., s.liquid_strength), roundness: within(f.roundness, 0., 50., s.corner_roundness) };
    }
    s.columns = s.columns.clamp(2, 8);
    s.extra_pages = s.extra_pages.clamp(0, 49);
    s.bubble_corner_radius = radius(s.corner_roundness, s.miniature_size, s.miniature_size);
    let folder = s.columns as f64 * s.tile_size + 48.;
    s.window_corner_radius = radius(s.style(Part::Folder).roundness, folder, folder);
    s.animation_milliseconds = s.animation_milliseconds.clamp(60, 450);
    Ok(())
}

pub fn clean_name(name: &str) -> String {
    let units: Vec<u16> = name.chars().filter(|c| !c.is_control()).collect::<String>().encode_utf16().take(80).collect();
    let cleaned = String::from_utf16_lossy(&units).trim().to_string();
    if cleaned.is_empty() { "Unbenannt".into() } else { cleaned }
}
