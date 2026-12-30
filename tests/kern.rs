//! Entspricht Program.cs, AppearanceTests.cs, DataLocationTests.cs und StartupRegistrationTests.cs des Originals.
mod common;
use common::*;
use desktopbubbles::core::color::ColorValue;
use desktopbubbles::core::cpu::CpuSeries;
use desktopbubbles::core::geometry::{self, PixelRect};
use desktopbubbles::core::icons::{self, Spot, Stray};
use desktopbubbles::core::model::*;
use desktopbubbles::core::{Spring, pages};
use desktopbubbles::core::targets::{self, APPS_PREFIX};
use desktopbubbles::core::text::{combine, directory, upper};
use desktopbubbles::core::theme::ThemePalette;
use desktopbubbles::infra::location::{DataLocation, is_writable};
use desktopbubbles::infra::store::{self, StateStore, clean_name, validate};
use desktopbubbles::infra::{json, startup};

const DOT: &str = "C:\\Test\\";
fn entry(t: &str) -> AppEntry {
    targets::create(t, None).unwrap()
}
fn sample() -> BubbleState {
    BubbleState { groups: vec![BubbleGroup { name: "Gaming 🎮".into(), x: -1200., y: 86., items: vec![targets::create(&format!("{DOT}Steam.lnk"), Some("Steam")).unwrap()], ..Default::default() }], ..Default::default() }
}
fn with(change: impl FnOnce(&mut BubbleSettings)) -> BubbleState {
    let mut s = BubbleState::default();
    change(&mut s.settings);
    s
}
fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-4
}
fn group(change: impl FnOnce(&mut BubbleGroup)) -> BubbleGroup {
    let mut g = BubbleGroup::default();
    change(&mut g);
    g
}

