//! Startet das fertige Programm im Messmodus und prüft den Endcode. Zeigt etwa 20 s lang Test-Miniaturen,
//! läuft deshalb nur auf Wunsch: cargo test --test ende -- --ignored
use std::process::Command;

#[test]
#[ignore = "zeigt Fenster"]
fn sauberes_ende() {
    for background in [true, false] {
        let data = std::env::temp_dir().join(format!("DesktopBubbles-ende-{}-{background}", std::process::id()));
        std::fs::create_dir_all(&data).unwrap();
        let groups = r#"{"SchemaVersion":6,"Groups":[{"Id":"11111111-1111-1111-1111-111111111111","Name":"Test","X":300,"Y":300}]}"#;
        std::fs::write(data.join("groups.json"), groups).unwrap();
        let mut run = Command::new(env!("CARGO_BIN_EXE_DesktopBubbles"));
        run.args(["--measure-idle", "--data-dir"]).arg(&data);
        if background {
            run.arg("--background");
        }
        assert_eq!(run.status().unwrap().code(), Some(0), "background={background}");
    }
}
