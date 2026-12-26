use core::fmt;

use mcrs_minecraft_data_value::{DataKind, DataValue, DataValueRef};
use mcrs_minecraft_environment_attribute::{
    AttributeReadError, AttributeType, AttributeValue, PlainValue, default_value, info,
};
use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(try_from = "AttributeCheckFile")]
pub struct AttributeCheck {
    attribute: EnvironmentAttribute,
    value: AttributeValue,
    #[serde(skip_serializing)]
    matches_default: bool,
}

#[derive(Deserialize)]
struct AttributeCheckFile {
    attribute: EnvironmentAttribute,
    value: DataValue,
}

#[derive(Debug, Clone, PartialEq)]
enum AttributeCheckError {
    ValueType(AttributeType),
    Value(AttributeReadError),
}

impl fmt::Display for AttributeCheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ValueType(kind) => {
                write!(f, "the value is not of the attribute type {kind:?}")
            }
            Self::Value(error) => error.fmt(f),
        }
    }
}

impl core::error::Error for AttributeCheckError {}

impl From<AttributeReadError> for AttributeCheckError {
    fn from(error: AttributeReadError) -> Self {
        Self::Value(error)
    }
}

impl TryFrom<AttributeCheckFile> for AttributeCheck {
    type Error = AttributeCheckError;

    fn try_from(file: AttributeCheckFile) -> Result<Self, AttributeCheckError> {
        let kind = info(file.attribute).kind;
        if !accepts(kind, file.value.as_ref()) {
            return Err(AttributeCheckError::ValueType(kind));
        }
        let value = AttributeValue::read(kind, file.value.as_ref())?;
        Ok(AttributeCheck {
            attribute: file.attribute,
            matches_default: same_value(&default_value(file.attribute), &value),
            value,
        })
    }
}

impl AttributeCheck {
    pub fn positional(&self) -> bool {
        info(self.attribute).positional
    }

    pub fn attribute(&self) -> EnvironmentAttribute {
        self.attribute
    }

    pub fn matches_value(&self, read: Option<&AttributeValue>) -> bool {
        match read {
            Some(value) => same_value(value, &self.value),
            None => self.matches_default,
        }
    }
}

fn same_value(first: &AttributeValue, second: &AttributeValue) -> bool {
    use AttributeValue as V;
    use PlainValue as P;
    match (first, second) {
        (V::Plain(P::Float(first)), V::Plain(P::Float(second))) => {
            first.to_bits() == second.to_bits()
        }
        (V::Plain(P::Rgb(first)), V::Plain(P::Rgb(second))) => same_bits(first, second),
        (V::Plain(P::Argb(first)), V::Plain(P::Argb(second))) => same_bits(first, second),
        (V::AmbientParticles(first), V::AmbientParticles(second)) => {
            first.len() == second.len()
                && first.iter().zip(second).all(|(first, second)| {
                    first.probability.to_bits() == second.probability.to_bits()
                        && first.particle == second.particle
                })
        }
        _ => first == second,
    }
}

fn same_bits(first: &[f32], second: &[f32]) -> bool {
    first
        .iter()
        .map(|value| value.to_bits())
        .eq(second.iter().map(|value| value.to_bits()))
}

fn accepts(kind: AttributeType, value: DataValueRef<'_>) -> bool {
    use AttributeType as T;
    let boolean = value.kind() == DataKind::Bool || matches!(value.as_nbt(), Some(NbtTag::Byte(_)));
    let number = value.kind() == DataKind::Number;
    let string = value.kind() == DataKind::String;
    let object = value.kind() == DataKind::Map;
    let list = value.kind() == DataKind::List;
    match kind {
        T::Boolean => boolean,
        T::TriState => boolean || string,
        T::Float | T::AngleDegrees | T::Integer => number,
        T::RgbColor | T::ArgbColor => string || number || list,
        T::MoonPhase | T::Activity => string,
        T::BedRule | T::Particle | T::BackgroundMusic | T::AmbientSounds | T::MobSpawnSettings => {
            object
        }
        T::AmbientParticles => list,
    }
}
