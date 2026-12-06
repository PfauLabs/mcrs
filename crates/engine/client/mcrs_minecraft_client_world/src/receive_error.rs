use std::fmt;

use mcrs_minecraft_game_registries::DeclarationError;
use mcrs_minecraft_registries::Diagnostics;

#[derive(Debug)]
pub enum ReceiveError {
    Declarations(DeclarationError),
    Registries(Diagnostics),
}

impl fmt::Display for ReceiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReceiveError::Declarations(error) => error.fmt(f),
            ReceiveError::Registries(diagnostics) => {
                write!(f, "registry load failed:\n{diagnostics}")
            }
        }
    }
}

impl core::error::Error for ReceiveError {}

impl From<DeclarationError> for ReceiveError {
    fn from(error: DeclarationError) -> Self {
        ReceiveError::Declarations(error)
    }
}
