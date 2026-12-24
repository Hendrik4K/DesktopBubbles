/// Text in der eingestellten Sprache mit eingesetzten Werten.
#[macro_export]
macro_rules! tr {
    ($de:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::core::loc::english() { format!($en $(, $arg)*) } else { format!($de $(, $arg)*) }
    };
}
pub mod core;
pub mod infra;
pub mod win;
pub mod app;
pub mod diagnostics;
pub mod duplicates;
pub mod start;
pub mod ui;
pub mod smoke;
