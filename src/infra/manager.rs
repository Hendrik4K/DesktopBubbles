//! Abläufe mit Verknüpfungen: erst den Zustand sichern, dann Originale entfernen; bei Fehlern alles zurück.
use super::vault::{ParkedShortcut, ShortcutVault};
use crate::core::loc::t;
use crate::core::model::{AppEntry, BubbleState, Guid};
use crate::core::text::eq_ic;
use crate::core::{Fault, Kind, Res, pages, targets};
use std::rc::Rc;

pub type Persist = Box<dyn Fn(&mut BubbleState) -> Res<()>>;
pub struct ShortcutManager {
    pub vault: Rc<ShortcutVault>,
    persist: Persist,
}
/// Eindeutige Stelle eines Eintrags
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct At {
    pub group: Guid,
    pub entry: Guid,
}
fn unknown_group() -> Fault {
    Fault::operation(t("Unbekannte Gruppe.", "Unknown group."))
}
fn managed(state: &BubbleState) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for e in state.entries() {
        if targets::is_managed(&e.target) && !out.contains(&e.target) {
            out.push(e.target.clone());
        }
    }
    out
}
fn group_index(state: &BubbleState, id: Guid) -> Option<usize> {
    state.groups.iter().position(|g| g.id == id)
}

impl ShortcutManager {
    pub fn new(vault: Rc<ShortcutVault>, persist: Persist) -> Self {
        Self { vault, persist }
    }
    pub fn resolve(&self, target: &str) -> Res<String> {
        self.vault.resolve(target)
    }
    /// Speichert; schlägt es fehl, kommt der Stand von vorher zurück.
    fn commit(&self, state: &mut BubbleState, before: BubbleState) -> Res<()> {
        (self.persist)(state).inspect_err(|_| *state = before)
    }
    pub fn add(&self, state: &mut BubbleState, group: Guid, source: &str, force: bool) -> Res<Option<String>> {
        let g = group_index(state, group).ok_or_else(unknown_group)?;
        let mut entry = targets::create(source, None)?;
        let source = entry.target.clone();
        let existing = self.vault.find_by_source(&source)?;
        let old = state.groups[g].items.iter().any(|e| eq_ic(&e.target, &source) || existing.as_deref() == Some(e.target.as_str()));
        if old && !force {
            return Ok(None);
        }
        // Vor der Kopie und lange vor dem Entfernen des Originals
        if !old && state.groups[g].items.len() >= pages::limit(&state.settings) {
            return Err(pages::full(&state.settings));
        }
        let prepared = self.vault.prepare(&source, state.settings.move_desktop_shortcuts || force)?;
        entry.target = prepared.target.clone();
        let before = state.clone();
        for e in state.groups.iter_mut().flat_map(|g| &mut g.items).filter(|e| eq_ic(&e.target, &source)) {
            e.target = entry.target.clone();
        }
        if !old {
            state.groups[g].items.push(entry);
        }
        self.commit(state, before)?;
        match self.vault.complete(&prepared) {
            Ok(()) => Ok(None),
            Err(e) if e.is_storage() || e.kind == Kind::InvalidOperation => Ok(Some(t("In der Bubble gespeichert; das Desktop-Original bleibt erhalten: ", "Saved in the bubble; the desktop original stays: ") + &e.message)),
            Err(e) => Err(e),
        }
    }
    pub fn remove(&self, state: &mut BubbleState, at: At) -> Res<()> {
        let Some(entry) = state.group(at.group).and_then(|g| g.entry(at.entry)).cloned() else { return Ok(()) };
        if state.entries().filter(|e| e.target == entry.target).count() == 1 {
            self.vault.restore(&entry.target)?;
        }
        self.take(state, at)
    }
    fn take(&self, state: &mut BubbleState, at: At) -> Res<()> {
        let before = state.clone();
        if let Some(g) = state.group_mut(at.group) {
            g.items.retain(|e| e.id != at.entry);
        }
        self.commit(state, before)
    }
    /// Entfernt nur den Eintrag; Ziel und Wiederherstellungsdaten bleiben unberührt.
    pub fn remove_from_group(&self, state: &mut BubbleState, at: At) -> Res<()> {
        let g = state.group(at.group).ok_or_else(unknown_group)?;
        if g.entry(at.entry).is_none() {
            return Ok(());
        }
        self.take(state, at)
    }
    pub fn remove_group(&self, state: &mut BubbleState, group: Guid) -> Res<()> {
        let Some(index) = group_index(state, group) else { return Ok(()) };
        let mut seen: Vec<&str> = vec![];
        for e in &state.groups[index].items {
            if seen.contains(&e.target.as_str()) {
                continue;
            }
            seen.push(&e.target);
            if !state.groups.iter().filter(|g| g.id != group).flat_map(|g| &g.items).any(|o| o.target == e.target) {
                self.vault.restore(&e.target)?;
            }
        }
        let before = state.clone();
        state.groups.remove(index);
        self.commit(state, before)
    }
    pub fn swap(&self, state: &mut BubbleState, group: Guid, first: Guid, second: Guid) -> Res<()> {
        let gone = || Fault::operation(t("Die Einträge gehören nicht mehr zu dieser Gruppe.", "The entries no longer belong to this group."));
        let before = state.clone();
        let g = state.group_mut(group).ok_or_else(gone)?;
        let (a, b) = g.index_of(first).zip(g.index_of(second)).ok_or_else(gone)?;
        if a == b {
            return Ok(());
        }
        g.items.swap(a, b);
        self.commit(state, before)
    }
    pub fn transfer(&self, state: &mut BubbleState, at: At, destination: Guid, index: Option<usize>) -> Res<()> {
        let gone = || Fault::operation(t("Der gezogene Eintrag ist nicht mehr vorhanden.", "The dragged entry no longer exists."));
        let source = group_index(state, at.group).ok_or_else(gone)?;
        let target = group_index(state, destination).ok_or_else(gone)?;
        let entry: AppEntry = state.groups[source].entry(at.entry).cloned().ok_or_else(gone)?;
        let before = state.clone();
        let limit = pages::limit(&state.settings);
        if source == target {
            let last = state.groups[source].items.len() - 1;
            targets::move_to(&mut state.groups[source], at.entry, index.unwrap_or(last));
        } else {
            let d = &mut state.groups[target];
            if !d.items.iter().any(|e| eq_ic(&e.target, &entry.target)) {
                if d.items.len() >= limit {
                    return Err(pages::full(&state.settings));
                }
                let i = index.unwrap_or(d.items.len()).min(d.items.len());
                d.items.insert(i, entry);
            }
            state.groups[source].items.retain(|e| e.id != at.entry);
        }
        self.commit(state, before)
    }
    pub fn complete_export(&self, state: &mut BubbleState, at: At, confirmed: bool) -> Res<bool> {
        let Some(target) = state.group(at.group).and_then(|g| g.entry(at.entry)).map(|e| e.target.clone()).filter(|_| confirmed) else { return Ok(false) };
        self.take(state, at)?;
        if !state.entries().any(|e| e.target == target) {
            self.vault.confirm_export(&target)?;
        }
        Ok(true)
    }
    pub fn recover(&self, state: &BubbleState) -> Vec<String> {
        self.vault.recover(&managed(state))
    }
    pub fn park(&self, state: &BubbleState, notice: &mut dyn FnMut(String)) -> Res<Vec<ParkedShortcut>> {
        let mut parked = vec![];
        for target in managed(state) {
            match self.vault.park(&target) {
                Ok(p) => parked.extend(p),
                Err(e) if e.is_storage() => notice(format!("{}{target} · {e}", t("Verknüpfung bleibt in der Bubble: ", "The shortcut stays in the bubble: "))),
                Err(e) => return Err(e),
            }
        }
        Ok(parked)
    }
    pub fn unpark(&self, state: &BubbleState) -> Res<Vec<String>> {
        let mut notices = vec![];
        for target in managed(state) {
            match self.vault.unpark(&target) {
                Ok(n) => notices.extend(n),
                Err(e) if e.is_storage() => notices.push(format!("{}{target} · {e}", t("Desktop-Verknüpfung bleibt zusätzlich auf dem Desktop: ", "The desktop shortcut also stays on the desktop: "))),
                Err(e) => return Err(e),
            }
        }
        Ok(notices)
    }
    /// Eine von einem Update neu angelegte Desktop-Verknüpfung ersetzt die Kopie der Bubble.
    pub fn absorb(&self, state: &mut BubbleState, source: &str, entries: &[At]) -> Res<bool> {
        if entries.is_empty() || self.vault.placed_by_request(source)? {
            return Ok(false);
        }
        let prepared = self.vault.prepare(source, true)?;
        if !prepared.remove_original {
            return Ok(false);
        }
        let before = state.clone();
        let mut olds: Vec<String> = vec![];
        for at in entries {
            if let Some(e) = state.group_mut(at.group).and_then(|g| g.items.iter_mut().find(|e| e.id == at.entry)) {
                if !olds.contains(&e.target) {
                    olds.push(e.target.clone());
                }
                e.target = prepared.target.clone();
            }
        }
        self.commit(state, before)?;
        for old in olds {
            if old != prepared.target && targets::is_managed(&old) && !state.entries().any(|e| e.target == old) {
                self.vault.supersede(&old, &prepared.target)?;
            }
        }
        self.vault.complete(&prepared)?;
        Ok(true)
    }
}
