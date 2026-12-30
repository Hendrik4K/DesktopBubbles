//! DesktopBubbles: gemeinsamer Zustand, Bubbles, Ordner und alle Befehle.
use crate::core::loc::{self, t};
use crate::core::targets::{self, is_managed};
use crate::core::text::{combine, eq_ic, extension, stem};
use crate::core::{AppEntry, BubbleGroup, BubbleState, Fault, Guid, Part, Res};
use crate::duplicates::{Duplicates, removal_arguments};
use crate::infra::manager::{At, ShortcutManager};
use crate::infra::vault::ShortcutVault;
use crate::core::icons::Stray;
use crate::infra::{bundle, files, icons, log, store};
use crate::ui::ask::ask;
use crate::ui::bubble::Bubble;
use crate::ui::flyout::Flyout;
use crate::ui::look::{self, now};
use crate::ui::settings::Settings;
use crate::ui::tray::Tray;
use crate::win::desktop::{self, Platform};
use crate::win::drag::{self, Outgoing};
use crate::win::shell::{self, Dialog};
use crate::win::{backdrop, run, sys};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::IDataObject;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const VERSION: &str = "26.12.30";
pub const REPOSITORY: &str = "https://github.com/Hendrik4K/DesktopBubbles";
const NONE: u32 = 0;
const COPY: u32 = 1;
const MOVE: u32 = 2;

struct Dragging {
    token: String,
    group: Guid,
    entry: Guid,
    internal: Cell<bool>,
}
pub struct App {
    pub state: RefCell<BubbleState>,
    pub host: Cell<sys::Host>,
    pub store: Rc<store::StateStore>,
    pub vault: Rc<ShortcutVault>,
    pub shortcuts: ShortcutManager,
    pub platform: Rc<Platform>,
    pub portable: bool,
    pub data: String,
    /// Übernommene Verknüpfungen liegen auf dem Desktop, solange das Programm nicht läuft.
    pub park: Cell<bool>,
    pub session_ending: Cell<bool>,
    pub duplicates: RefCell<Option<Rc<Duplicates>>>,
    pub tray: RefCell<Option<Rc<Tray>>>,
    bubbles: RefCell<Vec<Rc<Bubble>>>,
    resolving: RefCell<HashSet<Guid>>,
    flyout: RefCell<Option<Rc<Flyout>>>,
    settings: RefCell<Option<Rc<Settings>>>,
    dragging: RefCell<Option<Rc<Dragging>>>,
    quiet_until: Cell<f64>,
    last_close: Cell<(f64, Guid)>,
    exiting: Cell<bool>,
    dirty: Rc<Cell<bool>>,
    save_warning: Cell<bool>,
    save_timer: Cell<u64>,
    recovery_timer: Cell<u64>,
    recovery_attempts: Cell<u32>,
    desktop_timer: Cell<u64>,
}
thread_local! {
    static APP: OnceCell<Rc<App>> = const { OnceCell::new() };
}
pub fn app() -> Rc<App> {
    APP.with(|a| a.get().expect("App").clone())
}
pub fn running() -> bool {
    APP.with(|a| a.get().is_some())
}
/// Pausen in Millisekunden zwischen den Blicken auf den Desktop nach einem Anlass. Explorer nimmt Symbole
/// verzögert vom Bild, und ein neuer Hintergrund blendet ein; danach ist Ruhe bis zum nächsten Anlass.
const LOOKS: [f64; 5] = [250., 1000., 3000., 10000., 30000.];
/// Ein neues Desktopbild liegt vor.
pub fn desktop_seen() {
    if running() && !app().exiting() {
        app().bubbles().iter().for_each(Bubble::desktop_seen);
    }
}

impl App {
    /// Lädt den Stand und macht ihn über `app()` erreichbar.
    pub fn install(data: &str, portable: bool, fixture: Option<String>) -> Res<Rc<App>> {
        let store = Rc::new(store::StateStore::new(&combine(data, "groups.json")));
        let state = store.load()?;
        let platform = Rc::new(Platform::new(fixture));
        let vault = Rc::new(ShortcutVault::new(data, platform.clone())?);
        let dirty = Rc::new(Cell::new(false));
        let persist = {
            let (store, dirty) = (store.clone(), dirty.clone());
            Box::new(move |s: &mut BubbleState| store.save(s).inspect(|()| dirty.set(false)))
        };
        loc::use_language(state.settings.language.as_deref());
        look::apply(&state.settings, None, None);
        let a = Rc::new(App {
            state: RefCell::new(state),
            host: Cell::default(),
            shortcuts: ShortcutManager::new(vault.clone(), persist),
            store,
            vault,
            platform,
            portable,
            data: data.into(),
            park: Cell::new(false),
            session_ending: Cell::new(false),
            duplicates: RefCell::default(),
            tray: RefCell::default(),
            bubbles: RefCell::default(),
            resolving: RefCell::default(),
            flyout: RefCell::default(),
            settings: RefCell::default(),
            dragging: RefCell::default(),
            quiet_until: Cell::new(0.),
            last_close: Cell::default(),
            exiting: Cell::new(false),
            dirty,
            save_warning: Cell::new(false),
            save_timer: Cell::new(0),
            recovery_timer: Cell::new(0),
            recovery_attempts: Cell::new(0),
            desktop_timer: Cell::new(0),
        });
        APP.with(|x| {
            let _ = x.set(a.clone());
        });
        Ok(a)
    }
    pub fn exiting(&self) -> bool {
        self.exiting.get()
    }
    pub fn group(&self, id: Guid) -> Option<BubbleGroup> {
        self.state.borrow().group(id).cloned()
    }
    /// Ändert den Stand über eine Kopie: Windows darf währenddessen Nachrichten zustellen.
    pub fn edit<T>(&self, work: impl FnOnce(&mut BubbleState) -> Res<T>) -> Res<T> {
        let mut copy = self.state.borrow().clone();
        let result = run::quiet(|| work(&mut copy));
        *self.state.borrow_mut() = copy;
        result
    }

