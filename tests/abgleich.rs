//! Nur lesender Abgleich mit dem Weg des Originals (WScript.Shell, Shell.Application).
//! Läuft nur auf Wunsch: `ABGLEICH_ZIEL=<Datei> cargo test --test abgleich -- --ignored`
use desktopbubbles::win::shell;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

fn links(folder: &std::path::Path, out: &mut Vec<String>) {
    for e in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            links(&p, out);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
            out.push(p.to_string_lossy().into_owned());
        }
    }
}
#[test]
#[ignore]
fn startmenue_und_store_apps() {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let mut list = vec![];
    for root in ["APPDATA", "ProgramData"] {
        links(&std::path::Path::new(&std::env::var(root).unwrap()).join("Microsoft\\Windows\\Start Menu"), &mut list);
    }
    let mut out = String::new();
    for path in list {
        let line = match shell::read_link(&path) {
            Ok(l) => format!("L\t{path}\t{}\t{}\t{}", l.target, l.arguments, l.folder),
            Err(_) => format!("F\t{path}"),
        };
        out += &(line + "\n");
    }
    for a in shell::store_apps().unwrap() {
        out += &format!("A\t{}\t{}\n", a.name, a.target);
    }
    std::fs::write(std::env::var("ABGLEICH_ZIEL").unwrap(), out).unwrap();
}