#[test]
fn leere_konfiguration() {
    let t = Temp::new();
    assert!(StateStore::new(&t.path("none.json")).load().unwrap().groups.is_empty());
}
#[test]
fn json_rundreise_mit_unicode_und_negativen_koordinaten() {
    let t = Temp::new();
    let store = StateStore::new(&t.path("r.json"));
    let mut s = sample();
    s.groups[0].custom_icon = Some(t.path("custom.ico"));
    targets::add(&BubbleSettings::default(), &mut s.groups[0], entry("https://example.com")).unwrap();
    store.save(&mut s).unwrap();
    assert_eq!(store.load().unwrap(), s);
    assert_eq!(s.groups[0].name, "Gaming 🎮");
}
#[test]
fn atomisches_ersetzen_und_backup() {
    let t = Temp::new();
    let store = StateStore::new(&t.path("b.json"));
    let mut s = sample();
    store.save(&mut s).unwrap();
    s.groups[0].name = "Neu".into();
    store.save(&mut s).unwrap();
    assert_eq!(store.load().unwrap().groups[0].name, "Neu");
    assert_eq!(store::read(&t.path("b.json.bak")).unwrap().groups[0].name, "Gaming 🎮");
    assert_eq!(count(&t.0), 2);
}
#[test]
fn defekte_konfiguration_aus_backup_und_backup_bleibt_erhalten() {
    let t = Temp::new();
    let store = StateStore::new(&t.path("r.json"));
    store.save(&mut sample()).unwrap();
    store.save(&mut sample()).unwrap();
    put(&store.path, "{BROKEN");
    let mut s = store.load().unwrap();
    assert!(s.groups.len() == 1 && store.recovery_notice.borrow().is_some());
    assert_eq!(count(&t.0), 3);
    s.groups[0].name = "Repariert".into();
    store.save(&mut s).unwrap();
    assert_eq!(store::read(&store.path).unwrap().groups[0].name, "Repariert");
    assert_eq!(store::read(&t.path("r.json.bak")).unwrap().groups[0].name, "Gaming 🎮");
}
#[test]
fn defekte_konfiguration_ohne_backup_erhalten() {
    let t = Temp::new();
    let store = StateStore::new(&t.path("d.json"));
    put(&store.path, "null");
    assert!(store.load().unwrap().groups.is_empty());
    assert_eq!(count(&t.0), 2);
}
#[test]
fn ungueltige_zustaende_ablehnen() {
    let bad = |s: BubbleState| validate(&mut s.clone()).is_err();
    assert!(bad(BubbleState { version: 999, ..Default::default() }));
    let mut s = sample();
    s.groups.push(s.groups[0].clone());
    assert!(bad(s));
    let mut s = sample();
    let e = s.groups[0].items[0].clone();
    s.groups[0].items.push(e);
    assert!(bad(s));
    let mut s = sample();
    s.groups[0].x = f64::NAN;
    assert!(bad(s));
    assert!(bad(BubbleState { groups: (0..101).map(|_| BubbleGroup::default()).collect(), ..Default::default() }));
    for text in ["{\"Groups\":null}", "{\"Settings\":null}", "{\"Groups\":[null]}", "{\"Groups\":[{\"Items\":[null]}]}", "{\"Groups\":[{\"Items\":null}]}", "[]", "{\"Version\":\"6\"}"] {
        assert!(store::parse(text, "").is_err(), "{text}");
    }
}
#[test]
fn einstellungen_begrenzen() {
    let mut s = with(|s| {
        s.columns = 100;
        s.opacity = -2.;
        s.animation_milliseconds = 900;
        s.tile_size = f64::NAN;
        s.theme = "Other".into();
    });
    validate(&mut s).unwrap();
    let s = s.settings;
    assert!(s.columns == 8 && s.opacity == 0. && s.animation_milliseconds == 450 && s.tile_size == 116. && s.theme == "System");
}
#[test]
fn ziele_pruefen() {
    for bad in ["../oops.exe", "cmd /c test", "javascript:alert(1)", "file:///C:/x.exe", APPS_PREFIX, "shell:AppsFolder\\bad\"app", "https://", "http://a b/"] {
        assert!(targets::create(bad, None).is_err(), "{bad}");
    }
    assert!(targets::is_web("https://example.com/a?q=1") && targets::is_web("http://example.com") && targets::is_web("https://localhost:8080/x") && targets::is_web("HTTPS://[::1]/"));
    let e = targets::create(&format!("{APPS_PREFIX}Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"), Some("Rechner")).unwrap();
    assert!(targets::is_store(&e.target) && targets::exists(&e.target));
    let t = Temp::new();
    assert!(!targets::exists(&t.path("missing.exe")) && targets::exists(&t.0));
    put(&t.path("real.url"), "x");
    assert!(targets::exists(&t.path("real.url")));
    for ext in ["lnk", "exe", "url", "txt"] {
        let p = format!("{DOT}app.{ext}");
        assert_eq!(entry(&p).target, p);
    }
    assert_eq!(entry("https://user@Example.com:81/x").name, "example.com");
}
#[test]
fn doppelte_ziele_und_sortieren() {
    let (s, mut g) = (BubbleSettings::default(), BubbleGroup::default());
    assert!(targets::add(&s, &mut g, entry("C:\\Test\\äpp.exe")).unwrap());
    assert!(!targets::add(&s, &mut g, entry(&upper("C:\\Test\\äpp.exe"))).unwrap());
    targets::add(&s, &mut g, entry("https://example.com")).unwrap();
    let (a, b) = (g.items[0].id, g.items[1].id);
    targets::move_to(&mut g, a, 1);
    assert!(g.items[1].id == a);
    targets::move_to(&mut g, a, 0);
    assert!(g.items[0].id == a);
    targets::move_to(&mut g, a, 99);
    assert!(g.items[1].id == a);
    targets::move_to(&mut g, Guid::new(), 0);
    assert!(g.items[0].id == b);
}
#[test]
fn platzierung() {
    let full = PixelRect::new(0., 0., 1920., 1080.);
    assert_eq!(geometry::clamp(3000., -100., 104., 116., full), (1816., 0.));
    assert_eq!(geometry::clamp(-1800., 100., 104., 116., PixelRect::new(-1920., 0., 1920., 1080.)), (-1800., 100.));
    assert_eq!(geometry::nearest(-1800., 100., &[full]).x, 0.);
    assert_eq!(geometry::nearest(2300., -500., &[full, PixelRect::new(1920., -800., 2560., 1440.)]).x, 1920.);
    assert_eq!(geometry::clamp(700., 700., 900., 900., PixelRect::new(0., 0., 640., 480.)), (0., 0.));
    assert_eq!(geometry::flyout(PixelRect::new(900., 900., 100., 100.), 400., 400., full), (750., 680.));
    assert_eq!(geometry::flyout(PixelRect::new(0., 100., 104., 116.), 450., 400., full).0, 0.);
    assert_eq!(geometry::clamp(3800., 2100., 208., 232., PixelRect::new(0., 0., 3840., 2160.)), (3632., 1928.));
    assert_eq!(geometry::flyout(PixelRect::new(800., 500., 100., 100.), 400., 400., full), (650., 350.));
    for (x, y) in [(0., 0.), (1800., 0.), (0., 950.), (1800., 950.)] {
        let p = geometry::flyout(PixelRect::new(x, y, 104., 116.), 450., 400., full);
        assert!(p.0 >= 0. && p.0 + 450. <= 1920. && p.1 >= 0. && p.1 + 400. <= 1080.);
    }
}
#[test]
fn namen() {
    assert!(clean_name("\n") == "Unbenannt" && clean_name(&"a".repeat(100)).len() == 80);
    assert!(targets::needs_friendly_name(&entry(&format!("{DOT}\u{A0}\u{A0}.lnk"))));
    let named = |target: &str, name: &str| AppEntry { target: format!("{DOT}{target}"), name: name.into(), ..Default::default() };
    assert!(targets::needs_friendly_name(&named("\u{A0} \u{A0}.lnk", "Unbenannt")));
    assert!(!targets::needs_friendly_name(&named("\u{A0}.lnk", "Mein Launcher")) && !targets::needs_friendly_name(&named("named.lnk", "Unbenannt")));
}
#[test]
fn zu_grosse_datei_und_viele_speichervorgaenge() {
    let t = Temp::new();
    std::fs::File::create(t.path("large.json")).unwrap().set_len(8 * 1024 * 1024 + 1).unwrap();
    assert!(store::read(&t.path("large.json")).is_err());
    let store = StateStore::new(&t.path("c.json"));
    for _ in 0..100 {
        store.save(&mut sample()).unwrap();
    }
    assert_eq!(count(&t.0), 3);
}
/// Zeichen- und Zahlenformat von System.Text.Json
#[test]
fn json_schreibweise_wie_dotnet() {
    let mut out = String::new();
    json::escape("ä🎮<>&'+\"\\/`\t\u{7f}a", &mut out);
    assert_eq!(out, "\"\\u00E4\\uD83C\\uDFAE\\u003C\\u003E\\u0026\\u0027\\u002B\\u0022\\\\/\\u0060\\t\\u007Fa\"");
    for (v, s) in [(0.35, "0.35"), (116., "116"), (-0., "-0"), (1e15, "1E+15"), (123456789012345., "123456789012345"), (0.0001, "0.0001"), (0.00001, "1E-05"), (1.5e-7, "1.5E-07"), (0.1 + 0.2, "0.30000000000000004")] {
        assert_eq!(json::number(v), s);
    }
    let text = json::write_state(&BubbleState::default());
    assert!(text.starts_with("{\r\n  \"Version\": 6,\r\n  \"Settings\": {\r\n    \"Theme\": \"Light\",") && text.ends_with("  },\r\n  \"Groups\": []\r\n}"));
}

