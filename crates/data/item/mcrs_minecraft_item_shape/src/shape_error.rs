use core::fmt;

use mcrs_minecraft_item_component_key::component_type::ComponentType;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeError {
    UnexpectedEnd,
    Malformed,
    BadShape(ComponentType),
    UnknownComponentType(i32),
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
            Self::TooDeep => formatter.write_str("the value is deeper than 512 levels"),
        }
    }
}

impl core::error::Error for ShapeError {}
