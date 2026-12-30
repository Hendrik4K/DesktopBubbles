//! `desktop-icons.json`: Symbole, die nach dem nächsten Start an ihren Platz zurück sollen.
use super::files;
use crate::core::icons::{Spot, Stray};
use crate::core::{Fault, Res};
use serde_json::{Value, json};
use std::time::Duration;

pub const FILE: &str = "desktop-icons.json";
/// Hat der Installer die Plätze gemerkt, fehlt die Lage nach dem Beenden der alten App. Dann zählt nur ein frischer Stand.
const FRESH: Duration = Duration::from_secs(600);

pub fn write(path: &str, list: &[Stray]) -> Res<()> {
    let icon = |s: &Stray| json!({ "Path": s.home.path, "X": s.home.x, "Y": s.home.y, "NowX": s.now.map(|n| n.0), "NowY": s.now.map(|n| n.1) });
    files::write(path, json!({ "Version": 1, "Icons": list.iter().map(icon).collect::<Vec<_>>() }).to_string().as_bytes(), false)
}
pub fn read(path: &str) -> Res<Vec<Stray>> {
    if files::length(path)? > 4 * 1024 * 1024 {
        return Err(Fault::io("desktop-icons.json ist zu groß."));
    }
    let fresh = std::fs::metadata(path)?.modified()?.elapsed().is_ok_and(|age| age < FRESH);
    let root: Value = serde_json::from_slice(&std::fs::read(path)?).map_err(|e| Fault::io(e.to_string()))?;
    if root["Version"] != 1 {
        return Err(Fault::io("desktop-icons.json hat eine unbekannte Version."));
    }
    let icon = |v: &Value| {
        let n = |k: &str| v[k].as_i64().and_then(|n| i32::try_from(n).ok());
        Some(Stray { home: Spot { path: v["Path"].as_str()?.into(), x: n("X")?, y: n("Y")? }, now: n("NowX").zip(n("NowY")) })
    };
    let list = root["Icons"].as_array().map(|a| a.iter().filter_map(icon).collect::<Vec<_>>()).unwrap_or_default();
    Ok(list.into_iter().filter(|s| fresh || s.now.is_some()).collect())
}
