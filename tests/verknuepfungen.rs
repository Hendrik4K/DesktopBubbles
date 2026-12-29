//! Entspricht ManagedShortcutTests.cs des Originals.
mod common;
use common::*;
use desktopbubbles::core::model::*;
use desktopbubbles::core::targets::{self, MANAGED_PREFIX, is_managed};
use desktopbubbles::core::text::{combine, file_name};
use desktopbubbles::infra::bundle;
use desktopbubbles::infra::manager::{At, ShortcutManager};
use desktopbubbles::infra::store::StateStore;
use desktopbubbles::infra::vault::ShortcutVault;
use std::cell::Cell;
use std::io::Write;
use std::rc::Rc;

#[test]
fn v1_migriert_ohne_uebernahme() {
    let mut f = Fixture::new();
    let source = f.link();
    f.state.version = 1;
    f.state.groups[0].items.push(targets::create(&source, None).unwrap());
    f.store.save(&mut f.state).unwrap();
    let l = f.loaded();
    assert!(l.version == 6 && l.groups[0].show_name && l.groups[0].items[0].target == source && exists(&source));
}
#[test]
fn erst_speichern_dann_original_entfernen() {
    let mut f = Fixture::new();
    let source = f.link();
    let saved = Rc::new(Cell::new(false));
    let (s, store, flag) = (source.clone(), f.store.clone(), saved.clone());
    let m = ShortcutManager::new(
        f.vault.clone(),
        Box::new(move |state| {
            assert!(exists(&s));
            flag.set(true);
            store.save(state)
        }),
    );
    m.add(&mut f.state, f.group, &source, false).unwrap();
    assert!(saved.get() && !exists(&source) && is_managed(&f.target(0)) && text(&f.copy(0)).contains("https://example.com"));
    assert_eq!(f.loaded(), f.state);
}
#[test]
fn speicherfehler_laesst_alles_unveraendert() {
    let mut f = Fixture::new();
    let source = f.link();
    assert!(f.failing().add(&mut f.state, f.group, &source, false).is_err() && exists(&source) && f.items().is_empty());
}
#[test]
fn gesperrtes_oder_geaendertes_original_bleibt() {
    let mut f = Fixture::new();
    f.platform.deny_delete.set(true);
    let source = f.link();
    assert!(f.add(&source).unwrap().is_some() && exists(&source) && exists(&f.copy(0)));
    let mut f = Fixture::new();
    let source = f.link();
    let (s, store) = (source.clone(), f.store.clone());
    let m = ShortcutManager::new(
        f.vault.clone(),
        Box::new(move |state| {
            store.save(state)?;
            put(&s, "changed by user");
            Ok(())
        }),
    );
    assert!(m.add(&mut f.state, f.group, &source, false).unwrap().is_some() && text(&source) == "changed by user");
}
#[test]
fn kopiermodus() {
    let mut f = Fixture::new();
    f.state.settings.move_desktop_shortcuts = false;
    let source = f.taken();
    assert!(exists(&source) && f.copy(0) != source);
    std::fs::remove_file(&source).unwrap();
    assert!(f.manager.park(&f.state, &mut |_| {}).unwrap().is_empty() && !exists(&source));
}
#[test]
fn programme_bleiben_referenzen() {
    let mut f = Fixture::new();
    let shared = f.root.path("Shared.url");
    put(&shared, "shared");
    f.add(&shared).unwrap();
    f.add(&combine(&f.platform.desktop.clone(), "app.exe")).unwrap();
    assert!(is_managed(&f.target(0)) && !is_managed(&f.target(1)) && exists(&shared) && !f.vault.owns_desktop_original(&f.target(0)));
    std::fs::remove_file(shared).unwrap();
    assert_eq!(text(&f.copy(0)), "shared");
}
#[test]
fn nicht_verlagerbare_links_bleiben() {
    let mut f = Fixture::new();
    f.platform.valid.set(false);
    let source = f.link();
    assert!(f.add(&source).is_err() && exists(&source) && f.items().is_empty());
}
#[test]
fn fehlende_kopie_und_kaputtes_journal_werden_gemeldet() {
    let mut f = Fixture::new();
    f.taken();
    let copy = f.copy(0);
    put(&format!("{copy}.json"), &format!("{{\"FileName\":\"{}\",\"Sha256\":null,\"Source\":null}}", file_name(&copy)));
    assert!(f.manager.recover(&f.state).len() == 1 && !f.vault.owns_desktop_original(&f.target(0)) && f.vault.original_source(&f.target(0)).is_none());
    let mut f = Fixture::new();
    f.taken();
    std::fs::remove_file(f.copy(0)).unwrap();
    assert_eq!(f.manager.recover(&f.state).len(), 1);
}
#[test]
fn uebernahme_aktualisiert_andere_gruppen() {
    let mut f = Fixture::new();
    let source = f.link();
    f.second();
    f.state.groups[1].items.push(targets::create(&source, None).unwrap());
    f.add(&source).unwrap();
    assert!(!exists(&source) && f.state.groups[1].items[0].target == f.target(0));
}
#[test]
fn alte_eintraege_nur_ausdruecklich_und_kein_doppelter_eintrag() {
    let mut f = Fixture::new();
    let source = f.link();
    f.state.groups[0].items.push(targets::create(&source, None).unwrap());
    f.add(&source).unwrap();
    assert!(exists(&source));
    f.manager.add(&mut f.state, f.group, &source, true).unwrap();
    assert!(!exists(&source) && f.items().len() == 1 && is_managed(&f.target(0)));
    f.add(&source).unwrap();
    assert_eq!(f.items().len(), 1);
}
#[test]
fn aus_gruppe_loeschen_ohne_desktop_kopie() {
    for case in 0..3 {
        let mut f = Fixture::new();
        if case == 0 {
            f.push("missing.lnk");
        } else {
            f.taken();
            if case == 1 { std::fs::remove_file(f.copy(0)).unwrap() } else { put(&(f.copy(0) + ".json"), "broken") }
        }
        { let a = f.at(0); f.manager.remove_from_group(&mut f.state, a) }.unwrap();
        assert!(f.items().is_empty() && f.loaded().groups[0].items.is_empty() && count(&f.platform.desktop) == 0);
    }
}
#[test]
fn gruppenreferenz_loeschen_erhaelt_sicherung() {
    let mut f = Fixture::new();
    let source = f.taken();
    f.second();
    let (target, copy) = (f.target(0), f.copy(0));
    f.state.groups[1].items.push(targets::create(&target, None).unwrap());
    let before = (text(&copy), text(&format!("{copy}.json")));
    { let a = f.at(0); f.manager.remove_from_group(&mut f.state, a) }.unwrap();
    assert!(f.items().is_empty() && f.state.groups[1].items.len() == 1 && !exists(&source) && before == (text(&copy), text(&format!("{copy}.json"))) && f.vault.owns_desktop_original(&target));
    f.manager.recover(&f.loaded());
    assert!(!exists(&source));
}
#[test]
fn speicherfehler_stellen_reihenfolge_wieder_her() {
    let mut f = Fixture::new();
    let ids: Vec<Guid> = (0..4).map(|i| f.push(&format!("m{i}.lnk"))).collect();
    f.store.save(&mut f.state).unwrap();
    let (before, m) = (f.state.clone(), f.failing());
    assert!(({ let a = f.at(1); m.remove_from_group(&mut f.state, a) }).is_err() && f.state == before);
    assert!(m.swap(&mut f.state, f.group, ids[0], ids[3]).is_err() && f.state == before && f.loaded() == before);
}
#[test]
fn letzte_referenz_stellt_desktop_wieder_her() {
    let mut f = Fixture::new();
    let source = f.taken();
    let copy = f.copy(0);
    { let a = f.at(0); f.manager.remove(&mut f.state, a) }.unwrap();
    assert!(exists(&source) && f.items().is_empty() && exists(&copy));
    let mut f = Fixture::new();
    let source = f.taken();
    let other = f.second();
    f.manager.add(&mut f.state, other, &source, false).unwrap();
    f.manager.remove_group(&mut f.state, f.group).unwrap();
    assert!(!exists(&source));
    f.manager.remove_group(&mut f.state, other).unwrap();
    assert!(exists(&source));
}
#[test]
fn platztausch() {
    let mut f = Fixture::new();
    let ids: Vec<Guid> = (0..9).map(|i| f.push(&format!("app-{i}.exe"))).collect();
    f.manager.swap(&mut f.state, f.group, ids[1], ids[7]).unwrap();
    let mut expected = ids.clone();
    expected.swap(1, 7);
    assert!(f.items().iter().map(|e| e.id).eq(expected) && f.loaded() == f.state);
    let writes = Rc::new(Cell::new(0));
    let w = writes.clone();
    let m = ShortcutManager::new(f.vault.clone(), Box::new(move |_| Ok(w.set(1))));
    m.swap(&mut f.state, f.group, ids[0], ids[0]).unwrap();
    assert!(m.swap(&mut f.state, f.group, ids[0], Guid::new()).is_err() && writes.get() == 0);
}
#[test]
fn platztausch_veraendert_keine_sicherung() {
    let mut f = Fixture::new();
    let source = f.taken();
    let (copy, first) = (f.copy(0), f.items()[0].id);
    let before = (text(&copy), text(&format!("{copy}.json")));
    let dead = f.push("dead.exe");
    f.manager.swap(&mut f.state, f.group, first, dead).unwrap();
    assert!(f.items()[0].id == dead && !exists(&source) && before == (text(&copy), text(&format!("{copy}.json"))));
}
#[test]
fn verschieben_zwischen_bubbles() {
    let mut f = Fixture::new();
    let source = f.taken();
    let (at, other) = (f.at(0), f.second());
    let before = f.state.clone();
    assert!(f.failing().transfer(&mut f.state, at, other, None).is_err() && f.state == before);
    f.manager.transfer(&mut f.state, at, other, None).unwrap();
    assert!(f.items().is_empty() && f.state.groups[1].items[0].id == at.entry && !exists(&source) && f.vault.owns_desktop_original(&f.state.groups[1].items[0].target));
}
/// Füllt eine Gruppe mit Webadressen.
fn fill(f: &mut Fixture, group: usize, n: usize) {
    let list = (0..n).map(|i| targets::create(&format!("https://example.org/{i}"), None).unwrap());
    f.state.groups[group].items.extend(list);
}
#[test]
fn volle_bubble_laesst_die_verknuepfung_auf_dem_desktop() {
    let mut f = Fixture::new();
    fill(&mut f, 0, 36);
    f.store.save(&mut f.state).unwrap();
    let (source, before) = (f.link(), f.state.clone());
    let (content, files) = (text(&source), count(&f.root.0));
    for force in [false, true] {
        let e = f.manager.add(&mut f.state, f.group, &source, force).unwrap_err();
        assert!(e.message.contains("36"), "{}", e.message);
    }
    // Weder Original noch Kopie noch Zustand haben sich bewegt.
    assert!(text(&source) == content && f.state == before && f.loaded() == before && count(&f.root.0) == files && f.vault.find_by_source(&source).unwrap().is_none());
    f.state.settings.extra_pages = 4;
    f.add(&source).unwrap();
    assert!(!exists(&source) && f.items().len() == 37 && is_managed(&f.target(36)));
}
#[test]
fn volle_zielbubble_nimmt_nichts_an() {
    let mut f = Fixture::new();
    f.taken();
    let (at, other) = (f.at(0), f.second());
    fill(&mut f, 1, 50);
    let before = f.state.clone();
    assert!(f.manager.transfer(&mut f.state, at, other, Some(3)).is_err() && f.state == before, "Der Eintrag bleibt in seiner Bubble");
    // Innerhalb der übervollen Bubble geht alles weiter: tauschen, hinausverschieben, entfernen.
    let at = |f: &Fixture, i: usize| At { group: other, entry: f.state.groups[1].items[i].id };
    let (a, b) = (at(&f, 0), at(&f, 49));
    f.manager.swap(&mut f.state, other, a.entry, b.entry).unwrap();
    assert!(f.state.groups[1].items[0].id == b.entry && f.state.groups[1].items.len() == 50);
    let first = f.group;
    f.manager.transfer(&mut f.state, b, first, None).unwrap();
    assert!(f.items().len() == 2 && f.state.groups[1].items.len() == 49);
}
#[test]
fn update_findet_auch_in_eine_volle_bubble_zurueck() {
    let mut f = Fixture::new();
    f.taken();
    fill(&mut f, 0, 60);
    f.state.settings.extra_pages = 0;
    let update = combine(&f.platform.desktop, "Launcher.url");
    put(&update, "[InternetShortcut]\nURL=https://example.com\nIconIndex=2");
    let at = [f.at(0)];
    assert!(f.manager.absorb(&mut f.state, &update, &at).unwrap(), "Zurückholen ersetzt nur und braucht keinen neuen Platz");
    assert!(!exists(&update) && f.items().len() == 61 && text(&f.copy(0)).contains("IconIndex=2"));
}
#[test]
fn sicherung_mit_uebervoller_bubble() {
    let mut f = Fixture::new();
    f.taken();
    fill(&mut f, 0, 70);
    f.state.settings.extra_pages = 0;
    let archive = f.root.path("voll.bubbles");
    bundle::export(&archive, &mut f.state, &f.vault).unwrap();
    let imported = bundle::read(&archive).unwrap();
    assert!(imported.state == f.state && imported.state.groups[0].items.len() == 71);
}
#[test]
fn export_auf_den_desktop() {
    let mut f = Fixture::new();
    let source = f.taken();
    let (at, target, copy) = (f.at(0), f.target(0), f.copy(0));
    assert!(!f.manager.complete_export(&mut f.state, at, false).unwrap() && f.items().len() == 1 && f.vault.owns_desktop_original(&target));
    assert!(f.failing().complete_export(&mut f.state, at, true).is_err() && f.items().len() == 1 && f.vault.owns_desktop_original(&target));
    assert!(f.manager.complete_export(&mut f.state, at, true).unwrap() && f.items().is_empty() && exists(&copy) && !exists(&source) && !f.vault.owns_desktop_original(&target));
}
#[test]
fn restore_ueberschreibt_nichts() {
    let mut f = Fixture::new();
    let source = f.taken();
    put(&source, "new user file");
    let restored = f.vault.restore(&f.target(0)).unwrap().unwrap();
    assert!(restored != source && text(&source) == "new user file" && text(&restored).contains("https://example.com"));
    assert_eq!(f.vault.restore(&f.target(0)).unwrap(), Some(restored));
    let mut f = Fixture::new();
    let long = combine(&f.platform.desktop, &("a".repeat(240) + ".url"));
    put(&long, "[InternetShortcut]\nURL=https://example.com");
    f.add(&long).unwrap();
    put(&long, "other");
    assert!(file_name(&f.vault.restore(&f.target(0)).unwrap().unwrap()).len() <= 255 && text(&long) == "other");
}
#[test]
fn restore_fehler_behaelt_eintrag() {
    let mut f = Fixture::new();
    f.taken();
    std::fs::remove_file(f.copy(0)).unwrap();
    assert!({ let a = f.at(0); f.manager.remove(&mut f.state, a) }.is_err() && f.items().len() == 1);
    let mut f = Fixture::new();
    let source = f.taken();
    assert!({ let a = f.at(0); f.failing().remove(&mut f.state, a) }.is_err() && f.items().len() == 1 && exists(&source) && exists(&f.copy(0)));
}
#[test]
fn absturz_waehrend_der_uebernahme() {
    for deleted in [false, true] {
        let mut f = Fixture::new();
        let source = f.link();
        let p = f.vault.prepare(&source, true).unwrap();
        f.state.groups[0].items.push(targets::create(&p.target, None).unwrap());
        f.store.save(&mut f.state).unwrap();
        if deleted {
            std::fs::remove_file(&source).unwrap();
        }
        let vault = Rc::new(ShortcutVault::new(&f.root.0, f.platform.clone()).unwrap());
        let m = ShortcutManager::new(vault.clone(), saver(&f.store));
        assert!(m.recover(&f.loaded()).len() == 1 && exists(&source) != deleted);
        if deleted {
            assert!(vault.restore(&p.target).unwrap() == Some(source.clone()) && exists(&source));
        }
    }
}
#[test]
fn sicherung_uebersteht_umzug_und_bringt_keine_rechte() {
    let mut f = Fixture::new();
    f.taken();
    let archive = f.root.path("backup.bubbles");
    bundle::export(&archive, &mut f.state, &f.vault).unwrap();
    let imported = bundle::read(&archive).unwrap();
    let other = Fixture::new();
    for (t, b) in &imported.payloads {
        other.vault.import_payload(t, b).unwrap();
        other.vault.import_payload(t, b).unwrap();
    }
    let target = &imported.state.groups[0].items[0].target;
    let path = other.manager.resolve(target).unwrap();
    assert!(imported.state == f.state && exists(&path) && path != f.copy(0) && !other.vault.owns_desktop_original(target) && other.vault.restore(target).unwrap().is_none());
}
#[test]
fn sicherung_blockiert_manipulierte_archive() {
    let mut f = Fixture::new();
    f.taken();
    let bad = f.root.path("bad.bubbles");
    let make = |entries: &[(&str, &[u8])]| {
        let mut z = zip::ZipWriter::new(std::fs::File::create(&bad).unwrap());
        for (n, b) in entries {
            z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b).unwrap();
        }
        z.finish().unwrap();
    };
    make(&[("../escape.url", b"")]);
    assert!(bundle::read(&bad).is_err() && !exists(&f.root.path("escape.url")));
    // Doppelte Namen: zwei gleich lange Namen schreiben und den zweiten in der Datei angleichen.
    make(&[("groups.json", b"{}"), ("groupz.json", b"{}")]);
    let mut raw = std::fs::read(&bad).unwrap();
    for i in 0..raw.len() - 11 {
        if &raw[i..i + 11] == b"groupz.json" {
            raw[i + 5] = b's';
        }
    }
    std::fs::write(&bad, raw).unwrap();
    assert!(bundle::read(&bad).is_err());
    let name = file_name(&f.copy(0)).to_string();
    let state = desktopbubbles::infra::json::write_state(&f.state);
    let digest = format!("{{\"{name}\":\"{}\"}}", desktopbubbles::infra::files::sha256(b"good"));
    let entry = format!("shortcuts/{name}");
    make(&[("groups.json", state.as_bytes()), (&entry, b"good"), ("sha256.json", digest.as_bytes())]);
    assert!(bundle::read(&bad).is_ok());
    make(&[("groups.json", state.as_bytes()), (&entry, b"corrupt"), ("sha256.json", digest.as_bytes())]);
    assert!(bundle::read(&bad).is_err());
}
#[test]
fn kennungen_erlauben_keine_pfade() {
    let f = Fixture::new();
    for t in ["bubble-link:../x.url".to_string(), "bubble-link:C:\\x.lnk".into(), format!("{MANAGED_PREFIX}{}.exe", Guid::new().n())] {
        assert!(!is_managed(&t) && f.vault.resolve(&t).is_err());
    }
}
#[test]
fn versteckte_namen_bleiben() {
    let mut f = Fixture::new();
    f.state.groups[0].show_name = false;
    f.state.settings.move_desktop_shortcuts = false;
    f.store.save(&mut f.state).unwrap();
    assert_eq!(f.loaded(), f.state);
}
#[test]
fn parken_und_abholen_mit_position() {
    let mut f = Fixture::new();
    let source = f.link();
    f.platform.at(&source, 300, 120);
    f.add(&source).unwrap();
    let target = f.target(0);
    assert!(!exists(&source));
    let park = |f: &Fixture| f.manager.park(&f.state, &mut |n| panic!("{n}")).unwrap();
    let p = park(&f);
    assert!(p.len() == 1 && p[0].path == source && exists(&source) && p[0].spot == Some((300, 120)) && park(&f)[0].path == source);
    f.vault.confirm_placement(&target, 300, 120).unwrap();
    assert!(f.manager.unpark(&f.state).unwrap().is_empty() && !exists(&source) && exists(&f.copy(0)));
    park(&f);
    f.vault.confirm_placement(&target, 300, 120).unwrap();
    f.platform.at(&source, 500, 260);
    f.manager.unpark(&f.state).unwrap();
    assert_eq!(park(&f)[0].spot, Some((500, 260)));
}
#[test]
fn geparkte_datei_veraendert_oder_geloescht() {
    let mut f = Fixture::new();
    let source = f.taken();
    f.manager.park(&f.state, &mut |_| {}).unwrap();
    std::fs::remove_file(&source).unwrap();
    assert!(f.manager.unpark(&f.state).unwrap().len() == 1 && exists(&f.copy(0)));
    assert!(f.manager.park(&f.state, &mut |_| {}).unwrap()[0].path == source && exists(&source));
    put(&source, "example.org");
    assert!(f.manager.unpark(&f.state).unwrap().len() == 1 && text(&source) == "example.org");
    assert!(f.manager.park(&f.state, &mut |_| {}).unwrap().is_empty() && exists(&f.copy(0)));
}
#[test]
fn verlegter_desktop() {
    let mut f = Fixture::new();
    let source = f.taken();
    let moved = FakePlatform::new(&f.root.path("NewDesktop"));
    let vault = Rc::new(ShortcutVault::new(&f.root.0, moved.clone()).unwrap());
    let m = ShortcutManager::new(vault.clone(), saver(&f.store));
    let p = m.park(&f.state, &mut |_| {}).unwrap().remove(0);
    assert!(p.path == combine(&moved.desktop, "Launcher.url") && exists(&p.path) && !exists(&source));
    assert!(m.unpark(&f.state).unwrap().is_empty() && !exists(&p.path));
    assert!(vault.restore(&f.target(0)).unwrap() == Some(p.path.clone()) && exists(&p.path));
}
#[test]
fn update_ersetzt_kopie_und_erbt_platz() {
    let mut f = Fixture::new();
    let source = f.link();
    f.platform.at(&source, 40, 300);
    f.add(&source).unwrap();
    f.state.groups[0].items[0].name = "Mein Name".into();
    let old = f.target(0);
    let update = combine(&f.platform.desktop, "Launcher (neu).url");
    put(&update, "[InternetShortcut]\nURL=https://example.com\nIconIndex=1");
    let at = [f.at(0)];
    assert!(f.manager.absorb(&mut f.state, &update, &at).unwrap());
    assert!(!exists(&update) && f.target(0) != old && f.items()[0].name == "Mein Name" && text(&f.copy(0)).contains("IconIndex=1") && f.loaded() == f.state);
    let p = f.manager.park(&f.state, &mut |_| {}).unwrap();
    assert!(p.len() == 1 && p[0].target == f.target(0) && p[0].spot == Some((40, 300)));
}
#[test]
fn zurueckgelegte_verknuepfung_bleibt_liegen() {
    let mut f = Fixture::new();
    f.taken();
    let restored = f.vault.restore(&f.target(0)).unwrap().unwrap();
    let at: [At; 1] = [f.at(0)];
    assert!(!f.manager.absorb(&mut f.state, &restored, &at).unwrap() && exists(&restored));
}
#[test]
fn eigener_speicher_als_dritte_kopie() {
    let f = Fixture::new();
    assert!(StateStore::new(&f.root.path("groups.json")).load().unwrap().groups.is_empty());
}
