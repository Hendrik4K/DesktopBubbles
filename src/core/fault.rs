//! Fehler mit derselben Einteilung wie die .NET-Ausnahmen des Originals.
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Io,
    NotFound,
    InvalidData,
    Json,
    Unauthorized,
    Argument,
    InvalidOperation,
}

#[derive(Clone, Debug)]
pub struct Fault {
    pub kind: Kind,
    pub message: String,
}
pub type Res<T> = Result<T, Fault>;

impl Fault {
    pub fn new(kind: Kind, message: impl Into<String>) -> Self {
        Self { kind, message: message.into() }
    }
    pub fn io(m: impl Into<String>) -> Self {
        Self::new(Kind::Io, m)
    }
    pub fn data(m: impl Into<String>) -> Self {
        Self::new(Kind::InvalidData, m)
    }
    pub fn argument(m: impl Into<String>) -> Self {
        Self::new(Kind::Argument, m)
    }
    pub fn operation(m: impl Into<String>) -> Self {
        Self::new(Kind::InvalidOperation, m)
    }
    /// IOException, FileNotFoundException, UnauthorizedAccessException
    pub fn is_file(&self) -> bool {
        matches!(self.kind, Kind::Io | Kind::NotFound | Kind::Unauthorized)
    }
    /// Zusätzlich InvalidDataException
    pub fn is_storage(&self) -> bool {
        self.is_file() || self.kind == Kind::InvalidData
    }
    /// Zusätzlich JsonException
    pub fn is_readable_state(&self) -> bool {
        self.is_storage() || self.kind == Kind::Json
    }
}
impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for Fault {}
impl From<std::io::Error> for Fault {
    fn from(e: std::io::Error) -> Self {
        let kind = match e.kind() {
            std::io::ErrorKind::NotFound => Kind::NotFound,
            std::io::ErrorKind::PermissionDenied => Kind::Unauthorized,
            _ => Kind::Io,
        };
        Self::new(kind, e.to_string())
    }
}
impl From<windows::core::Error> for Fault {
    fn from(e: windows::core::Error) -> Self {
        let kind = match e.code().0 as u32 {
            0x80070005 => Kind::Unauthorized,
            0x80070002 | 0x80070003 => Kind::NotFound,
            _ => Kind::Io,
        };
        Self::new(kind, format!("{} (0x{:08X})", e.message().trim(), e.code().0 as u32))
    }
}
