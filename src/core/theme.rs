//! Farbpalette für hellen und dunklen Modus.
use super::color::ColorValue;
use super::model::BubbleSettings;

#[derive(Clone, Debug, PartialEq)]
pub struct ThemePalette {
    pub surface: String,
    pub control_fill: String,
    pub hover_fill: String,
    pub line: String,
    pub ink: String,
    pub muted: String,
    pub material_basis: String,
}

pub fn mode_color(s: &BubbleSettings, dark: bool) -> String {
    let own = if dark { &s.dark_mode_color } else { &s.light_mode_color };
    own.clone().unwrap_or_else(|| if dark { "#202023" } else { "#FAFAFA" }.to_string())
}

impl ThemePalette {
    pub fn create(s: &BubbleSettings, dark: bool, draft: Option<&str>, opacity_draft: Option<f64>) -> Self {
        let opacity = opacity_draft.unwrap_or(if dark { s.dark_mode_opacity } else { s.light_mode_opacity });
        let opacity = if opacity.is_finite() { opacity.clamp(0., 1.) } else { 1. };
        let alpha = |color: &str| -> String {
            if opacity == 1. {
                return color.to_string();
            }
            let a = if color.len() == 9 { u8::from_str_radix(&color[1..3], 16).unwrap_or(255) } else { 255 };
            format!("#{:02X}{}", (a as f64 * opacity).round_ties_even() as u8, &color[color.len() - 6..])
        };
        let finish = |p: ThemePalette| ThemePalette { surface: alpha(&p.surface), control_fill: alpha(&p.control_fill), hover_fill: alpha(&p.hover_fill), line: alpha(&p.line), ..p };
        let make = |v: [&str; 7]| ThemePalette { surface: v[0].into(), control_fill: v[1].into(), hover_fill: v[2].into(), line: v[3].into(), ink: v[4].into(), muted: v[5].into(), material_basis: v[6].into() };
        let own = if dark { s.dark_mode_color.as_deref() } else { s.light_mode_color.as_deref() };
        let Some(basis) = draft.or(own).and_then(ColorValue::parse) else {
            return finish(make(if dark {
                ["#202023", "#2C2C30", "#3B3B3F", "#75707078", "#F3F3F5", "#ABABB3", "#1B1B1E"]
            } else {
                ["#FAFAFA", "#FFFFFF", "#ECECEF", "#2E000000", "#1B1B1F", "#5F5F67", "#FAFAFA"]
            }));
        };
        let luminance = luminance(basis);
        let light_ink = 1.05 / (luminance + 0.05) >= (luminance + 0.05) / 0.05;
        let (white, black) = (ColorValue::new(255, 255, 255), ColorValue::new(0, 0, 0));
        let (ink, shade) = if light_ink { (white, black) } else { (black, white) };
        finish(make([&basis.hex(), &mix(basis, shade, 0.08).hex(), &mix(basis, shade, 0.18).hex(), &mix(basis, ink, 0.38).hex(), &ink.hex(), &mix(basis, ink, 0.9).hex(), &basis.hex()]))
    }
}
fn mix(a: ColorValue, b: ColorValue, amount: f64) -> ColorValue {
    let one = |a: u8, b: u8| (a as f64 + (b as f64 - a as f64) * amount).round_ties_even() as u8;
    ColorValue::new(one(a.r, b.r), one(a.g, b.g), one(a.b, b.b))
}
fn luminance(c: ColorValue) -> f64 {
    let linear = |v: u8| {
        let s = v as f64 / 255.;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
}
