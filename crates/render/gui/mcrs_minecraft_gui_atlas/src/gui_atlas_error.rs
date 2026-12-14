use core::error::Error;
use core::fmt;

use mcrs_minecraft_resource_pack::{PackError, PngError};

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum GuiAtlasError {
    Pack(PackError),
    Png { path: String, error: PngError },
    NoGlint,
}

impl fmt::Display for GuiAtlasError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pack(error) => write!(formatter, "the GUI textures: {error}"),
            Self::Png { path, error } => {
                write!(formatter, "the GUI textures: cannot decode {path}: {error}")
            }
            Self::NoGlint => formatter.write_str("the GUI atlas lists no glint"),
        }
    }
}

impl Error for GuiAtlasError {}

impl From<PackError> for GuiAtlasError {
    fn from(error: PackError) -> Self {
        Self::Pack(error)
    }
}
