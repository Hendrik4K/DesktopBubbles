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
    /// Bubble und Ordner sind verbunden: Jede Änderung an einem gilt für beide.
    pub link_folder: bool,
    /// Eigene Werte des Ordners. Fehlen sie, sieht er aus wie die Bubble.
    pub folder_style: Option<Style>,
}
/// Welches der beiden Glasteile gemeint ist
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Bubble,
    Folder,
}
/// Glasart, Liquid-Stärke und Rundung eines Teils
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub glass: f64,
    pub liquid: bool,
    pub strength: f64,
    pub roundness: f64,
}
/// Kantenlänge der Bubble und Kachelgröße im Ordner. Die größte Bubble ist so hoch wie zwei Desktop-Symbole
/// samt Beschriftung übereinander.
pub const SIZES: (f64, f64) = (48., 204.);
pub const TILES: (f64, f64) = (76., 160.);
/// Beides in der üblichen Größe
pub const USUAL_SIZE: f64 = 76.;
pub const USUAL_TILE: f64 = 116.;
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
            miniature_size: USUAL_SIZE,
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
            tile_size: USUAL_TILE,
            desktop_integration: true,
            move_desktop_shortcuts: true,
            extra_pages: 3,
            link_folder: false,
            folder_style: None,
        }
    }
}
impl BubbleSettings {
    /// Milchglas greift nur ohne Liquid Glass.
    pub fn frosted(&self) -> bool {
        self.frosted_folders && !self.style(Part::Folder).liquid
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
        group.filter(|_| !self.link_bubble_colors).and_then(|g| g.color.clone()).unwrap_or_else(|| self.bubble_color.clone())
    }
    /// Farbe der Bubble oder ihres Ordners
    pub fn color_of(&self, part: Part, group: Option<&BubbleGroup>) -> String {
        if part == Part::Bubble || self.folder_style.is_none() {
            return self.color(group);
        }
        group.filter(|_| !self.link_bubble_colors).and_then(|g| g.window_color.clone()).unwrap_or_else(|| self.window_color.clone())
    }
    pub fn style(&self, part: Part) -> Style {
        let own = Style { glass: self.glass, liquid: self.liquid_glass, strength: self.liquid_strength, roundness: self.corner_roundness };
        if part == Part::Bubble { own } else { self.folder_style.unwrap_or(own) }
    }
    /// Vor der ersten getrennten Änderung bekommt der Ordner seine bisherigen Werte als eigene.
    fn part_ways(&mut self) {
        if !self.link_folder && self.folder_style.is_none() {
            self.folder_style = Some(self.style(Part::Bubble));
        }
    }
    /// Ändert Glas, Stärke oder Rundung eines Teils, verbunden an beiden.
    pub fn restyle(&mut self, part: Part, work: impl FnOnce(&mut Style)) {
        self.part_ways();
        let mut style = self.style(part);
        work(&mut style);
        if part == Part::Folder && !self.link_folder {
            self.folder_style = Some(style);
        } else {
            (self.glass, self.liquid_glass, self.liquid_strength, self.corner_roundness) = (style.glass, style.liquid, style.strength, style.roundness);
        }
    }
    pub fn opacity_of(&self, part: Part) -> f64 {
        if part == Part::Bubble { self.opacity } else { self.folder_opacity() }
    }
    pub fn set_transparency(&mut self, part: Part, percent: f64) {
        let opacity = 1. - percent.clamp(0., 100.) / 100.;
        if part == Part::Bubble || self.link_folder {
            self.opacity = opacity;
        }
        if part == Part::Folder && !self.link_folder {
            self.set_folder_transparency(percent);
        } else if self.link_folder {
            self.window_opacity = opacity;
        }
    }
    /// Erlaubte Größe: Kantenlänge der Bubble oder Kachel des Ordners. Verbunden wachsen beide im gleichen
    /// Verhältnis, deshalb endet der Bereich dort, wo der andere Teil an seine Grenze kommt.
    pub fn size_range(&self, part: Part) -> (f64, f64) {
        let (own, other, limits, beside) = if part == Part::Bubble { (self.miniature_size, self.tile_size, SIZES, TILES) } else { (self.tile_size, self.miniature_size, TILES, SIZES) };
        if !self.link_folder || own <= 0. || other <= 0. {
            return limits;
        }
        let k = own / other;
        (limits.0.max(beside.0 * k), limits.1.min(beside.1 * k))
    }
    /// Kantenlänge einer Bubble: ihre eigene oder die gemeinsame
    pub fn size_of(&self, group: Option<&BubbleGroup>) -> f64 {
        group.and_then(|g| g.size).unwrap_or(self.miniature_size)
    }
    pub fn set_size(&mut self, part: Part, size: f64) {
        let (low, high) = self.size_range(part);
        let size = size.clamp(low, high.max(low));
        let k = self.tile_size / self.miniature_size;
        match part {
            Part::Bubble => {
                if self.link_folder {
                    self.tile_size = (size * k).clamp(TILES.0, TILES.1);
                }
                self.miniature_size = size;
            }
            Part::Folder => {
                if self.link_folder {
                    self.miniature_size = (size / k).clamp(SIZES.0, SIZES.1);
                }
                self.tile_size = size;
            }
        }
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
    /// Eigene Kantenlänge. Fehlt sie, gilt die gemeinsame. Die Kette zum Ordner lässt sie unberührt.
    pub size: Option<f64>,
    pub items: Vec<AppEntry>,
}
impl Default for BubbleGroup {
    fn default() -> Self {
        Self { id: Guid::new(), name: "Neue Gruppe".into(), show_name: true, x: 150., y: 150., monitor: None, custom_icon: None, color: None, opacity: None, window_color: None, window_opacity: None, size: None, items: vec![] }
    }
}
impl BubbleGroup {
    pub fn index_of(&self, entry: Guid) -> Option<usize> {
        self.items.iter().position(|e| e.id == entry)
    }
    pub fn set_size(&mut self, size: f64) {
        self.size = Some(size.clamp(SIZES.0, SIZES.1));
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
/// Färbt Bubble und Ordner. Sind beide getrennt, bekommt nur der gemeinte Teil die Farbe.
pub fn set_color(state: &mut BubbleState, part: Part, group: Option<Guid>, color: &str) {
    let color = ColorValue::normalize(color);
    let s = &mut state.settings;
    if !s.link_folder && s.folder_style.is_none() {
        s.part_ways();
        follow_colors(state);
    }
    let s = &state.settings;
    let (bubble, folder) = (part == Part::Bubble || s.link_folder, part == Part::Folder || s.link_folder);
    let linked = s.link_bubble_colors;
    if let Some(g) = group.filter(|_| !linked).and_then(|id| state.group_mut(id)) {
        if bubble {
            g.color = Some(color.clone());
        }
        if folder {
            g.window_color = Some(color);
        }
        return;
    }
    if bubble {
        state.settings.bubble_color = color.clone();
    }
    if folder {
        state.settings.window_color = color;
    }
    if linked {
        clear_group_colors(state);
    }
}
/// Der Ordner bekommt überall die Farbe seiner Bubble.
pub fn follow_colors(state: &mut BubbleState) {
    state.settings.window_color = state.settings.bubble_color.clone();
    for g in &mut state.groups {
        g.window_color = g.color.clone();
    }
}
fn clear_group_colors(state: &mut BubbleState) {
    for g in &mut state.groups {
        g.color = None;
        g.window_color = None;
    }
}
/// Eine Farbe für alle Bubbles; Bubble und Ordner behalten dabei jeweils ihre eigene, falls sie getrennt sind.
pub fn link_colors(state: &mut BubbleState, selected: Option<Guid>, enabled: bool) {
    let group = selected.and_then(|id| state.group(id));
    let (bubble, folder) = (state.settings.color_of(Part::Bubble, group), state.settings.color_of(Part::Folder, group));
    state.settings.link_bubble_colors = enabled;
    if enabled {
        (state.settings.bubble_color, state.settings.window_color) = (ColorValue::normalize(&bubble), ColorValue::normalize(&folder));
        clear_group_colors(state);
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
/// Verbindet Bubble und Ordner. Es gelten die Werte von `from`; die Größen bleiben und wachsen ab jetzt gemeinsam.
pub fn connect(state: &mut BubbleState, from: Part) {
    let s = &mut state.settings;
    if from == Part::Folder {
        let style = s.style(Part::Folder);
        (s.glass, s.liquid_glass, s.liquid_strength, s.corner_roundness) = (style.glass, style.liquid, style.strength, style.roundness);
        s.opacity = s.window_opacity;
        if s.folder_style.is_some() {
            s.bubble_color = s.window_color.clone();
            for g in &mut state.groups {
                g.color = g.window_color.clone();
            }
        }
    } else {
        s.window_opacity = s.opacity;
        // Milchglas gibt es nur am Ordner; er übernimmt das Glas der Bubble.
        s.frosted_folders = false;
    }
    state.settings.folder_style = None;
    state.settings.link_folder = true;
    follow_colors(state);
}
/// Trennt beide. Am Aussehen ändert sich dadurch nichts.
pub fn disconnect(state: &mut BubbleState) {
    follow_colors(state);
    state.settings.link_folder = false;
    state.settings.part_ways();
}
