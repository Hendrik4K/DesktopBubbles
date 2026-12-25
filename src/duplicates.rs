//! Verknüpfungen, die Updates neu auf den Desktop legen, obwohl das Programm schon in einer Bubble ist.
use crate::app::app;
use crate::core::text::{eq_ic, file_name, full_path, fully_qualified, powershell_literal, stem, upper};
use crate::infra::manager::At;
use crate::infra::{files, log};
use crate::win::{desktop, run};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub struct Duplicates {
    personal: String,
    public: String,
    shared: RefCell<Vec<(String, String)>>,
    reported: RefCell<HashSet<String>>,
    settle: Cell<u64>,
}
fn changed(link: bool) {
    app().desktop_changed();
    if !link {
        return;
    }
    // Installationsprogramme schreiben in mehreren Schritten: warten, bis Ruhe ist.
    let d = app().duplicates.borrow().clone();
    if let Some(d) = d {
        d.later();
    }
}
fn links(folder: &str) -> Vec<String> {
    files::list(folder).unwrap_or_default().into_iter().filter(|p| desktop::is_link(p) && files::is_file(p)).collect()
}
fn key(path: &str) -> Option<String> {
    run::quiet(|| desktop::identity(path)).map(|k| upper(&k))
}
/// Aufruf für powershell.exe, der genau diese Dateien löscht
pub fn removal_arguments(paths: &[&str]) -> String {
    let list: Vec<String> = paths.iter().map(|p| powershell_literal(p)).collect();
    format!("-NoProfile -NonInteractive -Command \"Remove-Item -LiteralPath {} -Force\"", list.join(","))
}
impl Duplicates {
    pub fn new(personal: String, public: String) -> Rc<Self> {
        Rc::new(Self { personal, public, shared: RefCell::default(), reported: RefCell::default(), settle: Cell::new(0) })
    }
    /// Pfad und Bubble-Name der Doppelten auf dem öffentlichen Desktop
    pub fn shared(&self) -> Vec<(String, String)> {
        self.shared.borrow().clone()
    }
    pub fn start(&self) {
        if files::is_dir(&self.personal) {
            desktop::watch(self.personal.clone(), false, changed);
        }
        if files::is_dir(&self.public) && !eq_ic(&self.public, &self.personal) {
            desktop::watch(self.public.clone(), false, changed);
        }
        self.scan();
    }
    fn later(&self) {
        run::cancel(self.settle.replace(0));
        self.settle.set(run::after(1500., || {
            let d = app().duplicates.borrow().clone();
            if let Some(d) = d {
                d.settle.set(0);
                d.scan();
            }
        }));
    }
    pub fn scan(&self) {
        let a = app();
        {
            let s = a.state.borrow();
            if !s.settings.collect_desktop_duplicates || !s.settings.move_desktop_shortcuts || a.exiting() {
                return;
            }
        }
        if a.drag_quiet() {
            return self.later();
        }
        let index = run::quiet(index);
        if index.is_empty() {
            return;
        }
        let mut found = false;
        for file in links(&self.personal) {
            let Some(matches) = key(&file).and_then(|k| index.get(&k)) else { continue };
            let entries: Vec<At> = matches.iter().map(|m| m.0).collect();
            match a.edit(|s| a.shortcuts.absorb(s, &file, &entries)) {
                Ok(true) => {
                    log::write(&format!("Desktop duplicate taken back into bubble {}: {}", matches[0].1, file_name(&file)));
                    found = true;
                }
                Ok(false) => {}
                Err(e) => log::write(&format!("Desktop duplicate kept: {file} · {}", e.message)),
            }
        }
        if found {
            a.changed(false);
        }
        let mut shared = vec![];
        if !eq_ic(&self.public, &self.personal) {
            for file in links(&self.public) {
                if let Some(m) = key(&file).and_then(|k| index.get(&k)) {
                    shared.push((file, m[0].1.clone()));
                }
            }
        }
        *self.shared.borrow_mut() = shared.clone();
        let fresh: Vec<String> = shared.iter().filter(|s| self.reported.borrow_mut().insert(upper(&s.0))).map(|s| stem(&s.0).to_string()).collect();
        if !fresh.is_empty() {
            a.report_shared(&fresh);
        }
    }
}
/// Einträge nach dem Programm, das sie öffnen
fn index() -> HashMap<String, Vec<(At, String)>> {
    let a = app();
    let state = a.state.borrow().clone();
    let mut index: HashMap<String, Vec<(At, String)>> = HashMap::new();
    for g in &state.groups {
        for e in &g.items {
            let Ok(path) = a.shortcuts.resolve(&e.target) else { continue };
            let key = if desktop::is_link(&path) {
                if files::is_file(&path) { desktop::identity(&path) } else { None }
            } else {
                (fully_qualified(&path) && files::is_file(&path)).then(|| format!("{}|", full_path(&path)))
            };
            if let Some(k) = key {
                index.entry(upper(&k)).or_default().push((At { group: g.id, entry: e.id }, g.name.clone()));
            }
        }
    }
    index
}
