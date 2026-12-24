//! Symbol, Manifest und Versionsangaben der EXE.
use std::path::PathBuf;
use std::process::Command;
use std::{env, fs};

fn main() {
    for f in ["build.rs", "assets/DesktopBubbles.ico", "assets/app.manifest", "src/app.rs"] {
        println!("cargo:rerun-if-changed={f}");
    }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    fs::copy("assets/DesktopBubbles.ico", out.join("app.ico")).unwrap();
    fs::copy("assets/app.manifest", out.join("app.manifest")).unwrap();
    // Die sichtbare Version steht nur an einer Stelle: in app.rs.
    let source = fs::read_to_string("src/app.rs").unwrap();
    let version = source.split("VERSION: &str = \"").nth(1).and_then(|s| s.split('"').next()).expect("VERSION in app.rs");
    let numbers: Vec<String> = version.split('.').map(|p| p.parse::<u16>().unwrap().to_string()).collect();
    let (comma, dot) = (numbers.join(","), numbers.join("."));
    let rc = format!(
        r#"1 ICON "app.ico"
1 24 "app.manifest"
1 VERSIONINFO
FILEVERSION {comma}
PRODUCTVERSION {comma}
FILEOS 0x40004
FILETYPE 1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "000004B0"
    BEGIN
      VALUE "CompanyName", "DesktopBubbles"
      VALUE "FileDescription", "DesktopBubbles"
      VALUE "FileVersion", "{dot}"
      VALUE "InternalName", "DesktopBubbles"
      VALUE "OriginalFilename", "DesktopBubbles.exe"
      VALUE "ProductName", "DesktopBubbles"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0, 1200
  END
END
"#
    );
    fs::write(out.join("app.rc"), rc).unwrap();
    let done = Command::new("windres").current_dir(&out).args(["app.rc", "-O", "coff", "-o", "app.o"]).status().expect("windres fehlt");
    assert!(done.success(), "windres ist gescheitert");
    println!("cargo:rustc-link-arg-bins={}", out.join("app.o").display());
}