// Erscheinungsbild
#[test]
fn milchglas_und_liquid() {
    let s = store::parse("{\"Version\":6,\"Settings\":{\"WindowOpacity\":0.27},\"Groups\":[]}", "").unwrap().settings;
    assert!(!s.frosted_folders && s.frosted_folder_opacity == 0.55 && s.folder_opacity() == 0.27);
    let mut s = with(|s| (s.opacity, s.window_opacity, s.frosted_folders) = (0.42, 0.27, true)).settings;
    s.set_folder_transparency(80.);
    assert!(s.frosted_folder_opacity == 0.55 && s.opacity == 0.42 && s.window_opacity == 0.27);
    s.frosted_folders = false;
    s.set_folder_transparency(60.);
    s.frosted_folders = true;
    assert!(near(s.window_opacity, 0.4) && s.folder_opacity() == FROSTED_OPACITY);
    s.liquid_glass = true;
    s.window_opacity = 0.27;
    assert!(!s.frosted() && s.folder_opacity() == 0.27);
    s.set_folder_transparency(80.);
    assert!(near(s.window_opacity, 0.2) && s.frosted_folders);
    s.liquid_glass = false;
    assert!(s.frosted() && s.folder_opacity() == FROSTED_OPACITY);
    for (v, e) in [(f64::NAN, 0.55), (3., 1.), (0., 0.)] {
        let mut s = with(|s| s.frosted_folder_opacity = v);
        validate(&mut s).unwrap();
        assert_eq!(s.settings.frosted_folder_opacity, e);
    }
}
#[test]
fn automatisches_schliessen() {
    let d = BubbleSettings::default();
    assert!(!d.auto_close_folders && d.auto_close_seconds == 5);
    for (v, e) in [(0, 1), (999, 120)] {
        let mut s = with(|s| s.auto_close_seconds = v);
        validate(&mut s).unwrap();
        assert_eq!(s.settings.auto_close_seconds, e);
    }
}
#[test]
fn moduspalette() {
    let mut s = with(|s| (s.light_mode_color, s.light_mode_opacity) = (Some("#FFEEDD".into()), 0.4));
    let (light, dark) = (ThemePalette::create(&s.settings, false, None, None), ThemePalette::create(&s.settings, true, None, None));
    assert!(light.control_fill.starts_with("#66") && light.ink == "#000000" && dark.control_fill == "#2C2C30");
    s.settings.light_mode_opacity = f64::NAN;
    s.settings.dark_mode_opacity = -2.;
    validate(&mut s).unwrap();
    assert!(s.settings.light_mode_opacity == 1. && s.settings.dark_mode_opacity == 0.);
    let d = BubbleSettings::default();
    for dark in [false, true] {
        let p = ThemePalette::create(&d, dark, None, None);
        for h in [&p.surface, &p.control_fill, &p.hover_fill, &p.material_basis] {
            let c = ColorValue::parse(h).unwrap();
            assert!(c.r.max(c.g.max(c.b)) - c.r.min(c.g.min(c.b)) <= 4);
        }
    }
    assert_eq!(ThemePalette::create(&d, false, None, None).surface, "#FAFAFA");
    let mut s = with(|s| (s.light_mode_color, s.dark_mode_color) = (Some("12a3f0".into()), Some("invalid".into())));
    validate(&mut s).unwrap();
    assert!(s.settings.light_mode_color.as_deref() == Some("#12A3F0") && s.settings.dark_mode_color.is_none());
}
#[test]
fn lesbarer_text_auf_eigenen_farben() {
    let light = |hex: &str| {
        let c = ColorValue::parse(hex).unwrap();
        let l = |v: u8| {
            let s = v as f64 / 255.;
            if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * l(c.r) + 0.7152 * l(c.g) + 0.0722 * l(c.b)
    };
    for i in 0..216 {
        let c = ColorValue::new((i % 6 * 51) as u8, (i / 6 % 6 * 51) as u8, (i / 36 * 51) as u8);
        let p = ThemePalette::create(&with(|s| s.dark_mode_color = Some(c.hex())).settings, true, None, None);
        for surface in [&p.surface, &p.control_fill, &p.hover_fill] {
            let (a, t) = (light(surface), light(&p.ink));
            assert!((a.max(t) + 0.05) / (a.min(t) + 0.05) >= 4.5);
        }
    }
}
#[test]
fn farben() {
    assert!(ColorValue::normalize("#12a3f0") == "#12A3F0" && ColorValue::parse("#GGGGGG").is_none() && ColorValue::parse("#80FF00FF").is_none());
    for (h, s, v, e) in [(120., 1., 1., "#00FF00"), (240., 1., 1., "#0000FF"), (77., 0., 1., "#FFFFFF"), (77., 0., 0.5, "#808080"), (77., 1., 0., "#000000")] {
        assert_eq!(ColorValue::from_hsv(h, s, v).hex(), e);
    }
    for i in 0..4096u32 {
        let c = ColorValue::new((i % 16 * 17) as u8, (i / 16 % 16 * 17) as u8, (i / 256 * 17) as u8);
        let (h, s, v) = c.to_hsv();
        assert_eq!(ColorValue::from_hsv(h, s, v), c);
    }
}
#[test]
fn umstellung_alter_schemata() {
    let mut s = with(|s| (s.theme, s.columns, s.opacity) = ("System".into(), 4, 0.78));
    s.version = 2;
    validate(&mut s).unwrap();
    assert!(s.version == 6 && s.settings.columns == 3 && s.settings.opacity == 0.35 && s.settings.theme == "Light");
    let mut s = with(|s| (s.theme, s.columns, s.opacity) = ("Dark".into(), 5, 0.5));
    s.version = 2;
    validate(&mut s).unwrap();
    assert!(s.settings.columns == 5 && s.settings.opacity == 0.5 && s.settings.theme == "Dark");

    let mut s = with(|s| (s.bubble_color, s.opacity) = ("#ABCDEF".into(), 0.27));
    s.version = 3;
    s.groups.push(group(|g| (g.color, g.opacity) = (Some("#123456".into()), Some(0.18))));
    validate(&mut s).unwrap();
    assert!(s.settings.window_color == "#ABCDEF" && s.settings.window_opacity == 0.18 && s.settings.opacity == 0.18);
    assert!(s.groups[0].window_color.as_deref() == Some("#123456") && s.groups[0].window_opacity.is_none());

    let mut s = with(|s| s.window_corner_radius = 52.);
    s.version = 4;
    s.groups.push(group(|g| (g.color, g.window_color, g.opacity, g.window_opacity) = (Some("#12AB34".into()), Some("#DEAD00".into()), Some(0.2), Some(0.8))));
    s.groups.push(group(|g| g.window_color = Some("#765432".into())));
    validate(&mut s).unwrap();
    assert!(near(s.settings.corner_roundness, 52. / 396. * 100.) && s.groups[0].window_color.as_deref() == Some("#12AB34") && s.groups[1].color.as_deref() == Some("#765432"));
    assert!(s.settings.opacity == 0.2 && s.settings.window_opacity == 0.8);
    s.settings.corner_roundness = 25.;
    validate(&mut s).unwrap();
    assert!(s.settings.bubble_corner_radius == 19. && s.settings.window_corner_radius == 99.);

    let mut s = BubbleState { version: 5, groups: vec![group(|g| (g.opacity, g.window_opacity) = (Some(0.21), Some(0.73))), group(|g| g.opacity = Some(0.9))], ..Default::default() };
    validate(&mut s).unwrap();
    assert!(s.settings.opacity == 0.21 && s.settings.window_opacity == 0.73 && s.groups.iter().all(|g| g.opacity.is_none()));
}
#[test]
fn grenzen_der_darstellung() {
    let mut s = with(|s| (s.corner_roundness, s.app_corner_radius, s.bubble_corner_radius, s.window_opacity, s.tile_size, s.opacity, s.app_color) = (f64::NAN, 900., -10., f64::INFINITY, 999., 1., "bad".into()));
    validate(&mut s).unwrap();
    let x = &s.settings;
    assert!(x.corner_roundness == 14. && x.app_corner_radius == 8. && near(x.bubble_corner_radius, 10.64) && x.window_opacity == 0.35 && x.tile_size == 160. && x.opacity == 0.95 && x.app_color == "#7B6BFF");
    for (v, e) in [(f64::NAN, 76.), (999., 204.), (-1., 48.)] {
        let mut s = with(|s| s.miniature_size = v);
        validate(&mut s).unwrap();
        assert_eq!(s.settings.miniature_size, e);
    }
    let mut s = with(|s| (s.opacity, s.window_opacity) = (0., -3.));
    validate(&mut s).unwrap();
    assert!(s.settings.opacity == 0. && s.settings.window_opacity == 0.);
}
#[test]
fn farbkopplung() {
    let mut s = with(|s| s.app_color = "#112233".into());
    s.groups = vec![group(|g| g.color = Some("#123456".into())), group(|g| g.color = Some("#987654".into()))];
    let (a, b) = (s.groups[0].id, s.groups[1].id);
    link_colors(&mut s, Some(b), true);
    set_color(&mut s, Part::Bubble, Some(a), "#abcdef");
    s.groups.push(BubbleGroup::default());
    assert!(s.settings.link_bubble_colors && s.settings.app_color == "#112233" && s.groups.iter().all(|g| s.settings.color(Some(g)) == "#ABCDEF"));
    link_colors(&mut s, Some(a), false);
    set_color(&mut s, Part::Bubble, Some(a), "#FFFFFF");
    assert!(s.settings.color(s.group(a)) == "#FFFFFF" && s.settings.color(s.group(b)) == "#ABCDEF");
    s.settings.opacity = 0.17;
    reset_colors(&mut s);
    assert!(s.settings.app_color == "#7B6BFF" && s.settings.bubble_color == "#7B6BFF" && s.groups[0].color.is_none() && s.settings.opacity == 0.17);
}
#[test]
fn ordnergeometrie() {
    let mut s = BubbleSettings::default();
    // Immer drei Reihen, ganz gleich, was darin liegt
    let f = |s: &BubbleSettings| (geometry::folder(s).width, geometry::folder(s).height);
    assert_eq!(f(&s), (396., 394.));
    s.tile_size = 160.;
    assert_eq!(f(&s), (528., 526.));
    assert!(geometry::radius(25., 76., 76.) == 19. && geometry::radius(25., 400., 300.) == 75. && geometry::radius(100., 400., 300.) == 150.);
}
#[test]
fn seiten_und_grenze() {
    let s = |columns, extra_pages| BubbleSettings { columns, extra_pages, ..Default::default() };
    let d = BubbleSettings::default();
    assert!(d.extra_pages == 3 && pages::size(&d) == 9 && pages::limit(&d) == 36, "Vorgabe: erste Seite plus drei weitere");
    assert!(pages::limit(&s(3, 0)) == 9 && pages::limit(&s(5, 3)) == 60 && pages::limit(&s(2, 1)) == 12);
    // Mehr als die Datei aufnimmt, erlaubt keine Einstellung; bis dahin bringt jeder Schritt mehr Platz.
    for columns in 2..=8 {
        let most = pages::most_extra(&s(columns, 0));
        assert!(pages::limit(&s(columns, most)) == 300 && pages::limit(&s(columns, most - 1)) < 300 && most <= 49, "{columns}");
    }
    assert_eq!([0, 1, 9, 10, 18, 19, 36, 37, 300].map(|n| pages::count(n, 9)), [1, 1, 1, 2, 2, 3, 4, 5, 34]);
}
#[test]
fn volle_gruppe_behaelt_alles() {
    let (s, mut g) = (BubbleSettings { extra_pages: 0, ..Default::default() }, BubbleGroup::default());
    let web = |i: usize| entry(&format!("https://example.com/{i}"));
    g.items = (0..40).map(web).collect();
    assert!(!targets::add(&s, &mut g, web(7)).unwrap(), "Schon enthalten ist kein Fehler");
    let e = targets::add(&s, &mut g, web(99)).unwrap_err();
    assert!(e.message.contains('9') && g.items.len() == 40, "{}", e.message);
    let more = BubbleSettings { extra_pages: 4, ..s };
    assert!((40..45).all(|i| targets::add(&more, &mut g, web(i)).unwrap()) && targets::add(&more, &mut g, web(45)).is_err());
}
#[test]
fn alte_datei_ohne_seitenzahl() {
    let t = Temp::new();
    // Schema 6 wie von 26.12.25 geschrieben: dieses und alle späteren Felder fehlen, die Gruppe ist länger als vier Seiten.
    let mut s = sample();
    s.groups[0].items = (0..300).map(|i| entry(&format!("https://example.com/{i}"))).collect();
    let mut text = json::write_state(&s);
    let at = text.find("\"ExtraPages\"").unwrap();
    let (from, to) = (text[..at].rfind(',').unwrap(), at + text[at..].find('}').unwrap());
    let to = text[..to].trim_end().len();
    text.replace_range(from..to, "");
    assert!(!text.contains("ExtraPages"));
    put(&t.path("alt.json"), &text);
    let store = StateStore::new(&t.path("alt.json"));
    let mut read = store.load().unwrap();
    assert!(read.version == 6 && read.settings.extra_pages == 3 && read.groups == s.groups);
    // Auch nach dem Speichern und mit kleinster Grenze fehlt nichts.
    read.settings.extra_pages = -5;
    store.save(&mut read).unwrap();
    let again = store.load().unwrap();
    assert!(again.settings.extra_pages == 0 && again.groups[0].items.len() == 300);
    read.settings.extra_pages = 1000;
    validate(&mut read).unwrap();
    assert_eq!(read.settings.extra_pages, 49);
}
#[test]
fn wischen_oder_herausziehen() {
    use pages::Pull::*;
    let p = pages::pull;
    // Eine Seite: wie bisher zieht jede Richtung sofort heraus, auf leerem Glas passiert nichts.
    assert!(p(5., 5., true, 1) == Wait && p(9., 0., true, 1) == Take && p(0., 9., true, 1) == Take && p(50., 0., false, 1) == Wait);
    // Mehrere: waagerecht wischt, auch über einem Symbol; senkrecht zieht heraus.
    for way in [-1., 1.] {
        assert!(p(way * 7., 0., true, 4) == Wait && p(way * 9., 3., true, 4) == Swipe && p(way * 9., 3., false, 4) == Swipe);
        assert!(p(3., way * 9., true, 4) == Take && p(3., way * 9., false, 4) == Wait && p(way * 8., 8., true, 4) == Swipe);
    }
    let away = |x, y| pages::away(x, y, 396., 394.);
    assert!(!away(200., 200.) && !away(-60., 200.) && !away(460., 200.) && !away(200., -30.) && !away(200., 420.));
    assert!(away(-80., 200.) && away(470., 200.) && away(200., -40.) && away(200., 430.));
}
#[test]
fn seite_nach_dem_loslassen() {
    let l = pages::land;
    assert!(l(1, 0.2, 0., 4) == 1 && l(1, 0.4, 0., 4) == 2 && l(1, -0.4, 0., 4) == 0, "Weg");
    assert!(l(1, 0.1, 2., 4) == 2 && l(1, -0.1, -2., 4) == 0 && l(1, 0.5, -2., 4) == 1, "Schwung, und zurückgeschwungen");
    assert!(l(0, -0.5, -3., 4) == 0 && l(3, 0.5, 3., 4) == 3 && l(0, 0.9, 5., 1) == 0, "An den Enden ist Schluss");
    let d = |at| pages::drag(at, 4);
    assert!(d(0.) == 0. && d(1.4) == 1.4 && d(3.) == 3.);
    assert!(d(-0.5) < 0. && d(-0.5) > -0.3 && d(-1.) < d(-0.5) && d(3.5) > 3. && d(3.5) < 3.3 && d(9.) < 4., "Widerstand");
}
#[test]
fn feder_mit_schwung() {
    let s = Spring::new(0.4, 0.84);
    assert!(near(s.left(-0.6, 3., 0.), -0.6) && s.left(-0.6, 0., 1.5).abs() < 1e-3);
    assert!(near(s.left(-1., 0., 0.13), s.value(0.13) - 1.), "Ohne Anfangsschwung gleich der bekannten Feder");
    let e = 1e-5;
    assert!(((s.left(-0.6, 3., e) - s.left(-0.6, 3., 0.)) / e - 3.).abs() < 0.01, "Die Bewegung geht mit der Geschwindigkeit des Zeigers weiter");
    assert!((1..200).any(|i| s.left(-0.6, 0., i as f64 / 100.) > 0.), "Sie schwingt ein wenig über");
}
#[test]
fn rechenzeit() {
    let mut c = CpuSeries::new(4);
    c.observe(0., 0., 100);
    c.observe(2., 1., 200);
    assert!(near(c.mean, 12.5) && c.active_seconds == 2. && c.working_set == 200);
    let mut c = CpuSeries::new(4);
    for (w, u) in [(0., 0.), (1., 1.), (3., 1.)] {
        c.observe(w, u, 0);
    }
    assert!(near(c.mean, 25. / 3.) && near(c.spread(), 11.785113));
    let mut c = CpuSeries::new(1);
    c.observe(0., 0., 0);
    c.observe(1., 0.1, 0);
    c.pause();
    c.observe(100., 50., 0);
    c.observe(101., 50.1, 0);
    assert!(c.active_seconds == 2. && c.samples == 2 && near(c.mean, 10.));
    let mut c = CpuSeries::new(8);
    for i in 0..=200 {
        c.observe(i as f64, i as f64 * 0.1, 500);
    }
    let mean = c.mean;
    assert!(!c.observe(f64::NAN, 100., 0) && !c.observe(200., 20., 0) && c.history().len() == 90 && c.samples == 200 && c.mean == mean);
}

// Datenordner
fn storage() -> (Temp, String, String, BubbleState) {
    let t = Temp::new();
    let (source, user) = (t.path("portable"), t.path("user"));
    let mut s = BubbleState { groups: vec![group(|g| g.items = vec![entry(&t.path("missing.exe"))])], ..Default::default() };
    StateStore::new(&combine(&source, "groups.json")).save(&mut s).unwrap();
    std::fs::create_dir_all(combine(&source, "shortcuts")).unwrap();
    put(&combine(&source, "shortcuts\\copy.url"), "x");
    put(&combine(&source, "shortcuts\\copy.url.json"), "history");
    (t, source, user, s)
}
fn protected(source: &str, user: &str) -> DataLocation {
    DataLocation::select(source, user, &|p| p != source && is_writable(p)).unwrap()
}
#[test]
fn portable_daten_bleiben() {
    let (_t, source, user, _) = storage();
    let l = DataLocation::select(&source, &user, &is_writable).unwrap();
    l.prepare().unwrap();
    assert!(!l.redirected && l.path == source && !std::path::Path::new(&user).exists());
}
#[test]
fn geschuetzter_speicher_wird_uebernommen_und_nicht_erneut_kopiert() {
    let (_t, source, user, s) = storage();
    let original = text(&combine(&source, "groups.json"));
    let l = protected(&source, &user);
    l.prepare().unwrap();
    let path = combine(&l.path, "groups.json");
    let mut loaded = store::read(&path).unwrap();
    assert!(l.redirected && loaded == s && text(&combine(&source, "groups.json")) == original && text(&combine(&l.path, "shortcuts\\copy.url.json")) == "history");
    loaded.groups.clear();
    StateStore::new(&path).save(&mut loaded).unwrap();
    let again = DataLocation::select(&source, &user, &is_writable).unwrap();
    again.prepare().unwrap();
    assert!(again.redirected && again.path == l.path && store::read(&path).unwrap().groups.is_empty());
    assert_eq!(store::read(&combine(&source, "groups.json")).unwrap().groups.len(), 1);
    let (_u, other, _, _) = storage();
    assert_ne!(protected(&other, &user).path, l.path);
}
#[test]
fn defekte_quelle_wird_nicht_veroeffentlicht_aber_backup_genuegt() {
    let (_t, source, user, _) = storage();
    let path = combine(&source, "groups.json");
    std::fs::copy(&path, combine(&source, "keep")).unwrap();
    put(&path, "broken");
    let l = protected(&source, &user);
    assert!(l.prepare().is_err() && !std::path::Path::new(&l.path).exists() && count(directory(&l.path).unwrap()) == 0);
    std::fs::rename(combine(&source, "keep"), format!("{path}.bak")).unwrap();
    l.prepare().unwrap();
    assert!(StateStore::new(&combine(&l.path, "groups.json")).load().unwrap().groups.len() == 1 && text(&path) == "broken");
}
#[test]
#[allow(clippy::permissions_set_readonly_false)]
fn schreibgeschuetzte_dateien() {
    let (_t, source, user, mut s) = storage();
    let path = combine(&source, "groups.json");
    let lock = |p: &str, on: bool| {
        let mut m = std::fs::metadata(p).unwrap().permissions();
        m.set_readonly(on);
        std::fs::set_permissions(p, m).unwrap();
    };
    let stale = format!("{path}.tmp");
    put(&stale, "stale");
    lock(&stale, true);
    s.groups.clear();
    StateStore::new(&path).save(&mut s).unwrap();
    assert!(store::read(&path).unwrap().groups.is_empty() && text(&stale) == "stale");
    lock(&stale, false);
    lock(&path, true);
    let l = DataLocation::select(&source, &user, &is_writable).unwrap();
    l.prepare().unwrap();
    assert!(l.redirected && is_writable(&l.path));
    lock(&path, false);
}

// Autostart (nur Text, die Registrierung bleibt unberührt)
#[test]
fn autostart_befehl() {
    let (exe, data) = ("C:\\Installed App\\DesktopBubbles.exe", "C:\\User Data");
    let command = startup::command(exe, true, data).unwrap();
    assert_eq!(command, "\"C:\\Installed App\\DesktopBubbles.exe\" --background --data-dir \"C:\\User Data\" --portable");
    let is = |c: &str, e: &str, p: bool, d: &str| startup::matches(Some(c), e, p, d).unwrap();
    assert!(is(&command, exe, true, data));
    assert!(!is(&command, "C:\\Preview\\DesktopBubbles.exe", true, data) && !is(&command, exe, true, "C:\\Preview Data"));
    assert!(!startup::matches(None, exe, true, data).unwrap() && !is(&startup::command(exe, false, data).unwrap(), exe, true, data));
    assert!(is(&format!("  {}  ", startup::command(&upper(exe), true, &upper(data)).unwrap()), exe, true, "C:\\User Data\\"));
    assert!(!is(&upper(&command), exe, true, data));
    assert!(startup::command("DesktopBubbles.exe", true, data).is_err() && startup::command(exe, true, "C:\\x\" --other").is_err());
    assert!(startup::command(exe, true, "D:\\").unwrap().contains("--data-dir \"D:\\\\\" --portable"));
}

/// Byte für Byte gleich wie die vom Original geschriebene Datei. Nur an einer Kopie: DB_KOPIE=Pfad
#[test]
fn echte_konfiguration_bleibt_bytegleich() {
    let Ok(path) = std::env::var("DB_KOPIE") else { return };
    let original = std::fs::read(&path).unwrap();
    let state = store::read(&path).unwrap();
    let mut written = json::write_state(&state);
    // Bis 26.12.25 gab es die Zahl der zusätzlichen Seiten nicht; sie kommt als letztes Feld der Einstellungen dazu.
    if !String::from_utf8_lossy(&original).contains("\"ExtraPages\"") {
        let at = written.find("\"ExtraPages\"").unwrap();
        let (from, to) = (written[..at].rfind(',').unwrap(), at + written[at..].find(['\r', '\n']).unwrap());
        written.replace_range(from..to, "");
    }
    assert!(written.into_bytes() == original, "Abweichung beim Zurückschreiben");
}

/// Führt den Löschbefehl wirklich aus, ohne Adminrechte und nur in einem eigenen Ordner.
#[test]
fn doppelte_mit_anfuehrungszeichen_im_namen_loeschen() {
    use desktopbubbles::duplicates::removal_arguments;
    use std::os::windows::process::CommandExt;
    let dir = std::env::temp_dir().join(format!("DesktopBubbles-zeichen-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut names = vec!["Normal.lnk".to_string(), "[a] $env b`c.lnk".into()];
    for q in ['\'', '\u{2018}', '\u{2019}', '\u{201A}', '\u{201B}'] {
        names.push(format!("Baldur{q}s Gate.lnk"));
        names.push(format!("A{q}{q}B{q}.lnk"));
        // Der Rest des Namens darf nie als Befehl laufen.
        names.push(format!("x{q};New-Item FREMD;{q}.lnk"));
        names.push(format!("x{q};New-Item FREMD;#.lnk"));
    }
    let paths: Vec<String> = names.iter().map(|n| dir.join(n).to_string_lossy().into_owned()).collect();
    for p in &paths {
        std::fs::write(p, "x").unwrap();
    }
    std::fs::write(dir.join("Bleibt.lnk"), "x").unwrap();
    let list: Vec<&str> = paths.iter().map(String::as_str).collect();
    // Erst jede Datei für sich, zuletzt der Rest gemeinsam
    let run = |list: &[&str]| std::process::Command::new("powershell.exe").current_dir(&dir).raw_arg(removal_arguments(list)).output().unwrap();
    let (single, rest): (Vec<&str>, Vec<&str>) = list.iter().partition(|p| p.contains('#'));
    for p in single {
        assert!(run(&[p]).status.success(), "{p}");
    }
    let done = run(&rest);
    let left: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert!(done.status.success() && left == ["Bleibt.lnk"], "{left:?} {}", String::from_utf8_lossy(&done.stderr));
    std::fs::remove_dir_all(&dir).unwrap();
}
#[test]
fn verdraengte_symbole_kommen_zurueck() {
    let spot = |p: &str, x: i32, y: i32| Spot { path: p.into(), x, y };
    let home = |p: &str, x: i32, y: i32| Stray { home: spot(p, x, y), now: None };
    let cell = (116, 102);
    let run = |wanted: &[Stray], live: &[Spot]| icons::moves(wanted, live, cell);
    // Eine ganze Spalte ist nachgerutscht: Von oben nach unten wird jeweils der nächste Platz frei.
    let wanted = [home("A", 32, 410), home("B", 32, 308), home("C", 32, 2), home("D", 32, 512)];
    let live = [spot("a", 32, 512), spot("B", 32, 410), spot("C", 32, 2), spot("D", 32, 614)];
    assert_eq!(run(&wanted, &live), [spot("B", 32, 308), spot("A", 32, 410), spot("D", 32, 512)]);
    // Liegt noch etwas Fremdes auf dem Platz, wartet das Symbol, statt es zu verdrängen.
    let mut busy = live.to_vec();
    busy.push(spot("Geparkt", 40, 300));
    assert!(run(&wanted, &busy).is_empty() && icons::strays(&wanted, &busy).len() == 3);
    // Vertauscht: Eines macht den Anfang, danach ist der andere Platz frei.
    let swapped = [spot("A", 32, 308), spot("B", 32, 410)];
    assert_eq!(run(&wanted[..2], &swapped), [spot("A", 32, 410), spot("B", 32, 308)]);
    // Frei angeordnete Symbole, die sich schon vorher überlappten, stören einander nicht.
    let close = [home("A", 0, 0), home("B", 20, 20)];
    assert_eq!(run(&close, &[spot("A", 0, 0), spot("B", 300, 0)]), [spot("B", 20, 20)]);
    // Alles richtig oder verschwunden: nichts zu tun
    assert!(run(&wanted, &[spot("A", 32, 410)]).is_empty() && run(&wanted, &[]).is_empty());
    // Vom Nutzer inzwischen bewegt: bleibt liegen
    let seen = Stray { now: Some((32, 512)), ..home("A", 32, 410) };
    assert!(run(std::slice::from_ref(&seen), &[spot("A", 700, 2)]).is_empty());
    assert_eq!(run(&[seen], &[spot("A", 32, 512)]), [spot("A", 32, 410)]);
}
#[test]
fn gemerkte_symbolplaetze_in_datei() {
    let f = Temp::new();
    let path = f.path("desktop-icons.json");
    let list = vec![
        Stray { home: Spot { path: "C:\\Test\\Übersicht \"1\".lnk".into(), x: -1200, y: 2 }, now: Some((5, -6)) },
        Stray { home: Spot { path: "::{645FF040-5081-101B-9F08-00AA002F954E}".into(), x: 3, y: 4 }, now: None },
    ];
    desktopbubbles::infra::icons::write(&path, &list).unwrap();
    assert_eq!(desktopbubbles::infra::icons::read(&path).unwrap(), list);
    // Ein alter Stand des Installers gilt nicht mehr: Bis dahin kann der Nutzer umgeräumt haben.
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    std::fs::File::options().write(true).open(&path).unwrap().set_modified(old).unwrap();
    assert_eq!(desktopbubbles::infra::icons::read(&path).unwrap(), list[..1]);
    std::fs::write(&path, "{\"Version\":2}").unwrap();
    assert!(desktopbubbles::infra::icons::read(&path).is_err());
}

// ---- Bubble und Ordner verbinden
const OWN: Style = Style { glass: 0.85, liquid: false, strength: 0.2, roundness: 9. };
/// Getrennter Stand: Der Ordner hat überall eigene Werte.
fn apart() -> BubbleState {
    let mut s = with(|s| {
        (s.glass, s.liquid_glass, s.liquid_strength, s.corner_roundness) = (0.45, true, 0.7, 30.);
        (s.opacity, s.window_opacity, s.folder_style) = (0.2, 0.6, Some(OWN));
        (s.bubble_color, s.window_color) = ("#111111".into(), "#222222".into());
    });
    s.groups = vec![group(|g| (g.color, g.window_color) = (Some("#AA0000".into()), Some("#00AA00".into()))), group(|_| {})];
    s
}
#[test]
fn getrennt_aendert_nur_ein_teil() {
    let mut s = apart();
    let id = s.groups[0].id;
    s.settings.restyle(Part::Folder, |x| x.roundness = 12.);
    s.settings.restyle(Part::Bubble, |x| x.glass = 0.5);
    s.settings.set_transparency(Part::Folder, 10.);
    s.settings.set_size(Part::Bubble, 100.);
    set_color(&mut s, Part::Folder, Some(id), "#0000FF");
    let x = &s.settings;
    assert_eq!(x.style(Part::Folder), Style { roundness: 12., ..OWN });
    assert!(x.style(Part::Bubble) == Style { glass: 0.5, liquid: true, strength: 0.7, roundness: 30. } && x.opacity == 0.2 && near(x.window_opacity, 0.9));
    assert!(x.miniature_size == 100. && x.tile_size == 116.);
    assert!(x.color_of(Part::Bubble, s.groups.first()) == "#AA0000" && x.color_of(Part::Folder, s.groups.first()) == "#0000FF" && x.color_of(Part::Folder, s.groups.get(1)) == "#222222");
}
#[test]
fn verbinden_nimmt_die_werte_des_ausgewaehlten_teils() {
    for from in [Part::Bubble, Part::Folder] {
        let mut s = apart();
        let (style, opacity, sizes) = (s.settings.style(from), s.settings.opacity_of(from), (s.settings.miniature_size, s.settings.tile_size));
        let colors: Vec<_> = s.groups.iter().map(|g| s.settings.color_of(from, Some(g))).collect();
        connect(&mut s, from);
        let check = |s: &BubbleState| {
            for part in [Part::Bubble, Part::Folder] {
                assert!(s.settings.style(part) == style && s.settings.opacity_of(part) == opacity, "{from:?} {part:?}");
                assert_eq!(s.groups.iter().map(|g| s.settings.color_of(part, Some(g))).collect::<Vec<_>>(), colors, "{from:?} {part:?}");
            }
            assert_eq!((s.settings.miniature_size, s.settings.tile_size), sizes, "Verbinden ändert keine Größe");
        };
        check(&s);
        // Trennen ändert nichts am Aussehen, auch nicht nach dem Speichern.
        disconnect(&mut s);
        check(&s);
        validate(&mut s).unwrap();
        check(&s);
        assert!(!s.settings.link_folder && s.settings.folder_style.is_some());
    }
}
#[test]
fn verbunden_gilt_jede_aenderung_fuer_beide() {
    let mut s = apart();
    let id = s.groups[1].id;
    connect(&mut s, Part::Bubble);
    s.settings.restyle(Part::Folder, |x| (x.liquid, x.roundness) = (false, 41.));
    s.settings.set_transparency(Part::Folder, 25.);
    set_color(&mut s, Part::Folder, Some(id), "#ABCDEF");
    let x = &s.settings;
    assert!(x.style(Part::Bubble) == x.style(Part::Folder) && x.corner_roundness == 41. && !x.liquid_glass && x.opacity == 0.75 && x.window_opacity == 0.75);
    assert!([Part::Bubble, Part::Folder].iter().all(|p| x.color_of(*p, s.groups.get(1)) == "#ABCDEF"));
    // Größen wachsen im gleichen Verhältnis, und keine verlässt ihre Grenzen.
    for part in [Part::Bubble, Part::Folder] {
        let k = s.settings.tile_size / s.settings.miniature_size;
        for size in [0., 60., 90., 130., 500.] {
            s.settings.set_size(part, size);
            let x = &s.settings;
            assert!(near(x.tile_size / x.miniature_size, k) && (SIZES.0..=SIZES.1).contains(&x.miniature_size) && (TILES.0..=TILES.1).contains(&x.tile_size), "{part:?} {size}: {} {}", x.miniature_size, x.tile_size);
        }
    }
}
#[test]
fn eigene_groesse_einer_bubble() {
    let mut s = BubbleState { groups: vec![group(|_| ()), group(|g| g.size = Some(180.)), group(|g| g.size = Some(f64::NAN)), group(|g| g.size = Some(900.))], ..Default::default() };
    s.settings.miniature_size = 90.;
    s.settings.corner_roundness = 20.;
    validate(&mut s).unwrap();
    let sizes = |s: &BubbleState| s.groups.iter().map(|g| s.settings.size_of(Some(g))).collect::<Vec<_>>();
    assert_eq!(sizes(&s), [90., 180., 90., 204.]);
    assert!(s.settings.size_of(None) == 90. && near(geometry::bubble_radius(&s.settings, s.groups.get(1)), 36.) && near(geometry::bubble_radius(&s.settings, s.groups.first()), 18.));
    // Die Kette koppelt nur die allgemeinen Größen.
    connect(&mut s, Part::Bubble);
    s.settings.set_size(Part::Folder, 130.);
    assert!(s.settings.miniature_size > 90. && s.groups[1].size == Some(180.));
    disconnect(&mut s);
    assert_eq!(s.groups[1].size, Some(180.));
    s.groups[1].set_size(20.);
    assert_eq!(s.groups[1].size, Some(SIZES.0));
    s.groups[1].set_size(166.);
    // Datei: nur eigene Größen stehen darin, und sie kommen genauso zurück.
    let t = Temp::new();
    let store = StateStore::new(&t.path("groessen.json"));
    store.save(&mut s).unwrap();
    let text = std::fs::read_to_string(t.path("groessen.json")).unwrap();
    assert_eq!(text.matches("\"MiniatureSize\"").count(), 1 + 3, "{text}");
    assert_eq!(store.load().unwrap(), s);
}
#[test]
fn symbole_kommen_aus_der_passenden_stufe() {
    use desktopbubbles::win::gfx::{Icon, Pixels};
    use desktopbubbles::win::shell;
    let icon = Icon::new(Pixels::new(256, 256));
    for (drawn, step) in [(300., 256), (129., 256), (100., 256), (85., 128), (47., 128), (42., 64), (26., 64), (12., 32), (3., 16)] {
        assert_eq!(icon.step(drawn).width, step, "{drawn}");
    }
    // Nie aus einer kleineren Vorlage, solange eine größere da ist
    assert!(shell::icon_edge(47.) == 128 && shell::icon_edge(128.) == 128 && shell::icon_edge(129.) == 256);
    // Ein feines Schachbrett bleibt beim Verkleinern gleichmäßig grau, statt zu flimmern.
    let mut p = Pixels::new(128, 128);
    for (i, v) in p.data.chunks_exact_mut(4).enumerate() {
        v.copy_from_slice(&[if (i % 128 + i / 128) % 2 == 0 { 255 } else { 0 }; 4]);
    }
    let icon = Icon::new(p);
    assert!(icon.step(26.).data.iter().all(|v| (127..=128).contains(v)));
}
#[test]
fn alte_dateien_behalten_ihr_aussehen() {
    // Ohne die neuen Felder: getrennt, der Ordner sieht aus wie bisher. Erst die erste Änderung gibt ihm eigene Werte.
    let t = Temp::new();
    let path = t.path("alt.json");
    std::fs::write(&path, r##"{"Version":6,"Settings":{"BubbleColor":"#AEFFB3","Glass":0.45,"LiquidGlass":true,"LiquidStrength":0.77,"CornerRoundness":24,"Opacity":0.47,"WindowOpacity":0.63},"Groups":[]}"##).unwrap();
    let mut s = StateStore::new(&path).load().unwrap();
    let old = s.settings.style(Part::Bubble);
    assert!(!s.settings.link_folder && s.settings.folder_style.is_none() && s.settings.style(Part::Folder) == old && old.liquid && old.roundness == 24.);
    assert!(s.settings.opacity == 0.47 && s.settings.window_opacity == 0.63 && s.settings.color_of(Part::Folder, None) == "#AEFFB3");
    s.settings.restyle(Part::Bubble, |x| x.roundness = 50.);
    set_color(&mut s, Part::Bubble, None, "#000000");
    assert!(s.settings.style(Part::Folder) == old && s.settings.color_of(Part::Folder, None) == "#AEFFB3" && s.settings.color_of(Part::Bubble, None) == "#000000");
    // Ein neuer Stand beginnt verbunden.
    assert!(StateStore::new(&t.path("neu.json")).load().unwrap().settings.link_folder);
}
#[test]
fn verbindung_uebersteht_das_speichern() {
    let t = Temp::new();
    let store = StateStore::new(&t.path("v.json"));
    let mut s = apart();
    store.save(&mut s).unwrap();
    let back = store.load().unwrap();
    assert!(back == s && back.settings.folder_style == Some(OWN) && back.groups[0].window_color.as_deref() == Some("#00AA00"));
    connect(&mut s, Part::Folder);
    store.save(&mut s).unwrap();
    let back = store.load().unwrap();
    assert!(back == s && back.settings.link_folder && back.settings.folder_style.is_none());
    // Unsinnige Werte aus der Datei landen in ihren Grenzen; verbunden zählt nur die Bubble.
    let mut s = with(|s| s.folder_style = Some(Style { glass: 9., liquid: true, strength: f64::NAN, roundness: -4. }));
    validate(&mut s).unwrap();
    assert_eq!(s.settings.folder_style, Some(Style { glass: 1., liquid: true, strength: s.settings.liquid_strength, roundness: 0. }));
    let mut s = with(|s| (s.link_folder, s.folder_style, s.opacity, s.window_opacity) = (true, Some(OWN), 0.3, 0.8));
    validate(&mut s).unwrap();
    assert!(s.settings.folder_style.is_none() && s.settings.window_opacity == 0.3);
}
