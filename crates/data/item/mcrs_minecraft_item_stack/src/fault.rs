use mcrs_minecraft_item_component::BuiltinKey;
use mcrs_minecraft_item_component_key::component_type::ComponentType;

use crate::HashError;
use crate::SavedError;
use crate::WireError;
use mcrs_minecraft_item_shape::NameTable;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Fault {
    BadValue(BuiltinKey),
    OutOfRange(BuiltinKey),
    UnnamedId {
        component: BuiltinKey,
        table: NameTable,
    },
    TooDeep,
    WireValueOnly {
        component: BuiltinKey,
        component_type: ComponentType,
    },
}

impl Fault {
    pub(crate) fn into_saved(self) -> SavedError {
        match self {
            Self::BadValue(component) => SavedError::BadValue(component),
            Self::OutOfRange(component) => SavedError::OutOfRange(component),
            Self::UnnamedId { table, .. } => SavedError::UnnamedId(table),
            Self::TooDeep => SavedError::TooDeep,
            Self::WireValueOnly { component_type, .. } => SavedError::WireValueOnly(component_type),
        }
    }

    pub(crate) fn into_hash(self) -> HashError {
        match self {
            Self::BadValue(component) => HashError::BadValue(component),
            Self::OutOfRange(component) => HashError::OutOfRange(component),
            Self::UnnamedId { component, table } => HashError::UnknownEntry { component, table },
            Self::TooDeep => HashError::TooDeep,
            Self::WireValueOnly { component_type, .. } => {
                HashError::UndecodedComponent(component_type)
            }
        }
    }

    pub(crate) fn into_wire(self) -> WireError {
        match self {
            Self::BadValue(component) => WireError::BadValue(component),
            Self::OutOfRange(component) => WireError::OutOfRange(component),
            Self::UnnamedId { component, table } => WireError::UnknownEntry { component, table },
            Self::TooDeep => WireError::TooDeep,
            Self::WireValueOnly { component, .. } => WireError::BadValue(component),
        }
    }
}