    // ---- Speichern
    pub fn request_save(&self) {
        self.dirty.set(true);
        run::cancel(self.save_timer.replace(0));
        self.save_timer.set(run::after(500., || {
            app().save_timer.set(0);
            app().flush();
        }));
    }
    pub fn flush(&self) {
        if !self.dirty.get() {
            return;
        }
        match self.edit(|s| self.store.save(s)) {
            Ok(()) => {
                self.dirty.set(false);
                self.save_warning.set(false);
            }
            Err(e) => {
                log::write(&format!("SAVE FAILED {}", e.message));
                if !self.save_warning.get() && !self.exiting.get() {
                    self.save_warning.set(true);
                    sys::error(&Fault::io(t("Die Änderungen konnten nicht gespeichert werden. Bitte den Datenordner prüfen.\n", "The changes could not be saved. Please check the data folder.\n") + &e.message));
                }
            }
        }
    }

    // ---- Bubbles
    pub fn bubbles(&self) -> Vec<Rc<Bubble>> {
        self.bubbles.borrow().clone()
    }
    pub fn bubble(&self, group: Guid) -> Option<Rc<Bubble>> {
        self.bubbles.borrow().iter().find(|b| b.group == group).cloned()
    }
    pub fn rebuild(&self) {
        self.rebuild_as(false)
    }
    pub fn rebuild_as(&self, invisible: bool) {
        self.close_flyout();
        let old = std::mem::take(&mut *self.bubbles.borrow_mut());
        for b in old {
            b.finish();
        }
        let ids: Vec<Guid> = self.state.borrow().groups.iter().map(|g| g.id).collect();
        for id in ids {
            let b = Bubble::new(id);
            self.bubbles.borrow_mut().push(b.clone());
            b.show(invisible);
        }
        if let Some(s) = self.settings() {
            s.update_status();
        }
    }
    /// „Neu verbinden“: ausblenden, neu aufbauen, einblenden.
    pub fn reconnect(&self) {
        if !look::animations(&self.state.borrow().settings) {
            return self.rebuild();
        }
        self.close_flyout();
        for b in self.bubbles() {
            b.fade(None, 0., 240.);
        }
        run::after(260., || {
            let a = app();
            if a.exiting() {
                return;
            }
            a.rebuild_as(true);
            for b in a.bubbles() {
                b.fade(Some(0.), 1., 360.);
            }
        });
    }
    pub fn changed(&self, rebuild: bool) {
        self.request_save();
        if rebuild {
            self.rebuild();
        } else {
            for b in self.bubbles() {
                b.load_icons();
            }
        }
        if let Some(s) = self.settings() {
            s.refresh_groups();
        }
        self.resolve_names();
    }
    pub fn resolve_names(&self) {
        let entries: Vec<(Guid, String)> = self.state.borrow().entries().filter(|e| targets::needs_friendly_name(e)).map(|e| (e.id, e.target.clone())).collect();
        let entries: Vec<_> = entries.into_iter().filter(|e| self.resolving.borrow_mut().insert(e.0)).collect();
        let open = Rc::new(Cell::new(entries.len()));
        let changed = Rc::new(Cell::new(false));
        for (id, target) in entries {
            let (open, changed) = (open.clone(), changed.clone());
            shell::ask_name(self.resolve(&target), move |name| {
                let a = app();
                a.resolving.borrow_mut().remove(&id);
                if let Some(name) = name.filter(|n| !n.trim().is_empty() && !a.exiting()) {
                    let name = store::clean_name(&name);
                    let mut state = a.state.borrow_mut();
                    if let Some(e) = state.groups.iter_mut().flat_map(|g| g.items.iter_mut()).find(|e| e.id == id) {
                        e.name = name;
                        changed.set(true);
                    }
                }
                open.set(open.get() - 1);
                if open.get() == 0 && changed.get() && !a.exiting() {
                    a.changed(false);
                    if let Some(f) = a.flyout() {
                        f.refresh();
                    }
                }
            });
        }
    }
    pub fn schedule_recovery(&self) {
        if self.exiting.get() {
            return;
        }
        run::cancel(self.recovery_timer.replace(0));
        self.recovery_timer.set(run::after(900., || {
            let a = app();
            a.recovery_timer.set(0);
            if a.exiting() {
                return;
            }
            let attempts = a.recovery_attempts.get();
            if unsafe { GetShellWindow() }.is_invalid() && attempts < 3 {
                a.recovery_attempts.set(attempts + 1);
                return a.schedule_recovery();
            }
            a.recovery_attempts.set(0);
            a.rebuild();
        }));
    }
    /// Der Desktop unter den Bubbles hat sich geändert oder könnte es: ein paar Mal nachsehen.
    pub fn desktop_changed(&self) {
        self.look_at_desktop(0);
    }
    fn look_at_desktop(&self, step: usize) {
        run::cancel(self.desktop_timer.replace(0));
        let Some(pause) = LOOKS.get(step) else { return };
        self.desktop_timer.set(run::after(*pause, move || {
            let a = app();
            a.desktop_timer.set(0);
            if a.exiting() {
                return;
            }
            let glass = {
                let s = a.state.borrow();
                s.settings.liquid_glass || s.settings.style(Part::Folder).liquid || s.settings.frosted()
            };
            if glass {
                backdrop::refresh();
            }
            if let Some(s) = a.settings() {
                s.refresh_wallpaper();
            }
            a.look_at_desktop(step + 1);
        }));
    }
    pub fn preferences_changed(&self) {
        self.desktop_changed();
        look::apply(&self.state.borrow().settings, None, None);
        self.schedule_recovery();
        if let Some(s) = self.settings() {
            s.refresh_page();
        }
    }

