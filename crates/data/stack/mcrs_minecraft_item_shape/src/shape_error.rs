use core::fmt;
use core::fmt::Display;

use mcrs_minecraft_item_component_key::component_type::ComponentType;

use serde::de;
use serde::ser;

use crate::name_table::NameTable;
use crate::shape::RootId;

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
    Root {
        root: RootId,
        fault: ShapeFault,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeFault {
    BadShape,
    UnknownEntry(NameTable),
    UnknownTag(NameTable),
}

impl ShapeError {
    pub(crate) fn bad_shape(root: RootId) -> Self {
        match root {
            RootId::Component(component) => Self::BadShape(component),
            RootId::Predicate(_) | RootId::Named(_) => Self::Root {
                root,
                fault: ShapeFault::BadShape,
            },
        }
    }

    pub(crate) fn unknown_entry(root: RootId, table: NameTable) -> Self {
        match root {
            RootId::Component(component) => Self::UnknownEntry { component, table },
            RootId::Predicate(_) | RootId::Named(_) => Self::Root {
                root,
                fault: ShapeFault::UnknownEntry(table),
            },
        }
    }

    pub(crate) fn unknown_tag(root: RootId, table: NameTable) -> Self {
        match root {
            RootId::Component(component) => Self::UnknownTag { component, table },
            RootId::Predicate(_) | RootId::Named(_) => Self::Root {
                root,
                fault: ShapeFault::UnknownTag(table),
            },
        }
    }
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
            Self::Root { root, fault } => match fault {
                ShapeFault::BadShape => {
                    write!(formatter, "the value of {root:?} does not match its shape")
                }
                ShapeFault::UnknownEntry(table) => write!(
                    formatter,
                    "the value of {root:?} names an unknown entry of {table:?}"
                ),
                ShapeFault::UnknownTag(table) => write!(
                    formatter,
                    "the value of {root:?} names an unknown tag of {table:?}"
                ),
            },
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
