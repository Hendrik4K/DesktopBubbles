//! Seiten im geöffneten Ordner: Aufteilung, Grenze für neue Einträge und die Regel für Wischen gegen Herausziehen.
use super::fault::Fault;
use super::loc::t;
use super::model::BubbleSettings;

/// Reihen einer vollen Seite
pub const ROWS: usize = 3;
/// Mehr Einträge nimmt die Konfigurationsdatei je Gruppe nicht an.
pub const MOST: usize = 300;

/// Plätze auf einer Seite
pub fn size(s: &BubbleSettings) -> usize {
    s.columns.clamp(2, 8) as usize * ROWS
}
/// So viele Einträge darf eine Bubble bekommen. Was schon mehr hat, behält und zeigt alles.
pub fn limit(s: &BubbleSettings) -> usize {
    (size(s) * (1 + s.extra_pages.max(0) as usize)).min(MOST)
}
/// Ab hier bringt eine weitere zusätzliche Seite keinen Platz mehr.
pub fn most_extra(s: &BubbleSettings) -> i32 {
    MOST.div_ceil(size(s)) as i32 - 1
}
pub fn count(entries: usize, per_page: usize) -> usize {
    entries.div_ceil(per_page.max(1)).max(1)
}
/// Meldung, wenn kein Platz mehr ist; bis dahin wurde nichts verändert.
pub fn full(s: &BubbleSettings) -> Fault {
    let limit = limit(s);
    Fault::operation(if limit >= MOST {
        crate::tr!("Die Bubble ist voll: Mehr als {} Symbole passen nicht hinein.\nWas keinen Platz hatte, liegt unverändert dort, wo es war.", "The bubble is full: it cannot hold more than {} icons.\nAnything that did not fit is still where it was.", limit)
    } else {
        crate::tr!(
            "Die Bubble ist voll: {} Symbole sind erlaubt.\nWas keinen Platz hatte, liegt unverändert dort, wo es war.\n\nMehr Platz: Einstellungen (Zahnrad) → „Zusätzliche Seiten im Ordner“ erhöhen.",
            "The bubble is full: {} icons are allowed.\nAnything that did not fit is still where it was.\n\nFor more room: Settings (gear) → raise “Extra pages in the folder”.",
            limit
        )
    })
}
/// „Seite 2 von 4“
pub fn name(page: usize, pages: usize) -> String {
    crate::tr!("Seite {} von {}", "Page {} of {}", page + 1, pages)
}
pub fn current(page: usize, pages: usize) -> String {
    name(page, pages) + &t(" · wird angezeigt", " · shown now")
}

// ---------------------------------------------------------------- Wischen
/// Ab diesem Weg ist es kein Klick mehr.
pub const SLOP: f64 = 8.;
/// So weit neben dem Ordner löst sich ein Symbol aus dem Wischen. Seitlich mehr, weil man dorthin ausschwingt.
pub const AWAY: (f64, f64) = (72., 32.);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pull {
    /// Noch ein Klick oder der Anfang des Haltens
    Wait,
    Swipe,
    /// Symbol aus dem Ordner ziehen
    Take,
}
/// Was der Weg seit dem Drücken bedeutet. Mit einer Seite zieht jede Richtung das Symbol heraus.
pub fn pull(dx: f64, dy: f64, icon: bool, pages: usize) -> Pull {
    if dx.hypot(dy) < SLOP {
        Pull::Wait
    } else if pages > 1 && dx.abs() >= dy.abs() {
        Pull::Swipe
    } else if icon {
        Pull::Take
    } else {
        Pull::Wait
    }
}
/// Hat der Zeiger den Ordner beim Wischen deutlich verlassen?
pub fn away(x: f64, y: f64, width: f64, height: f64) -> bool {
    x < -AWAY.0 || x > width + AWAY.0 || y < -AWAY.1 || y > height + AWAY.1
}
/// Lage beim Wischen in Seiten: folgt dem Zeiger, an beiden Enden mit wachsendem Widerstand.
pub fn drag(at: f64, pages: usize) -> f64 {
    let end = pages.saturating_sub(1) as f64;
    let give = |over: f64| 1. - 1. / (over * 0.55 + 1.);
    if at < 0. {
        -give(-at)
    } else if at > end {
        end + give(at - end)
    } else {
        at
    }
}
/// Seite nach dem Loslassen: ein Drittel Weg oder ein kurzer Schwung blättert, Zurückschwingen bleibt.
/// `moved` in Seiten, `speed` in Seiten je Sekunde.
pub fn land(page: usize, moved: f64, speed: f64, pages: usize) -> usize {
    let way = if speed.abs() >= 0.9 {
        if speed * moved > 0. { speed.signum() } else { 0. }
    } else if moved.abs() >= 0.33 {
        moved.signum()
    } else {
        0.
    };
    (page as f64 + way).clamp(0., pages.saturating_sub(1) as f64) as usize
}
