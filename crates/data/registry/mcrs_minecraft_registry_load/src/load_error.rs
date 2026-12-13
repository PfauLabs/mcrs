use std::fmt;

use mcrs_minecraft_datapack::{Level, PackConflict, ReadError};
use mcrs_minecraft_game_registries::DeclarationError;
use mcrs_minecraft_registries::Diagnostics;

#[derive(Debug)]
pub enum RegistryLoadError {
    Read(ReadError),
    Declarations(DeclarationError),
    Pack(PackConflict),
    Load(Diagnostics),
}

impl fmt::Display for RegistryLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RegistryLoadError::Read(_) => f.write_str("cannot read the pack"),
            RegistryLoadError::Declarations(_) => {
                f.write_str("the registry declarations are invalid")
            }
            RegistryLoadError::Pack(_) => f.write_str("the data packs conflict"),
            RegistryLoadError::Load(diagnostics) => {
                let errors = diagnostics.iter().filter(|d| d.level() == Level::Error);
                write!(f, "registry load failed: {} errors", errors.count())?;
                for diagnostic in diagnostics.iter() {
                    write!(f, "\n{:?}: {diagnostic}", diagnostic.level())?;
                }
                Ok(())
            }
        }
    }
}

impl core::error::Error for RegistryLoadError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            RegistryLoadError::Read(error) => Some(error),
            RegistryLoadError::Declarations(error) => Some(error),
            RegistryLoadError::Pack(conflict) => Some(conflict),
            RegistryLoadError::Load(_) => None,
        }
    }
}

impl From<ReadError> for RegistryLoadError {
    fn from(error: ReadError) -> Self {
        RegistryLoadError::Read(error)
    }
}