    // ---- Aussehen
    /// Nach einer Änderung, die mehr als die Glasflächen betrifft
    pub fn apply_settings(&self) {
        if let Err(e) = self.edit(store::validate) {
            sys::error(&e);
        }
        look::apply(&self.state.borrow().settings, None, None);
        self.changed(true);
        if let Some(s) = self.settings() {
            s.refresh_page();
        }
    }
    pub fn apply_appearance(&self) {
        if let Err(e) = self.edit(store::validate) {
            sys::error(&e);
        }
        look::apply(&self.state.borrow().settings, None, None);
        self.request_save();
        for b in self.bubbles() {
            b.refresh_appearance();
        }
        let (liquid, frosted) = {
            let s = self.state.borrow();
            (s.settings.style(Part::Folder).liquid, s.settings.frosted())
        };
        if let Some(f) = self.flyout() {
            if f.liquid != liquid || f.frosted != frosted {
                match self.bubble(f.group) {
                    Some(b) => self.open(&b),
                    None => self.close_flyout(),
                }
            } else {
                f.refresh();
            }
        }
        if let Some(s) = self.settings() {
            s.refresh_material();
        }
    }
    pub fn apply_auto_close(&self) {
        let _ = self.edit(store::validate);
        self.request_save();
        if let Some(f) = self.flyout() {
            f.arm_auto_close();
        }
    }
    pub fn set_language(&self, language: &str) {
        if self.state.borrow().settings.language.as_deref() == Some(language) {
            return;
        }
        self.state.borrow_mut().settings.language = Some(language.into());
        loc::use_language(Some(language));
        self.request_save();
        self.close_flyout();
        if let Some(s) = self.settings() {
            s.retranslate();
        }
    }

