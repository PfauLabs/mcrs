use crate::kind::AttributeType;
use crate::operation::Operation;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum AttributeReadError {
    #[error("expected {0}")]
    Expected(&'static str),
    #[error("expected a value or an object with `modifier` and `argument`, for a {0:?} attribute")]
    ExpectedValueOrModifier(AttributeType),
    #[error("missing `{0}`")]
    Missing(&'static str),
    #[error("`modifier` is not a string")]
    ModifierNotString,
    #[error("unknown modifier `{0}`")]
    UnknownModifier(String),
    #[error("the modifier `{0}` does not apply to this attribute")]
    ModifierMismatch(Operation),
    #[error("`{name}` {value} is not in range [0; 1]")]
    NotUnit { name: &'static str, value: f32 },
    #[error("{value} is not in range [{min}; {max}]")]
    OutOfRange { value: f32, min: f32, max: f32 },
    #[error("{0}")]
    Decode(String),
}
