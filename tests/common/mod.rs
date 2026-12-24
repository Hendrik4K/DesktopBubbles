#![allow(dead_code)]
use desktopbubbles::core::model::*;
use desktopbubbles::core::text::{combine, directory, extension};
use desktopbubbles::core::{Fault, Res};
use desktopbubbles::infra::manager::{At, Persist, ShortcutManager};
use desktopbubbles::infra::store::StateStore;
use desktopbubbles::infra::vault::{ShortcutPlatform, ShortcutVault};
use desktopbubbles::infra::{files, vault};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

/// Eigener Wegwerfordner; verschwindet am Ende des Tests.
pub struct Temp(pub String);
impl Temp {
    pub fn new() -> Self {
        let p = combine(&std::env::temp_dir().to_string_lossy(), &format!("DesktopBubbles-rust-{}", Guid::new().n()));
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
    pub fn path(&self, name: &str) -> String {
        combine(&self.0, name)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
pub fn text(path: &str) -> String {
    std::fs::read_to_string(path).unwrap()
}
pub fn put(path: &str, content: &str) {
    std::fs::write(path, content).unwrap()
}
pub fn exists(path: &str) -> bool {
    files::is_file(path)
}
pub fn count(folder: &str) -> usize {
    std::fs::read_dir(folder).unwrap().count()
}

pub struct FakePlatform {
    pub desktop: String,
    pub deny_delete: Cell<bool>,
    pub valid: Cell<bool>,
    pub positions: RefCell<HashMap<String, (i32, i32)>>,
}
impl FakePlatform {
    pub fn new(desktop: &str) -> Rc<Self> {
        std::fs::create_dir_all(desktop).unwrap();
        Rc::new(Self { desktop: desktop.into(), deny_delete: Cell::new(false), valid: Cell::new(true), positions: RefCell::default() })
    }
    pub fn at(&self, path: &str, x: i32, y: i32) {
        self.positions.borrow_mut().insert(path.to_lowercase(), (x, y));
    }
}
impl ShortcutPlatform for FakePlatform {
    fn personal_desktop(&self) -> String {
        self.desktop.clone()
    }
    fn is_personal_desktop_shortcut(&self, p: &str) -> bool {
        directory(p) == Some(&self.desktop) && matches!(extension(p), ".lnk" | ".url")
    }
    fn validate_relocated_shortcut(&self, _: &str, _: &str) -> Res<bool> {
        Ok(self.valid.get())
    }
    fn delete_original_if_unchanged(&self, p: &str, hash: &str) -> Res<()> {
        if self.deny_delete.get() || files::hash(p)? != hash {
            return Err(Fault::io("Locked or changed"));
        }
        Ok(std::fs::remove_file(p)?)
    }
    fn desktop_icon_position(&self, p: &str) -> Option<(i32, i32)> {
        exists(p).then(|| self.positions.borrow().get(&p.to_lowercase()).copied()).flatten()
    }
}

pub struct Fixture {
    pub root: Temp,
    pub platform: Rc<FakePlatform>,
    pub vault: Rc<ShortcutVault>,
    pub manager: ShortcutManager,
    pub store: Rc<StateStore>,
    pub state: BubbleState,
    pub group: Guid,
}
pub fn saver(store: &Rc<StateStore>) -> Persist {
    let store = store.clone();
    Box::new(move |s| store.save(s))
}
pub fn full_disk() -> Persist {
    Box::new(|_| Err(Fault::io("disk full")))
}
impl Fixture {
    pub fn new() -> Self {
        let root = Temp::new();
        let platform = FakePlatform::new(&root.path("Desktop"));
        let vault = Rc::new(vault::ShortcutVault::new(&root.0, platform.clone()).unwrap());
        let store = Rc::new(StateStore::new(&root.path("groups.json")));
        let manager = ShortcutManager::new(vault.clone(), saver(&store));
        let group = BubbleGroup::default();
        let id = group.id;
        Self { root, platform, vault, manager, store, state: BubbleState { groups: vec![group], ..Default::default() }, group: id }
    }
    pub fn link(&self) -> String {
        let p = combine(&self.platform.desktop, "Launcher.url");
        put(&p, "[InternetShortcut]\nURL=https://example.com");
        p
    }
    pub fn add(&mut self, source: &str) -> Res<Option<String>> {
        self.manager.add(&mut self.state, self.group, source, false)
    }
    /// Legt eine Desktop-Verknüpfung an und übernimmt sie.
    pub fn taken(&mut self) -> String {
        let l = self.link();
        self.add(&l).unwrap();
        l
    }
    pub fn items(&self) -> &Vec<AppEntry> {
        &self.state.groups[0].items
    }
    pub fn target(&self, i: usize) -> String {
        self.items()[i].target.clone()
    }
    pub fn at(&self, i: usize) -> At {
        At { group: self.group, entry: self.items()[i].id }
    }
    pub fn push(&mut self, name: &str) -> Guid {
        let e = desktopbubbles::core::targets::create(&self.root.path(name), None).unwrap();
        let id = e.id;
        self.state.groups[0].items.push(e);
        id
    }
    pub fn second(&mut self) -> Guid {
        let g = BubbleGroup::default();
        let id = g.id;
        self.state.groups.push(g);
        id
    }
    pub fn failing(&self) -> ShortcutManager {
        ShortcutManager::new(self.vault.clone(), full_disk())
    }
    pub fn copy(&self, i: usize) -> String {
        self.manager.resolve(&self.target(i)).unwrap()
    }
    pub fn loaded(&self) -> BubbleState {
        self.store.load().unwrap()
    }
}