    // ---- Verwaltung
    pub fn settings(&self) -> Option<Rc<Settings>> {
        self.settings.borrow().clone()
    }
    pub fn settings_window(&self) -> Option<HWND> {
        self.settings().map(|s| s.hwnd()).filter(|h| unsafe { IsWindowVisible(*h).as_bool() })
    }
    pub fn settings_closed(&self) {
        self.settings.borrow_mut().take();
    }
    pub fn show_settings(&self) {
        self.close_flyout();
        if self.settings().is_none() {
            let s = Settings::new();
            *self.settings.borrow_mut() = Some(s.clone());
            s.show();
        }
        if let Some(s) = self.settings() {
            unsafe {
                if IsIconic(s.hwnd()).as_bool() {
                    let _ = ShowWindow(s.hwnd(), SW_RESTORE);
                }
                let _ = SetForegroundWindow(s.hwnd());
            }
        }
    }
    pub fn show_desktop(&self, group: Option<Guid>) {
        self.close_flyout();
        self.flush();
        if let Some(s) = self.settings() {
            s.close();
        }
        if let Err(e) = shell::minimize_all() {
            return sys::error(&e);
        }
        // Explorer verkleinert nicht sofort; die eigenen Fenster kommen erst danach zurück, nie dauerhaft über andere.
        run::after(300., move || {
            let a = app();
            if a.exiting() {
                return;
            }
            for b in a.bubbles() {
                unsafe {
                    let _ = ShowWindow(b.hwnd(), SW_SHOWNOACTIVATE);
                    let _ = SetWindowPos(b.hwnd(), Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
                }
            }
            let Some(b) = group.and_then(|g| a.bubble(g)) else { return };
            let area = sys::primary().work;
            if let Some(g) = a.state.borrow_mut().group_mut(b.group) {
                g.x = area.x + (area.width / 2.).trunc() - 52.;
                g.y = area.y + (area.height / 2.).trunc() - 58.;
            }
            b.restore_position();
            a.request_save();
            a.flush();
            if look::animations(&a.state.borrow().settings) {
                b.pulse();
            }
        });
    }

    // ---- Ordner
    pub fn flyout(&self) -> Option<Rc<Flyout>> {
        self.flyout.borrow().clone()
    }
    pub fn has_flyout(&self) -> bool {
        self.flyout.borrow().is_some()
    }
    pub fn is_current(&self, f: &Rc<Flyout>) -> bool {
        self.flyout.borrow().as_ref().is_some_and(|x| Rc::ptr_eq(x, f))
    }
    pub fn toggle(&self, b: &Rc<Bubble>) {
        if let Some(f) = self.flyout().filter(|f| f.group == b.group) {
            // Während der Ordner noch aufgeht, ändert ein Klick auf die Miniatur nichts.
            if !f.opening() {
                self.close_flyout();
            }
            return;
        }
        let (time, group) = self.last_close.get();
        if group == b.group && now() - time < 0.24 {
            return;
        }
        self.open(b);
    }
    pub fn open(&self, b: &Rc<Bubble>) {
        self.close_flyout();
        let f = Flyout::new(b.clone());
        *self.flyout.borrow_mut() = Some(f.clone());
        f.show();
    }
    pub fn close_flyout(&self) {
        let current = self.flyout.borrow_mut().take();
        if let Some(f) = current {
            f.close_now();
        }
    }
    pub fn flyout_closed(&self, f: &Rc<Flyout>) {
        f.anchor().set_expanded(false);
        self.last_close.set((now(), f.group));
        if self.is_current(f) {
            self.flyout.borrow_mut().take();
        }
    }

    // ---- Ziehen und Ablegen
    pub fn drag_quiet(&self) -> bool {
        self.dragging.borrow().is_some() || now() < self.quiet_until.get()
    }
    fn internal(&self, data: &IDataObject) -> Option<Rc<Dragging>> {
        let current = self.dragging.borrow().clone()?;
        (drag::token(data)? == current.token).then_some(current)
    }
    pub fn drop_effect(&self, data: &IDataObject, group: Guid) -> u32 {
        match self.internal(data) {
            Some(d) if d.group == group => NONE,
            Some(_) => MOVE,
            None if drag::has_files(data) => COPY,
            None => NONE,
        }
    }
    pub fn receive_drop(&self, group: Guid, data: &IDataObject, rebuild: bool, index: Option<usize>) {
        if let Some(d) = self.internal(data) {
            // Im selben Ordner sortiert nur der Wackelmodus; einfaches Ziehen ändert dort nichts.
            if d.group == group {
                d.internal.set(true);
                return;
            }
            match self.edit(|s| self.shortcuts.transfer(s, At { group: d.group, entry: d.entry }, group, index)) {
                Ok(()) => {
                    d.internal.set(true);
                    self.changed(false)
                }
                Err(e) => sys::error(&e),
            }
            return;
        }
        let files = drag::dropped_files(data);
        if !files.is_empty() {
            // Das Quellprogramm wartet auf die Antwort; Meldungen und Änderungen kommen danach.
            run::post(move || app().add_targets(group, files, rebuild));
        }
    }
    /// Für Prüfläufe: als liefe gerade ein eigenes Ziehen
    pub fn pretend_drag(&self, drag: Option<(String, Guid, Guid)>) {
        *self.dragging.borrow_mut() = drag.map(|(token, group, entry)| Rc::new(Dragging { token, group, entry, internal: Cell::new(false) }));
    }
    pub fn drag_entry(&self, group: Guid, id: Guid) {
        let Some(entry) = self.group(group).and_then(|g| g.entry(id).cloned()) else { return };
        let mut out = match run::quiet(|| Outgoing::new(&self.data, group, &entry, &self.resolve(&entry.target), None)) {
            Ok(o) => o,
            Err(e) => return sys::error(&e),
        };
        let current = Rc::new(Dragging { token: out.token.clone(), group, entry: id, internal: Cell::new(false) });
        *self.dragging.borrow_mut() = Some(current.clone());
        log::write(&format!("Drag out started: {}", entry.name));
        let result = out.drag();
        self.dragging.borrow_mut().take();
        self.quiet_until.set(now() + 5.);
        let effect = match result {
            Ok(e) => e,
            Err(e) => return sys::error(&e),
        };
        log::write(&format!("Drag out ended: effect={effect}, internal={}", current.internal.get()));
        if current.internal.get() || effect == NONE {
            return out.cleanup();
        }
        confirm(Rc::new(out), 0);
    }

    // ---- Gruppen
    pub fn create_group(&self) {
        let count = self.state.borrow().groups.len();
        if count >= 100 {
            return sys::error(&Fault::operation(t("Maximal 100 Gruppen sind möglich.", "At most 100 groups are possible.")));
        }
        let Some(name) = ask(self.settings_window(), &t("Neue Gruppe", "New group"), &t("Wie soll deine Gruppe heißen?", "What should your group be called?"), &t("Meine Apps", "My apps")) else { return };
        let work = sys::primary().work;
        let g = BubbleGroup { name: store::clean_name(&name), x: work.right() - 150. - (count % 5 * 112) as f64, y: work.y + 80. + (count / 5 * 120) as f64, ..Default::default() };
        self.state.borrow_mut().groups.push(g);
        self.changed(true);
    }
    pub fn rename(&self, group: Guid) {
        self.close_flyout();
        let Some(g) = self.group(group) else { return };
        if let Some(name) = ask(self.settings_window(), &t("Gruppe umbenennen", "Rename group"), &t("Gruppenname", "Group name"), &g.name) {
            self.rename_to(group, &name);
        }
    }
    pub fn rename_to(&self, group: Guid, name: &str) {
        if let Some(g) = self.state.borrow_mut().group_mut(group) {
            g.name = store::clean_name(name);
        }
        self.changed(true);
    }
    pub fn delete(&self, group: Guid) {
        self.close_flyout();
        let Some(g) = self.group(group) else { return };
        let text = tr!(
            "Gruppe „{}“ entfernen?\nÜbernommene Desktop-Verknüpfungen werden zurückgelegt, sofern keine andere Gruppe sie verwendet.",
            "Remove group “{}”?\nAdopted desktop shortcuts are put back unless another group uses them.",
            g.name
        );
        if !sys::ask(&text, &t("Gruppe löschen", "Delete group"), false) {
            return;
        }
        match self.edit(|s| self.shortcuts.remove_group(s, group)) {
            Ok(()) => self.changed(true),
            Err(e) => sys::error(&e),
        }
    }
    pub fn toggle_name(&self, group: Guid) {
        if let Some(g) = self.state.borrow_mut().group_mut(group) {
            g.show_name = !g.show_name;
        }
        self.changed(true);
    }

    // ---- Einträge
    pub fn resolve(&self, target: &str) -> String {
        self.shortcuts.resolve(target).unwrap_or_else(|_| target.into())
    }
    pub fn entry_location(&self, entry: &AppEntry) -> String {
        if !is_managed(&entry.target) {
            return entry.target.clone();
        }
        let source = self.vault.original_source(&entry.target).unwrap_or_default();
        let mut text = t("In der Bubble gespeichert", "Saved in the bubble");
        if !source.is_empty() {
            text += &t("\nUrsprünglich: ", "\nOriginally: ");
            text += &source;
            if files::is_file(&source) {
                text += &t("\nDas Original ist zusätzlich vorhanden.", "\nThe original exists as well.");
            }
        }
        text
    }
    pub fn launch(&self, entry: &AppEntry) -> Res<()> {
        shell::launch(&self.shortcuts.resolve(&entry.target)?)
    }
    pub fn restore_all(&self) {
        match run::quiet(|| self.vault.restore_all()) {
            Ok(paths) => sys::inform(&tr!("{} Verknüpfung(en) liegen wieder auf dem Desktop.", "{} shortcut(s) are back on the desktop.", paths.len()), "DesktopBubbles"),
            Err(e) => sys::error(&e),
        }
    }
    pub fn remove_entry(&self, group: Guid, entry: Guid) {
        if let Err(e) = self.return_to_desktop(group, entry, None) {
            sys::error(&e);
        }
    }
    pub fn delete_entry(&self, group: Guid, entry: Guid) {
        match self.edit(|s| self.shortcuts.remove_from_group(s, At { group, entry })) {
            Ok(()) => self.changed(false),
            Err(e) => sys::error(&e),
        }
    }
    pub fn swap_entries(&self, group: Guid, a: Guid, b: Guid) {
        match self.edit(|s| self.shortcuts.swap(s, group, a, b)) {
            Ok(()) => self.changed(false),
            Err(e) => sys::error(&e),
        }
    }
    pub fn return_to_desktop(&self, group: Guid, id: Guid, folder: Option<&str>) -> Res<String> {
        let entry = self.group(group).and_then(|g| g.entry(id).cloned()).ok_or_else(|| Fault::operation(t("Der Eintrag gehört nicht mehr zu dieser Gruppe.", "The entry no longer belongs to this group.")))?;
        let source = self.shortcuts.resolve(&entry.target)?;
        let out = run::quiet(|| Outgoing::new(&self.data, group, &entry, &source, folder))?;
        let result = run::quiet(|| out.write_to_desktop()).and_then(|path| {
            if self.edit(|s| self.shortcuts.complete_export(s, At { group, entry: id }, true))? {
                Ok(path)
            } else {
                Err(Fault::io(t("Der Eintrag konnte nicht aus der Gruppe entfernt werden.", "The entry could not be removed from the group.")))
            }
        });
        out.cleanup();
        if result.is_ok() {
            self.changed(false);
        }
        result
    }
    pub fn add_targets(&self, group: Guid, list: Vec<String>, rebuild: bool) {
        let mut warnings: Vec<String> = vec![];
        let result = self.edit(|s| {
            for target in &list {
                if let Some(w) = self.shortcuts.add(s, group, target, false)?
                    && !warnings.contains(&w)
                {
                    warnings.push(w);
                }
            }
            Ok(())
        });
        match result {
            Ok(()) if !warnings.is_empty() => sys::inform(&warnings.join("\n"), &t("DesktopBubbles · Original beibehalten", "DesktopBubbles · Original kept")),
            Ok(()) => {}
            Err(e) => sys::error(&e),
        }
        self.changed(rebuild);
        self.refill(group);
    }
    fn refill(&self, group: Guid) {
        if let Some(f) = self.flyout().filter(|f| f.group == group) {
            f.refresh();
        }
    }
    pub fn add_files(&self, group: Guid, rebuild: bool) {
        if rebuild {
            self.close_flyout();
        }
        let filters = [(t("Alle Dateien", "All files"), "*.*"), (t("Apps und Verknüpfungen", "Apps and shortcuts"), "*.lnk;*.exe;*.url")];
        let list = shell::choose(self.dialog_owner(), Dialog { title: t("Dateien oder Verknüpfungen hinzufügen", "Add files or shortcuts"), filters: &filters, many: true, folders: false, save_as: None });
        if !list.is_empty() {
            self.add_targets(group, list, rebuild);
        }
    }
    pub fn add_folder(&self, group: Guid, rebuild: bool) {
        if rebuild {
            self.close_flyout();
        }
        let list = shell::choose(self.dialog_owner(), Dialog { title: t("Ordner hinzufügen", "Add folder"), filters: &[], many: true, folders: true, save_as: None });
        if !list.is_empty() {
            self.add_targets(group, list, rebuild);
        }
    }
    /// Wie bei WPF: das gerade aktive eigene Fenster
    fn dialog_owner(&self) -> Option<HWND> {
        let h = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow() };
        if h.is_invalid() { self.settings_window() } else { Some(h) }
    }
    pub fn add_web(&self, group: Guid, owner: Option<HWND>, rebuild: bool) {
        let Some(url) = ask(owner.or_else(|| self.settings_window()), &t("Webadresse hinzufügen", "Add web address"), &t("https-Adresse", "https address"), "https://") else { return };
        if !targets::is_web(&url) {
            return sys::error(&Fault::argument(t("Bitte eine vollständige http- oder https-Adresse eingeben.", "Please enter a complete http or https address.")));
        }
        self.add_targets(group, vec![url], rebuild);
    }
    pub fn pick_app(&self, group: Guid, rebuild: bool) {
        if rebuild {
            self.close_flyout();
        }
        let Some(entry) = crate::ui::picker::pick(self.settings_window()) else { return };
        let result = self.edit(|s| {
            let settings = s.settings.clone();
            s.group_mut(group).map_or(Ok(false), |g| targets::add(&settings, g, entry))
        });
        if let Err(e) = result {
            sys::error(&e);
        }
        self.changed(rebuild);
        self.refill(group);
    }

