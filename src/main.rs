#![windows_subsystem = "windows"]
fn main() {
    std::process::exit(desktopbubbles::start::run(std::env::args().skip(1).collect()));
}
