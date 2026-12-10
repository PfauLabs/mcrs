use core::fmt;
use core::fmt::Display;

use mcrs_minecraft_item_component_key::component_type::ComponentType;

use serde::de;
use serde::ser;

use crate::name_table::NameTable;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeError {
    UnexpectedEnd,
    Malformed,
    BadShape(ComponentType),
    UnknownComponentType(i32),
    UnknownEntry {
        component: ComponentType,
        table: NameTable,
    },
    UnknownTag {
        component: ComponentType,
        table: NameTable,
    },
    TooDeep,
}

impl fmt::Display for ShapeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEnd => formatter.write_str("the value ends early"),
            Self::Malformed => formatter.write_str("a count or a type id is not a var-int"),
            Self::BadShape(component) => {
                write!(
                    formatter,
                    "the value of type {} does not match its shape",
                    component.0
                )
            }
            Self::UnknownComponentType(id) => {
                write!(formatter, "no component type has the id {id}")
            }
            Self::UnknownEntry { component, table } => write!(
                formatter,
                "the value of type {} names an unknown entry of {table:?}",
                component.0
            ),
            Self::UnknownTag { component, table } => write!(
                formatter,
                "the value of type {} names an unknown tag of {table:?}",
                component.0
            ),
            Self::TooDeep => formatter.write_str("the value is deeper than 512 levels"),
        }
    }
}

impl core::error::Error for ShapeError {}

impl ser::Error for ShapeError {
    fn custom<T: Display>(_message: T) -> Self {
        Self::Malformed
    }
}

impl de::Error for ShapeError {
    fn custom<T: Display>(_message: T) -> Self {
        Self::Malformed
    }
}