    // ---- Sicherung
    pub fn export(&self) {
        let filters = [(t("DesktopBubbles-Sicherung", "DesktopBubbles backup"), "*.bubbles")];
        let name = t("DesktopBubbles-Sicherung.bubbles", "DesktopBubbles-Backup.bubbles");
        let chosen = shell::choose(self.settings_window(), Dialog { title: t("Gruppen und Verknüpfungen sichern", "Back up groups and shortcuts"), filters: &filters, many: false, folders: false, save_as: Some(name) });
        if let Some(path) = chosen.into_iter().next()
            && let Err(e) = self.edit(|s| bundle::export(&path, s, &self.vault))
        {
            sys::error(&e);
        }
    }
    pub fn import(&self) {
        let filters = [(t("DesktopBubbles-Sicherung oder ältere Konfiguration", "DesktopBubbles backup or older configuration"), "*.bubbles;*.json")];
        let chosen = shell::choose(self.settings_window(), Dialog { title: t("Gruppen importieren", "Import groups"), filters: &filters, many: false, folders: false, save_as: None });
        if let Some(path) = chosen.into_iter().next()
            && let Err(e) = self.import_from(&path, &|text| sys::ask(text, &t("Konfiguration importieren", "Import configuration"), false))
        {
            sys::error(&e);
        }
    }
    pub fn import_from(&self, path: &str, confirm: &dyn Fn(&str) -> bool) -> Res<()> {
        let (mut incoming, payloads) = if eq_ic(extension(path), ".bubbles") {
            let b = bundle::read(path)?;
            (b.state, b.payloads)
        } else {
            let s = store::read(path)?;
            if s.entries().any(|e| is_managed(&e.target)) {
                return Err(Fault::data(t("Eine JSON-Datei enthält die gespeicherten Verknüpfungen nicht. Bitte eine .bubbles-Sicherung importieren.", "A JSON file does not contain the saved shortcuts. Please import a .bubbles backup.")));
            }
            (s, vec![])
        };
        let text = tr!(
            "{} Gruppen importieren und die aktuellen Gruppen ersetzen?\nNur Konfigurationen aus vertrauenswürdiger Quelle importieren: Einträge können Programme starten.\nDie bisherige Konfiguration wird gesichert.",
            "Import {} groups and replace the current groups?\nOnly import configurations from a trusted source: entries can start programs.\nThe current configuration is backed up.",
            incoming.groups.len()
        );
        if !confirm(&text) {
            return Ok(());
        }
        self.edit(|s| self.store.save(s))?;
        std::fs::copy(&self.store.path, combine(&self.data, &format!("before-import-{}.json", store::stamp(4))))?;
        run::quiet(|| -> Res<()> {
            for (target, bytes) in &payloads {
                self.vault.import_payload(target, bytes)?;
            }
            let keep: HashSet<String> = incoming.entries().map(|e| e.target.clone()).collect();
            let mut seen = HashSet::new();
            let old: Vec<String> = self.state.borrow().entries().map(|e| e.target.clone()).filter(|x| !keep.contains(x) && seen.insert(x.clone())).collect();
            for target in old.iter().filter(|x| is_managed(x)) {
                self.vault.restore(target)?;
            }
            self.store.save(&mut incoming)
        })?;
        *self.state.borrow_mut() = incoming;
        look::apply(&self.state.borrow().settings, None, None);
        self.changed(true);
        self.flush();
        if let Some(s) = self.settings() {
            s.refresh_page();
        }
        Ok(())
    }

