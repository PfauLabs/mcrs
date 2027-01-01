use core::fmt;
use core::fmt::Display;

use mcrs_minecraft_item_component_key::component_type::ComponentType;

use serde::de;
use serde::ser;

use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource::ResourceLocationBuf;

use crate::name_table::NameTable;
use crate::shape::RootId;

#[derive(Clone, Debug, PartialEq, Eq)]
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
        name: Option<ResourceLocationBuf>,
    },
    TooDeep,
    QuotaExceeded,
    TooManyNestedEvents {
        max: u8,
    },
    NoValue {
        root: RootId,
        field: &'static str,
    },
    Root {
        root: RootId,
        fault: ShapeFault,
        name: Option<ResourceLocationBuf>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeFault {
    BadShape,
    UnknownEntry(NameTable),
    UnknownTag(NameTable),
}

impl ShapeError {
    pub fn bad_shape(root: RootId) -> Self {
        match root {
            RootId::Component(component) => Self::BadShape(component),
            RootId::Predicate(_) | RootId::Named(_) => Self::Root {
                root,
                fault: ShapeFault::BadShape,
                name: None,
            },
        }
    }

    pub fn unknown_entry(root: RootId, table: NameTable) -> Self {
        match root {
            RootId::Component(component) => Self::UnknownEntry { component, table },
            RootId::Predicate(_) | RootId::Named(_) => Self::Root {
                root,
                fault: ShapeFault::UnknownEntry(table),
                name: None,
            },
        }
    }

    pub fn unknown_tag(root: RootId, table: NameTable) -> Self {
        match root {
            RootId::Component(component) => Self::UnknownTag {
                component,
                table,
                name: None,
            },
            RootId::Predicate(_) | RootId::Named(_) => Self::Root {
                root,
                fault: ShapeFault::UnknownTag(table),
                name: None,
            },
        }
    }

    pub fn naming(self, unknown: ResourceLocation<'_>) -> Self {
        match self {
            Self::Root { root, fault, .. } => Self::Root {
                root,
                fault,
                name: Some(unknown.to_buf()),
            },
            Self::UnknownTag {
                component, table, ..
            } => Self::UnknownTag {
                component,
                table,
                name: Some(unknown.to_buf()),
            },
            other => other,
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
            Self::UnknownTag {
                component,
                table,
                name,
            } => {
                write!(
                    formatter,
                    "the value of type {} names an unknown tag of {table:?}",
                    component.0
                )?;
                match name {
                    Some(name) => write!(formatter, ": {name}"),
                    None => Ok(()),
                }
            }
            Self::QuotaExceeded => formatter.write_str("the network NBT exceeds its budget"),
            Self::TooDeep => formatter.write_str("the value is deeper than 512 levels"),
            Self::TooManyNestedEvents { max } => {
                write!(formatter, "the value nests more than {max} events")
            }
            Self::NoValue { root, field } => write!(
                formatter,
                "the value of {root:?} leaves out {field}, whose default the table does not state"
            ),
            Self::Root { root, fault, name } => {
                match fault {
                    ShapeFault::BadShape => {
                        write!(formatter, "the value of {root:?} does not match its shape")?;
                    }
                    ShapeFault::UnknownEntry(table) => write!(
                        formatter,
                        "the value of {root:?} names an unknown entry of {table:?}"
                    )?,
                    ShapeFault::UnknownTag(table) => write!(
                        formatter,
                        "the value of {root:?} names an unknown tag of {table:?}"
                    )?,
                }
                match name {
                    Some(name) => write!(formatter, ": {name}"),
                    None => Ok(()),
                }
            }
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
