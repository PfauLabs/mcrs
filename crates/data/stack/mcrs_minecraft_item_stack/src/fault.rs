use crate::SavedError;
use crate::WireError;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Fault {
    TooDeep,
}

impl Fault {
    pub(crate) fn into_saved(self) -> SavedError {
        match self {
            Self::TooDeep => SavedError::TooDeep,
        }
    }

    pub(crate) fn into_wire(self) -> WireError {
        match self {
            Self::TooDeep => WireError::TooDeep,
        }
    }
}
