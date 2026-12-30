//! Plätze der Desktop-Symbole. Legt die App beim Beenden viele Verknüpfungen auf den Desktop zurück, verdrängt Explorer
//! damit andere Symbole. Hier steht, welches davon wieder wohin gehört.
use super::text::eq_ic;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spot {
    pub path: String,
    pub x: i32,
    pub y: i32,
}
/// Ein Symbol und sein Platz. `now` ist die Lage, in der es zuletzt gesehen wurde: Liegt es inzwischen woanders,
/// hat es jemand bewegt, und es bleibt dort. Ohne `now` gilt der Platz in jedem Fall.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stray {
    pub home: Spot,
    pub now: Option<(i32, i32)>,
}
/// Symbole, die nicht an ihrem Platz liegen und die niemand bewegt hat, samt heutiger Lage
pub fn strays(wanted: &[Stray], live: &[Spot]) -> Vec<Stray> {
    let lost = |w: &Stray| {
        let l = live.iter().find(|l| eq_ic(&l.path, &w.home.path))?;
        let at = (l.x, l.y);
        (at != (w.home.x, w.home.y) && w.now.is_none_or(|n| n == at)).then(|| Stray { home: w.home.clone(), now: Some(at) })
    };
    wanted.iter().filter_map(lost).collect()
}
/// Die Züge in ihrer Reihenfolge: Jedes Symbol kommt erst zurück, wenn sein Platz frei ist. `cell` ist der Rasterabstand.
/// Haben verdrängte Symbole ihre Plätze getauscht, macht eines den Anfang; auf ein fremdes rückt keines.
pub fn moves(wanted: &[Stray], live: &[Spot], cell: (i32, i32)) -> Vec<Spot> {
    let homes: Vec<&Spot> = wanted.iter().map(|w| &w.home).collect();
    let at_home = |l: &Spot| homes.iter().any(|h| eq_ic(&h.path, &l.path) && (h.x, h.y) == (l.x, l.y));
    let near = |a: &Spot, b: &Spot| (a.x - b.x).abs() < (cell.0 / 2).max(8) && (a.y - b.y).abs() < (cell.1 / 2).max(8);
    let (mut live, mut left, mut out) = (live.to_vec(), strays(wanted, live), vec![]);
    // Wer schon richtig liegt, darf einem Nachbarn so nah sein wie vorher auch.
    let blocks = |l: &Spot, w: &Stray| !eq_ic(&l.path, &w.home.path) && near(l, &w.home) && !at_home(l);
    // Wessen Platz etwas belegt, das selbst nicht wegkann, der wartet ganz.
    while let Some(i) = left.iter().position(|w| live.iter().any(|l| blocks(l, w) && !left.iter().any(|o| eq_ic(&o.home.path, &l.path)))) {
        left.remove(i);
    }
    while !left.is_empty() {
        let home = left.remove(left.iter().position(|w| !live.iter().any(|l| blocks(l, w))).unwrap_or(0)).home;
        if let Some(l) = live.iter_mut().find(|l| eq_ic(&l.path, &home.path)) {
            *l = home.clone();
        }
        out.push(home);
    }
    out
}
