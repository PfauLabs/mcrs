use core::fmt;

use glam::DVec3;
use mcrs_minecraft_dispatch::{Buffered, BufferedValue};
use mcrs_minecraft_environment_attribute::{
    AttributeReadError, AttributeType, AttributeValue, PlainValue, default_value, info,
};
use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use serde::Deserialize;

use crate::loot_world::EnvironmentView;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(try_from = "AttributeCheckFile")]
pub struct AttributeCheck {
    attribute: EnvironmentAttribute,
    value: AttributeValue,
    matches_default: bool,
}

#[derive(Deserialize)]
struct AttributeCheckFile {
    attribute: EnvironmentAttribute,
    value: BufferedValue,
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
        if !accepts(kind, file.value.view().value()) {
            return Err(AttributeCheckError::ValueType(kind));
        }
        let value = AttributeValue::read(kind, file.value.view())?;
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

    pub fn matches<W: EnvironmentView>(&self, world: &W, origin: Option<DVec3>) -> bool {
        let read = if info(self.attribute).positional {
            origin.and_then(|origin| world.environment_value(self.attribute, Some(origin)))
        } else {
            world.environment_value(self.attribute, None)
        };
        match read {
            Some(value) => same_value(&value, &self.value),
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

fn accepts(kind: AttributeType, value: &Buffered) -> bool {
    use AttributeType as T;
    let boolean = matches!(value, Buffered::Bool(_));
    let number = matches!(
        value,
        Buffered::I8(_)
            | Buffered::I16(_)
            | Buffered::I32(_)
            | Buffered::I64(_)
            | Buffered::U8(_)
            | Buffered::U16(_)
            | Buffered::U32(_)
            | Buffered::U64(_)
            | Buffered::F32(_)
            | Buffered::F64(_)
    );
    let string = matches!(value, Buffered::Str(_));
    let object = matches!(value, Buffered::Map(_));
    let list = matches!(value, Buffered::Seq(_) | Buffered::Array(..));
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
