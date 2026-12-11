use core::error::Error;
use core::fmt;

use mcrs_minecraft_item_component_key::component_type::ComponentType;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum HashError {
    UnknownItem,
    UnregisteredType,
    UndecodedComponent(ComponentType),
}

impl fmt::Display for HashError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownItem => formatter.write_str("the item id names no item"),
            Self::UnregisteredType => {
                formatter.write_str("the type of a patch entry has no type id")
            }
            Self::UndecodedComponent(component_type) => write!(
                formatter,
                "the component of type {} is not decoded and has no hash here",
                component_type.0
            ),
        }
    }
}

impl Error for HashError {}
