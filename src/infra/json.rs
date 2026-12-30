//! JSON zeichengenau wie System.Text.Json des Originals (eingerückt, gleiche Maskierung, gleiche Zahlen).
use crate::core::model::{AppEntry, BubbleGroup, BubbleSettings, BubbleState, Guid, Part};
use crate::core::{Fault, Kind, Res};
use serde_json::{Map, Value};

pub fn escape(text: &str, out: &mut String) {
    out.push('"');
    for unit in text.encode_utf16() {
        match unit {
            0x08 => out.push_str("\\b"),
            0x09 => out.push_str("\\t"),
            0x0A => out.push_str("\\n"),
            0x0C => out.push_str("\\f"),
            0x0D => out.push_str("\\r"),
            0x5C => out.push_str("\\\\"),
            0x20..=0x7E if !matches!(unit as u8, b'"' | b'&' | b'\'' | b'+' | b'<' | b'>' | b'`') => out.push(unit as u8 as char),
            _ => out.push_str(&format!("\\u{unit:04X}")),
        }
    }
    out.push('"');
}
/// double.ToString("R") unabhängig von der Sprache
pub fn number(v: f64) -> String {
    if v == 0. {
        return if v.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    let e = format!("{v:e}");
    let (mantissa, exponent) = e.split_once('e').unwrap();
    let exponent: i32 = exponent.parse().unwrap();
    if (-4..15).contains(&exponent) {
        return format!("{v}");
    }
    format!("{mantissa}E{}{:02}", if exponent < 0 { '-' } else { '+' }, exponent.abs())
}

/// Schreibt Objekte mit zwei Leerzeichen Einzug und Windows-Zeilenenden.
pub struct Writer {
    pub out: String,
    depth: usize,
    first: bool,
    indented: bool,
}
impl Writer {
    pub fn new(indented: bool) -> Self {
        Self { out: String::new(), depth: 0, first: true, indented }
    }
    fn line(&mut self) {
        if self.indented {
            self.out.push_str("\r\n");
            self.out.extend(std::iter::repeat_n("  ", self.depth));
        }
    }
    fn item(&mut self) {
        if !self.first {
            self.out.push(',');
        }
        self.first = false;
        self.line();
    }
    fn close(&mut self, c: char) {
        let empty = self.first;
        self.depth -= 1;
        if !empty {
            self.line();
        }
        self.out.push(c);
        self.first = false;
    }
    fn open(&mut self, c: char) {
        self.out.push(c);
        self.depth += 1;
        self.first = true;
    }
    pub fn object(&mut self, body: impl FnOnce(&mut Self)) {
        self.open('{');
        body(self);
        self.close('}');
    }
    pub fn name(&mut self, name: &str) {
        self.item();
        escape(name, &mut self.out);
        self.out.push_str(if self.indented { ": " } else { ":" });
    }
    pub fn array<T>(&mut self, items: &[T], mut each: impl FnMut(&mut Self, &T)) {
        self.open('[');
        for i in items {
            self.item();
            each(self, i);
        }
        self.close(']');
    }
    /// Text als Element einer Liste
    pub fn value(&mut self, v: &str) {
        escape(v, &mut self.out);
    }
    pub fn text(&mut self, name: &str, v: &str) {
        self.name(name);
        escape(v, &mut self.out);
    }
    pub fn text_opt(&mut self, name: &str, v: Option<&str>) {
        match v {
            Some(v) => self.text(name, v),
            None => self.raw(name, "null"),
        }
    }
    pub fn raw(&mut self, name: &str, v: &str) {
        self.name(name);
        self.out.push_str(v);
    }
    pub fn double(&mut self, name: &str, v: f64) {
        self.raw(name, &number(v));
    }
    pub fn double_opt(&mut self, name: &str, v: Option<f64>) {
        self.raw(name, &v.map_or("null".into(), number));
    }
    pub fn int(&mut self, name: &str, v: i64) {
        self.raw(name, &v.to_string());
    }
    pub fn int_opt(&mut self, name: &str, v: Option<i32>) {
        self.raw(name, &v.map_or("null".into(), |v| v.to_string()));
    }
    pub fn flag(&mut self, name: &str, v: bool) {
        self.raw(name, if v { "true" } else { "false" });
    }
}

pub fn write_state(state: &BubbleState) -> String {
    let mut w = Writer::new(true);
    w.object(|w| {
        w.int("Version", state.version as i64);
        w.name("Settings");
        w.object(|w| settings(w, &state.settings));
        w.name("Groups");
        w.array(&state.groups, |w, g| w.object(|w| group(w, g)));
    });
    w.out
}
fn settings(w: &mut Writer, s: &BubbleSettings) {
    w.text("Theme", &s.theme);
    w.text("AppColor", &s.app_color);
    w.text_opt("LightModeColor", s.light_mode_color.as_deref());
    w.text_opt("DarkModeColor", s.dark_mode_color.as_deref());
    w.double("LightModeOpacity", s.light_mode_opacity);
    w.double("DarkModeOpacity", s.dark_mode_opacity);
    w.text("BubbleColor", &s.bubble_color);
    w.flag("LinkBubbleColors", s.link_bubble_colors);
    w.double("MiniatureSize", s.miniature_size);
    w.double("AppOpacity", s.app_opacity);
    w.text("WindowColor", &s.window_color);
    w.double("WindowOpacity", s.window_opacity);
    w.flag("FrostedFolders", s.frosted_folders);
    w.flag("LiquidGlass", s.liquid_glass);
    w.double("LiquidStrength", s.liquid_strength);
    w.flag("AutoCloseFolders", s.auto_close_folders);
    w.int("AutoCloseSeconds", s.auto_close_seconds as i64);
    w.flag("CollectDesktopDuplicates", s.collect_desktop_duplicates);
    w.double_opt("SettingsWindowWidth", s.settings_window_width);
    w.double_opt("SettingsWindowHeight", s.settings_window_height);
    w.text_opt("SettingsWindowVersion", s.settings_window_version.as_deref());
    w.text_opt("Language", s.language.as_deref());
    w.double_opt("SettingsWindowLeft", s.settings_window_left);
    w.double_opt("SettingsWindowTop", s.settings_window_top);
    w.double("FrostedFolderOpacity", s.frosted_folder_opacity);
    w.double("AppCornerRadius", s.app_corner_radius);
    w.double("BubbleCornerRadius", s.bubble_corner_radius);
    w.double("WindowCornerRadius", s.window_corner_radius);
    w.double("CornerRoundness", s.corner_roundness);
    w.double("Opacity", s.opacity);
    w.double("Glass", s.glass);
    w.flag("Blur", s.blur);
    w.flag("Animations", s.animations);
    w.int("AnimationMilliseconds", s.animation_milliseconds as i64);
    w.flag("HoverOpen", s.hover_open);
    w.int("Columns", s.columns as i64);
    w.double("TileSize", s.tile_size);
    w.flag("DesktopIntegration", s.desktop_integration);
    w.flag("MoveDesktopShortcuts", s.move_desktop_shortcuts);
    w.int("ExtraPages", s.extra_pages as i64);
    w.flag("LinkFolder", s.link_folder);
    if let Some(f) = &s.folder_style {
        w.double("FolderGlass", f.glass);
        w.flag("FolderLiquidGlass", f.liquid);
        w.double("FolderLiquidStrength", f.strength);
        w.double("FolderCornerRoundness", f.roundness);
    }
}
fn group(w: &mut Writer, g: &BubbleGroup) {
    w.text("Id", &g.id.to_string());
    w.text("Name", &g.name);
    w.flag("ShowName", g.show_name);
    w.double("X", g.x);
    w.double("Y", g.y);
    w.text_opt("Monitor", g.monitor.as_deref());
    w.text_opt("CustomIcon", g.custom_icon.as_deref());
    w.text_opt("Color", g.color.as_deref());
    w.double_opt("Opacity", g.opacity);
    w.text_opt("WindowColor", g.window_color.as_deref());
    w.double_opt("WindowOpacity", g.window_opacity);
    if let Some(size) = g.size {
        w.double("MiniatureSize", size);
    }
    w.name("Items");
    w.array(&g.items, |w, e| {
        w.object(|w| {
            w.text("Id", &e.id.to_string());
            w.text("Name", &e.name);
            w.text("Target", &e.target);
        })
    });
}

/// Text einer Datei wie File.ReadAllText: UTF-8, mit oder ohne Kennung, sonst UTF-16 mit Kennung.
pub fn decode(bytes: &[u8]) -> String {
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => String::from_utf16_lossy(&rest.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()),
        [0xFE, 0xFF, rest @ ..] => String::from_utf16_lossy(&rest.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>()),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}
fn wrong(name: &str) -> Fault {
    Fault::new(Kind::Json, format!("The JSON value could not be converted. Path: $.{name}"))
}
pub fn parse(text: &str) -> Res<Value> {
    serde_json::from_str(text).map_err(|e| Fault::new(Kind::Json, e.to_string()))
}
/// Liest Felder ohne Rücksicht auf Groß- und Kleinschreibung; unbekannte bleiben unbeachtet.
pub struct Reader<'a>(pub &'a Map<String, Value>);
impl<'a> Reader<'a> {
    pub fn of(v: &'a Value, name: &str) -> Res<Self> {
        v.as_object().map(Reader).ok_or_else(|| wrong(name))
    }
    pub fn get(&self, name: &str) -> Option<&'a Value> {
        self.0.get(name).or_else(|| self.0.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v))
    }
    pub fn double(&self, name: &str, into: &mut f64) -> Res<()> {
        if let Some(v) = self.get(name) {
            *into = v.as_f64().ok_or_else(|| wrong(name))?;
        }
        Ok(())
    }
    pub fn double_opt(&self, name: &str) -> Res<Option<f64>> {
        match self.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(v) => v.as_f64().map(Some).ok_or_else(|| wrong(name)),
        }
    }
    pub fn int(&self, name: &str, into: &mut i32) -> Res<()> {
        if let Some(v) = self.get(name) {
            *into = v.as_i64().and_then(|v| i32::try_from(v).ok()).ok_or_else(|| wrong(name))?;
        }
        Ok(())
    }
    pub fn int_opt(&self, name: &str) -> Res<Option<i32>> {
        let mut v = 0;
        match self.get(name) {
            None | Some(Value::Null) => Ok(None),
            _ => self.int(name, &mut v).map(|_| Some(v)),
        }
    }
    pub fn flag(&self, name: &str, into: &mut bool) -> Res<()> {
        if let Some(v) = self.get(name) {
            *into = v.as_bool().ok_or_else(|| wrong(name))?;
        }
        Ok(())
    }
    pub fn text_opt(&self, name: &str) -> Res<Option<String>> {
        match self.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(v) => v.as_str().map(|s| Some(s.to_string())).ok_or_else(|| wrong(name)),
        }
    }
    /// Fehlt das Feld, bleibt der Vorgabewert; ein ausdrückliches null wird leer.
    pub fn text(&self, name: &str, into: &mut String) -> Res<()> {
        if self.get(name).is_some() {
            *into = self.text_opt(name)?.unwrap_or_default();
        }
        Ok(())
    }
    pub fn guid(&self, name: &str, into: &mut Guid) -> Res<()> {
        if let Some(v) = self.get(name) {
            *into = v.as_str().and_then(Guid::parse_d).ok_or_else(|| wrong(name))?;
        }
        Ok(())
    }
}

