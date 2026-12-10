use mcrs_minecraft_item_component::BuiltinKey;

use crate::HashError;
use crate::SavedError;
use crate::WireError;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Fault {
    OutOfRange(BuiltinKey),
    TooDeep,
}

impl Fault {
    pub(crate) fn into_saved(self) -> SavedError {
        match self {
            Self::OutOfRange(component) => SavedError::OutOfRange(component),
            Self::TooDeep => SavedError::TooDeep,
        }
    }

    pub(crate) fn into_hash(self) -> HashError {
        match self {
            Self::OutOfRange(component) => HashError::OutOfRange(component),
            Self::TooDeep => HashError::TooDeep,
        }
    }

    pub(crate) fn into_wire(self) -> WireError {
        match self {
            Self::OutOfRange(component) => WireError::OutOfRange(component),
            Self::TooDeep => WireError::TooDeep,
        }
    }
}
