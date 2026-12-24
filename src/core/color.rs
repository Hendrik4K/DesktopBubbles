#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ColorValue {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}
pub const DEFAULT_ACCENT: &str = "#7B6BFF";

impl ColorValue {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
    pub fn parse(input: &str) -> Option<Self> {
        let text = input.trim().trim_start_matches('#');
        if text.len() != 6 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let v = u32::from_str_radix(text, 16).ok()?;
        Some(Self::new((v >> 16) as u8, (v >> 8) as u8, v as u8))
    }
    pub fn normalize(input: &str) -> String {
        Self::parse(input).map_or_else(|| DEFAULT_ACCENT.to_string(), Self::hex)
    }
    pub fn from_hsv(hue: f64, saturation: f64, brightness: f64) -> Self {
        let hue = if hue.is_finite() { (hue % 360. + 360.) % 360. } else { 0. };
        let saturation = if saturation.is_finite() { saturation.clamp(0., 1.) } else { 0. };
        let brightness = if brightness.is_finite() { brightness.clamp(0., 1.) } else { 0. };
        let chroma = brightness * saturation;
        let x = chroma * (1. - (hue / 60. % 2. - 1.).abs());
        let m = brightness - chroma;
        let (r, g, b) = match hue {
            h if h < 60. => (chroma, x, 0.),
            h if h < 120. => (x, chroma, 0.),
            h if h < 180. => (0., chroma, x),
            h if h < 240. => (0., x, chroma),
            h if h < 300. => (x, 0., chroma),
            _ => (chroma, 0., x),
        };
        let byte = |v: f64| ((v + m) * 255.).round_ties_even() as u8;
        Self::new(byte(r), byte(g), byte(b))
    }
    pub fn to_hsv(self) -> (f64, f64, f64) {
        let (r, g, b) = (self.r as f64 / 255., self.g as f64 / 255., self.b as f64 / 255.);
        let (max, min) = (r.max(g.max(b)), r.min(g.min(b)));
        let delta = max - min;
        let hue = if delta == 0. {
            0.
        } else if max == r {
            60. * ((g - b) / delta % 6.)
        } else if max == g {
            60. * ((b - r) / delta + 2.)
        } else {
            60. * ((r - g) / delta + 4.)
        };
        ((hue + 360.) % 360., if max == 0. { 0. } else { delta / max }, max)
    }
}