/// Reines Einlesen ohne Prüfung. `Settings` oder `Groups` als null ergibt None im jeweiligen Teil.
pub struct RawState {
    pub version: i32,
    pub settings: Option<BubbleSettings>,
    pub groups: Option<Vec<Option<BubbleGroup>>>,
}
pub fn read_state(text: &str) -> Res<Option<RawState>> {
    let value = parse(text)?;
    if value.is_null() {
        return Ok(None);
    }
    let r = Reader::of(&value, "")?;
    let mut version = 6;
    r.int("Version", &mut version)?;
    let settings = match r.get("Settings") {
        None => Some(BubbleSettings::default()),
        Some(Value::Null) => None,
        Some(v) => Some(read_settings(&Reader::of(v, "Settings")?)?),
    };
    let groups = match r.get("Groups") {
        None => Some(vec![]),
        Some(Value::Null) => None,
        Some(v) => Some(v.as_array().ok_or_else(|| wrong("Groups"))?.iter().map(|g| if g.is_null() { Ok(None) } else { read_group(&Reader::of(g, "Groups")?) }).collect::<Res<_>>()?),
    };
    Ok(Some(RawState { version, settings, groups }))
}
fn read_settings(r: &Reader) -> Res<BubbleSettings> {
    let mut s = BubbleSettings::default();
    r.text("Theme", &mut s.theme)?;
    r.text("AppColor", &mut s.app_color)?;
    s.light_mode_color = r.text_opt("LightModeColor")?;
    s.dark_mode_color = r.text_opt("DarkModeColor")?;
    r.double("LightModeOpacity", &mut s.light_mode_opacity)?;
    r.double("DarkModeOpacity", &mut s.dark_mode_opacity)?;
    r.text("BubbleColor", &mut s.bubble_color)?;
    r.flag("LinkBubbleColors", &mut s.link_bubble_colors)?;
    r.double("MiniatureSize", &mut s.miniature_size)?;
    r.double("AppOpacity", &mut s.app_opacity)?;
    r.text("WindowColor", &mut s.window_color)?;
    r.double("WindowOpacity", &mut s.window_opacity)?;
    r.flag("FrostedFolders", &mut s.frosted_folders)?;
    r.flag("LiquidGlass", &mut s.liquid_glass)?;
    r.double("LiquidStrength", &mut s.liquid_strength)?;
    r.flag("AutoCloseFolders", &mut s.auto_close_folders)?;
    r.int("AutoCloseSeconds", &mut s.auto_close_seconds)?;
    r.flag("CollectDesktopDuplicates", &mut s.collect_desktop_duplicates)?;
    s.settings_window_width = r.double_opt("SettingsWindowWidth")?;
    s.settings_window_height = r.double_opt("SettingsWindowHeight")?;
    s.settings_window_version = r.text_opt("SettingsWindowVersion")?;
    s.language = r.text_opt("Language")?;
    s.settings_window_left = r.double_opt("SettingsWindowLeft")?;
    s.settings_window_top = r.double_opt("SettingsWindowTop")?;
    r.double("FrostedFolderOpacity", &mut s.frosted_folder_opacity)?;
    r.double("AppCornerRadius", &mut s.app_corner_radius)?;
    r.double("BubbleCornerRadius", &mut s.bubble_corner_radius)?;
    r.double("WindowCornerRadius", &mut s.window_corner_radius)?;
    r.double("CornerRoundness", &mut s.corner_roundness)?;
    r.double("Opacity", &mut s.opacity)?;
    r.double("Glass", &mut s.glass)?;
    r.flag("Blur", &mut s.blur)?;
    r.flag("Animations", &mut s.animations)?;
    r.int("AnimationMilliseconds", &mut s.animation_milliseconds)?;
    r.flag("HoverOpen", &mut s.hover_open)?;
    r.int("Columns", &mut s.columns)?;
    r.double("TileSize", &mut s.tile_size)?;
    r.flag("DesktopIntegration", &mut s.desktop_integration)?;
    r.flag("MoveDesktopShortcuts", &mut s.move_desktop_shortcuts)?;
    r.int("ExtraPages", &mut s.extra_pages)?;
    // Dateien aus der Zeit vor der Verbindung bleiben, wie sie sind: getrennt, der Ordner folgt der Bubble.
    r.flag("LinkFolder", &mut s.link_folder)?;
    if r.get("FolderCornerRoundness").is_some() {
        let mut f = s.style(Part::Bubble);
        r.double("FolderGlass", &mut f.glass)?;
        r.flag("FolderLiquidGlass", &mut f.liquid)?;
        r.double("FolderLiquidStrength", &mut f.strength)?;
        r.double("FolderCornerRoundness", &mut f.roundness)?;
        s.folder_style = Some(f);
    }
    Ok(s)
}
fn read_group(r: &Reader) -> Res<Option<BubbleGroup>> {
    let mut g = BubbleGroup::default();
    r.guid("Id", &mut g.id)?;
    r.text("Name", &mut g.name)?;
    r.flag("ShowName", &mut g.show_name)?;
    r.double("X", &mut g.x)?;
    r.double("Y", &mut g.y)?;
    g.monitor = r.text_opt("Monitor")?;
    g.custom_icon = r.text_opt("CustomIcon")?;
    g.color = r.text_opt("Color")?;
    g.opacity = r.double_opt("Opacity")?;
    g.window_color = r.text_opt("WindowColor")?;
    g.window_opacity = r.double_opt("WindowOpacity")?;
    g.size = r.double_opt("MiniatureSize")?;
    match r.get("Items") {
        None => {}
        Some(Value::Null) => return Ok(None),
        Some(v) => {
            for item in v.as_array().ok_or_else(|| wrong("Items"))? {
                if item.is_null() {
                    return Ok(None);
                }
                let r = Reader::of(item, "Items")?;
                let mut e = AppEntry::default();
                r.guid("Id", &mut e.id)?;
                r.text("Name", &mut e.name)?;
                r.text("Target", &mut e.target)?;
                g.items.push(e);
            }
        }
    }
    Ok(Some(g))
}
