//! Kern ohne Oberfläche: Zustand, Farben, Geometrie, Ziele, Sprache.
pub mod color;
pub mod cpu;
pub mod fault;
pub mod geometry;
pub mod icons;
pub mod loc;
pub mod model;
pub mod pages;
pub mod spring;
pub mod targets;
pub mod text;
pub mod theme;

pub use color::ColorValue;
pub use fault::{Fault, Kind, Res};
pub use geometry::PixelRect;
pub use model::{AppEntry, BubbleGroup, BubbleSettings, BubbleState, Guid, Part, Style};
pub use spring::Spring;