    // ---- Doppelte Verknüpfungen
    pub fn report_shared(&self, names: &[String]) {
        let list = names.join(", ");
        log::write(&format!("Shared desktop duplicates: {list}"));
        if let Some(tray) = self.tray.borrow().as_ref() {
            tray.balloon(&tr!(
                "{} liegt erneut auf dem öffentlichen Desktop, obwohl es schon in einer Bubble ist. Entfernen: Einstellungen → Start & Desktop.",
                "{} is back on the public desktop although it is already in a bubble. Remove it: Settings → Startup & desktop.",
                list
            ));
        }
    }
    /// Der öffentliche Desktop braucht Administratorrechte; Windows fragt einmal für genau diese Dateien.
    pub fn remove_shared_duplicates(&self) {
        let scan = || {
            let d = self.duplicates.borrow().clone();
            d.map(|d| {
                d.scan();
                d.shared()
            })
            .unwrap_or_default()
        };
        let found = scan();
        if found.is_empty() {
            return sys::inform(&t("Auf dem öffentlichen Desktop liegen keine Verknüpfungen, die schon in einer Bubble sind.", "There are no shortcuts on the public desktop that are already in a bubble."), "DesktopBubbles");
        }
        let list: Vec<String> = found.iter().map(|(path, bubble)| format!("• {}  (Bubble {bubble})", stem(path))).collect();
        let text = t("Diese Verknüpfungen liegen auf dem öffentlichen Desktop und schon in einer Bubble:\n\n", "These shortcuts are on the public desktop and already in a bubble:\n\n")
            + &list.join("\n")
            + &t("\n\nVom öffentlichen Desktop entfernen? Windows fragt dafür nach Administratorrechten. Programme und Bubble-Einträge bleiben unverändert.", "\n\nRemove them from the public desktop? Windows asks for administrator rights. Programs and bubble entries stay unchanged.");
        if !sys::ask(&text, &t("Doppelte Verknüpfungen", "Duplicate shortcuts"), false) {
            return;
        }
        let paths: Vec<&str> = found.iter().map(|(p, _)| p.as_str()).collect();
        let command = removal_arguments(&paths);
        if run::native(|| shell::run_elevated("powershell.exe", &command)).is_err() {
            return; // Rückfrage abgelehnt
        }
        let left = scan().len();
        log::write(&format!("Shared desktop duplicates removed: {} of {}", found.len().saturating_sub(left), found.len()));
        if left > 0 {
            sys::warn(&tr!("{} Verknüpfung(en) konnten nicht entfernt werden.", "{} shortcut(s) could not be removed.", left));
        }
    }

