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
            ShapeError::QuotaExceeded => Self::QuotaExceeded,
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
        match error.kind {
            ErrorKind::UnexpectedEnd => Self::UnexpectedEnd,
            _ => Self::Malformed,
        }
    }
}

impl WireError {
    const fn reason(&self) -> &'static str {
        match self {
            Self::UnexpectedEnd => "the input ends inside the stack",
            Self::Malformed => "the frame of the stack is malformed",
            Self::CountOutOfRange => "the count is larger than 99",
            Self::EmptyStack => "the format has no form for the empty stack",
            Self::UnknownItem(_) => "an item id names no item",
            Self::UnknownComponentType(_) => "a type id names no component type",
            Self::RepeatedComponentType(_) => "the patch holds a component type two times",
            Self::BadLength(_) => "a component does not match its length prefix",
            Self::BadShape(_) => "a component does not match its wire shape",
            Self::TooLong => "a component or a list is too long for a VarInt",
            Self::TooManyEntries => "a list of the hashed stack has more than 256 entries",
            Self::UnknownWireEntry { .. } => "a component value names an unknown entry",
            Self::UnknownWireTag { .. } => "a component value names an unknown tag",
            Self::UnnamedId(_) => "a numeric id has no name",
            Self::SavedValueOnly => {
                "the patch holds an undecoded saved component, which has no wire form"
            }
            Self::RemovalInCost => "an item cost has no form for a removal of a component",
            Self::TooDeep => "the saved form of the stack is nested too deep",
            Self::QuotaExceeded => "the network NBT exceeds its budget",
        }
    }
}

impl fmt::Display for WireError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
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
            _ => formatter.write_str(self.reason()),
        }
    }
}

impl Error for WireError {}

impl From<WireError> for mcrs_minecraft_wire::Error {
    fn from(error: WireError) -> Self {
        match error {
            WireError::UnexpectedEnd => ErrorKind::UnexpectedEnd.into(),
            WireError::UnknownItem(tag) => ErrorKind::UnknownTag { ty: "item", tag }.into(),
            WireError::UnknownComponentType(tag) => ErrorKind::UnknownTag {
                ty: "data_component_type",
                tag,
            }
            .into(),
            other => Self::invalid(other.reason()),
        }
    }
}
