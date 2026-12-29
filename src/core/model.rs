//! Datenmodell der groups.json (Schema 6), Feldreihenfolge wie im Original.
use super::color::{ColorValue, DEFAULT_ACCENT};
use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Guid(pub u128);
impl Guid {
    pub const EMPTY: Guid = Guid(0);
    pub fn new() -> Self {
        let g = unsafe { windows::Win32::System::Com::CoCreateGuid() }.unwrap_or_default();
        Self(g.to_u128())
    }
    /// 32 Zeichen ohne Trennstriche
    pub fn n(self) -> String {
        format!("{:032x}", self.0)
    }
    /// 8-4-4-4-12
    pub fn parse_d(text: &str) -> Option<Self> {
        let b = text.as_bytes();
        if b.len() != 36 || [8, 13, 18, 23].iter().any(|&i| b[i] != b'-') {
            return None;
        }
        Self::parse_n(&text.replace('-', ""))
    }
    pub fn parse_n(text: &str) -> Option<Self> {
        if text.len() != 32 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        u128::from_str_radix(text, 16).ok().map(Self)
    }
}
impl fmt::Display for Guid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let n = self.n();
        write!(f, "{}-{}-{}-{}-{}", &n[..8], &n[8..12], &n[12..16], &n[16..20], &n[20..])
    }
}
impl fmt::Debug for Guid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BubbleState {
    pub version: i32,
    pub settings: BubbleSettings,
    pub groups: Vec<BubbleGroup>,
}
impl Default for BubbleState {
    fn default() -> Self {
        Self { version: 6, settings: BubbleSettings::default(), groups: vec![] }
    }
}
impl BubbleState {
    pub fn group(&self, id: Guid) -> Option<&BubbleGroup> {
        self.groups.iter().find(|g| g.id == id)
    }
    pub fn group_mut(&mut self, id: Guid) -> Option<&mut BubbleGroup> {
        self.groups.iter_mut().find(|g| g.id == id)
    }
    pub fn entries(&self) -> impl Iterator<Item = &AppEntry> {
        self.groups.iter().flat_map(|g| g.items.iter())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BubbleSettings {
    pub theme: String,
    pub app_color: String,
    pub light_mode_color: Option<String>,
    pub dark_mode_color: Option<String>,
    pub light_mode_opacity: f64,
    pub dark_mode_opacity: f64,
    pub bubble_color: String,
    pub link_bubble_colors: bool,
    pub miniature_size: f64,
    pub app_opacity: f64,
    pub window_color: String,
    pub window_opacity: f64,
    pub frosted_folders: bool,
    pub liquid_glass: bool,
    pub liquid_strength: f64,
    pub auto_close_folders: bool,
    pub auto_close_seconds: i32,
    pub collect_desktop_duplicates: bool,
    pub settings_window_width: Option<f64>,
    pub settings_window_height: Option<f64>,
    pub settings_window_version: Option<String>,
    pub language: Option<String>,
    pub settings_window_left: Option<f64>,
    pub settings_window_top: Option<f64>,
    pub frosted_folder_opacity: f64,
    pub app_corner_radius: f64,
    pub bubble_corner_radius: f64,
    pub window_corner_radius: f64,
    pub corner_roundness: f64,
    pub opacity: f64,
    pub glass: f64,
    pub blur: bool,
    pub animations: bool,
    pub animation_milliseconds: i32,
    pub hover_open: bool,
    pub columns: i32,
    pub tile_size: f64,
    pub desktop_integration: bool,
    pub move_desktop_shortcuts: bool,
    /// Seiten nach der ersten, die neue Einträge füllen dürfen
    pub extra_pages: i32,
}
impl Default for BubbleSettings {
    fn default() -> Self {
        Self {
            theme: "Light".into(),
            app_color: DEFAULT_ACCENT.into(),
            light_mode_color: None,
            dark_mode_color: None,
            light_mode_opacity: 1.,
            dark_mode_opacity: 1.,
            bubble_color: DEFAULT_ACCENT.into(),
            link_bubble_colors: false,
            miniature_size: 76.,
            app_opacity: 0.65,
            window_color: DEFAULT_ACCENT.into(),
            window_opacity: 0.35,
            frosted_folders: false,
            liquid_glass: false,
            liquid_strength: 0.6,
            auto_close_folders: false,
            auto_close_seconds: 5,
            collect_desktop_duplicates: true,
            settings_window_width: None,
            settings_window_height: None,
            settings_window_version: None,
            language: None,
            settings_window_left: None,
            settings_window_top: None,
            frosted_folder_opacity: 0.55,
            app_corner_radius: 8.,
            bubble_corner_radius: 20.,
            window_corner_radius: 40.,
            corner_roundness: 14.,
            opacity: 0.35,
            glass: 0.55,
            blur: true,
            animations: true,
            animation_milliseconds: 160,
            hover_open: false,
            columns: 3,
            tile_size: 116.,
            desktop_integration: true,
            move_desktop_shortcuts: true,
            extra_pages: 3,
        }
    }
}
impl BubbleSettings {
    /// Milchglas greift nur ohne Liquid Glass.
    pub fn frosted(&self) -> bool {
        self.frosted_folders && !self.liquid_glass
    }
    pub fn folder_opacity(&self) -> f64 {
        if self.frosted() { FROSTED_OPACITY } else { self.window_opacity }
    }
    pub fn set_folder_transparency(&mut self, percent: f64) {
        let opacity = 1. - percent.clamp(0., 100.) / 100.;
        if !self.frosted() {
            self.window_opacity = opacity;
        }
    }
    pub fn color(&self, group: Option<&BubbleGroup>) -> String {
        if self.link_bubble_colors { self.bubble_color.clone() } else { group.and_then(|g| g.color.clone()).unwrap_or_else(|| self.bubble_color.clone()) }
    }
}
pub const FROSTED_OPACITY: f64 = 0.55;

#[derive(Clone, Debug, PartialEq)]
pub struct BubbleGroup {
    pub id: Guid,
    pub name: String,
    pub show_name: bool,
    /// Physische Bildpunkte des virtuellen Bildschirms, auch negativ.
    pub x: f64,
    pub y: f64,
    pub monitor: Option<String>,
    pub custom_icon: Option<String>,
    pub color: Option<String>,
    pub opacity: Option<f64>,
    pub window_color: Option<String>,
    pub window_opacity: Option<f64>,
    pub items: Vec<AppEntry>,
}
impl Default for BubbleGroup {
    fn default() -> Self {
        Self { id: Guid::new(), name: "Neue Gruppe".into(), show_name: true, x: 150., y: 150., monitor: None, custom_icon: None, color: None, opacity: None, window_color: None, window_opacity: None, items: vec![] }
    }
}
impl BubbleGroup {
    pub fn index_of(&self, entry: Guid) -> Option<usize> {
        self.items.iter().position(|e| e.id == entry)
    }
    pub fn entry(&self, id: Guid) -> Option<&AppEntry> {
        self.items.iter().find(|e| e.id == id)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AppEntry {
    pub id: Guid,
    pub name: String,
    pub target: String,
}
impl Default for AppEntry {
    fn default() -> Self {
        Self { id: Guid::new(), name: "Anwendung".into(), target: String::new() }
    }
}

// Farbregeln (AppearancePreferences)
pub fn set_color(state: &mut BubbleState, group: Option<Guid>, color: &str) {
    let color = ColorValue::normalize(color);
    let linked = state.settings.link_bubble_colors;
    match group.filter(|_| !linked).and_then(|id| state.group_mut(id)) {
        Some(g) => {
            g.color = Some(color.clone());
            g.window_color = Some(color);
        }
        None => {
            state.settings.bubble_color = color.clone();
            state.settings.window_color = color;
            if linked {
                clear_group_colors(state);
            }
        }
    }
}
fn clear_group_colors(state: &mut BubbleState) {
    for g in &mut state.groups {
        g.color = None;
        g.window_color = None;
    }
}
pub fn link_colors(state: &mut BubbleState, selected: Option<Guid>, enabled: bool) {
    let current = state.settings.color(selected.and_then(|id| state.group(id)));
    state.settings.link_bubble_colors = enabled;
    if enabled {
        set_color(state, selected, &current);
    }
}
pub fn reset_colors(state: &mut BubbleState) {
    let s = &mut state.settings;
    s.app_color = DEFAULT_ACCENT.into();
    s.light_mode_color = None;
    s.dark_mode_color = None;
    s.bubble_color = DEFAULT_ACCENT.into();
    s.window_color = DEFAULT_ACCENT.into();
    clear_group_colors(state);
}
