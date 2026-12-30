use core::error::Error;
use core::fmt;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::RootId;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_wire::ErrorKind;

use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_resource::ResourceLocationBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WireError {
    UnexpectedEnd,
    Malformed,
    CountOutOfRange,
    EmptyStack,
    UnknownItem(i32),
    UnknownComponentType(i32),
    RepeatedComponentType(ComponentType),
    BadLength(ComponentType),
    BadShape(ComponentType),
    TooLong,
    TooManyEntries,
    UnknownWireEntry {
        component: ComponentType,
        table: NameTable,
    },
    UnknownWireTag {
        component: ComponentType,
        table: NameTable,
        name: Option<ResourceLocationBuf>,
    },
    UnnamedId(NameTable),
    SavedValueOnly,
    RemovalInCost,
    TooDeep,
    QuotaExceeded,
}

impl WireError {
    pub(crate) fn of_shape(error: ShapeError) -> Self {
        match error {
            ShapeError::UnexpectedEnd => Self::UnexpectedEnd,
            ShapeError::NoValue {
                root: RootId::Component(component),
                ..
            }
            | ShapeError::BadShape(component) => Self::BadShape(component),
            ShapeError::Malformed | ShapeError::NoValue { .. } | ShapeError::Root { .. } => {
                Self::Malformed
            }
            ShapeError::UnknownComponentType(id) => Self::UnknownComponentType(id),
            ShapeError::TooDeep | ShapeError::TooManyNestedEvents { .. } => Self::TooDeep,
            ShapeError::UnknownEntry { component, table } => {
                Self::UnknownWireEntry { component, table }
            }
            ShapeError::UnknownTag {
                component,
                table,
                name,
            } => Self::UnknownWireTag {
                component,
                table,
                name,
            },
        }
    }

    pub(crate) fn of_frame(error: &mcrs_minecraft_wire::Error) -> Self {
        match error.kind() {
            ErrorKind::UnexpectedEnd => Self::UnexpectedEnd,
            _ => Self::Malformed,
        }
    }
}

impl fmt::Display for WireError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEnd => formatter.write_str("the input ends inside the stack"),
            Self::Malformed => formatter.write_str("the frame of the stack is malformed"),
            Self::CountOutOfRange => formatter.write_str("the count is larger than 99"),
            Self::EmptyStack => formatter.write_str("the format has no form for the empty stack"),
            Self::UnknownItem(id) => write!(formatter, "the item id {id} names no item"),
            Self::UnknownComponentType(id) => {
                write!(formatter, "the type id {id} names no component type")
            }
            Self::RepeatedComponentType(component_type) => write!(
                formatter,
                "the patch holds the component type {} two times",
                component_type.0
            ),
            Self::BadLength(component_type) => write!(
                formatter,
                "a component of type {} does not match its length prefix",
                component_type.0
            ),
            Self::BadShape(component_type) => write!(
                formatter,
                "a component of type {} does not match its wire shape",
                component_type.0
            ),
            Self::TooLong => formatter.write_str("a component or a list is too long for a VarInt"),
            Self::TooManyEntries => {
                formatter.write_str("a list of the hashed stack has more than 256 entries")
            }
            Self::UnknownWireEntry { component, table } => write!(
                formatter,
                "the value of component type {} names an unknown entry of {table:?}",
                component.0
            ),
            Self::UnknownWireTag {
                component,
                table,
                name,
            } => {
                write!(
                    formatter,
                    "the value of component type {} names an unknown tag of {table:?}",
                    component.0
                )?;
                match name {
                    Some(name) => write!(formatter, ": {name}"),
                    None => Ok(()),
                }
            }
            Self::UnnamedId(table) => write!(formatter, "a numeric id has no name in {table:?}"),
            Self::SavedValueOnly => formatter
                .write_str("the patch holds an undecoded saved component, which has no wire form"),
            Self::RemovalInCost => {
                formatter.write_str("an item cost has no form for a removal of a component")
            }
            Self::TooDeep => formatter.write_str("the saved form of the stack is nested too deep"),
            Self::QuotaExceeded => formatter.write_str("the network NBT exceeds its budget"),
        }
    }
}

impl Error for WireError {}