    // ---- Ende
    pub fn quit(&self) {
        self.flush();
        if self.dirty.get() && !sys::ask(&t("Änderungen konnten nicht gespeichert werden. Trotzdem beenden?", "Changes could not be saved. Quit anyway?"), "DesktopBubbles", true) {
            return;
        }
        self.exiting.set(true);
        run::quit();
    }
    /// Aufräumen nach der Nachrichtenschleife (oder beim Abmelden von Windows)
    pub fn finish(&self) {
        self.exiting.set(true);
        self.flush();
        run::cancel(self.save_timer.replace(0));
        run::cancel(self.recovery_timer.replace(0));
        run::cancel(self.desktop_timer.replace(0));
        self.duplicates.borrow_mut().take(); // Geparktes nicht gleich wieder einsammeln
        if self.park.replace(false) {
            self.park_shortcuts();
        }
        self.close_flyout();
        for b in std::mem::take(&mut *self.bubbles.borrow_mut()) {
            b.finish();
        }
        self.tray.borrow_mut().take();
    }
    /// Legt jede übernommene Verknüpfung zurück auf den Desktop und, solange Explorer läuft, an ihren alten Platz.
    fn park_shortcuts(&self) {
        let state = self.state.borrow().clone();
        // Viele neue Dateien auf einmal verdrängen andere Symbole. Meldet sich der Nutzer ab, endet Explorer mit.
        let before = if self.session_ending.get() { None } else { desktop::items() };
        let parked = match self.shortcuts.park(&state, &mut |m| log::write(&m)) {
            Ok(p) => p,
            Err(e) => return log::write(&format!("Desktop shortcuts could not be parked completely: {}", e.message)),
        };
        log::write(&format!("Desktop shortcuts parked: {}", parked.len()));
        if self.session_ending.get() {
            return; // Explorer endet auch; die gemerkten Plätze bleiben für das nächste Mal.
        }
        let mut wanted: Vec<_> = parked.into_iter().filter_map(|p| p.spot.map(|(x, y)| (p.target, p.path, x, y))).collect();
        let mut kept = vec![];
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while !wanted.is_empty() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(150)); // Explorer bemerkt neue Dateien verzögert.
            let spots: Vec<_> = wanted.iter().map(|w| (w.1.clone(), w.2, w.3)).collect();
            let (placed, settled) = desktop::place_icons(&spots);
            let has = |set: &HashSet<String>, path: &str| set.contains(&crate::core::text::upper(path));
            kept.extend(wanted.iter().filter(|w| has(&placed, &w.1)).map(|w| (w.0.clone(), w.1.clone())));
            wanted.retain(|w| !has(&settled, &w.1));
        }
        if let Some(before) = before {
            self.return_icons(before.into_iter().map(|home| Stray { home, now: None }).collect());
        }
        // Erst jetzt steht fest, wo jede Verknüpfung liegt. Bewegt sie später jemand, gilt sein Platz.
        let live = desktop::items().unwrap_or_default();
        for (target, path) in kept {
            let Some(l) = live.iter().find(|l| eq_ic(&l.path, &path)) else { continue };
            if let Err(e) = self.vault.confirm_placement(&target, l.x, l.y) {
                log::write(&format!("Desktop spot not kept: {}", e.message));
            }
        }
    }
    /// Beim Beenden: zurückschieben, bis zweimal nacheinander alles liegt; der Rest wartet auf den nächsten Start.
    fn return_icons(&self, wanted: Vec<Stray>) {
        let file = combine(&self.data, icons::FILE);
        let (mut left, mut calm) = (vec![], 0);
        for _ in 0..10 {
            std::thread::sleep(std::time::Duration::from_millis(150));
            let Some(now) = desktop::return_icons(&wanted) else { break };
            left = now;
            calm = if left.is_empty() { calm + 1 } else { 0 };
            if calm == 2 {
                break;
            }
        }
        if left.is_empty() {
            files::discard(&file);
        } else if let Err(e) = icons::write(&file, &left) {
            log::write(&format!("Desktop icon spots not kept: {}", e.message));
        }
    }
    /// Nach dem Start, wenn die Bubbles ihre Verknüpfungen wieder aufgenommen haben: Was noch verdrängt ist, kommt zurück.
    pub fn return_icons_after_start(&self) {
        let file = combine(&self.data, icons::FILE);
        if !files::is_file(&file) {
            return;
        }
        match icons::read(&file) {
            Ok(list) => return_later(list, 10),
            Err(e) => {
                log::write(&format!("Desktop icon spots unreadable: {}", e.message));
                files::discard(&file);
            }
        }
    }
}
/// Explorer nimmt gelöschte Dateien verzögert vom Desktop; bis dahin sind Plätze noch belegt.
fn return_later(list: Vec<Stray>, tries: u32) {
    run::after(500., move || {
        let a = app();
        if a.exiting() {
            return;
        }
        let left = desktop::return_icons(&list).unwrap_or(list);
        if tries > 1 && !left.is_empty() {
            return return_later(left, tries - 1);
        }
        if !left.is_empty() {
            log::write(&format!("Desktop icons still displaced: {}", left.len()));
        }
        files::discard(&combine(&a.data, icons::FILE));
    });
}
/// Wartet auf die Bestätigung des Ziels und nimmt den Eintrag erst dann aus der Bubble.
fn confirm(out: Rc<Outgoing>, tries: u32) {
    let confirmed = out.acknowledged() || out.on_desktop();
    if !confirmed && tries < 20 {
        run::after(100., move || confirm(out, tries + 1));
        return;
    }
    let a = app();
    log::write(&format!("Drag out confirmed={confirmed}"));
    match a.edit(|s| a.shortcuts.complete_export(s, At { group: out.group, entry: out.entry }, confirmed)) {
        Ok(true) => {
            a.changed(false);
            a.refill(out.group);
        }
        Ok(false) => log::write("Drop not confirmed: kept bubble entry and staging copy."),
        Err(e) => sys::error(&e),
    }
    if confirmed {
        out.cleanup();
    }
}
