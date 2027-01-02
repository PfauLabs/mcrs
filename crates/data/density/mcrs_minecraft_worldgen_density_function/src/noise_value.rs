use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize};
use std::hash::{Hash, Hasher};

pub const MAX_REASONABLE_NOISE_VALUE: f32 = 1_000_000.0;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct NoiseValue(pub f32);

impl PartialEq for NoiseValue {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_bits() == other.0.to_bits()
    }
}

impl Eq for NoiseValue {}

impl Hash for NoiseValue {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.to_bits().hash(state);
    }
}

impl NoiseValue {
    fn new(value: f64) -> Option<Self> {
        let narrowed = value as f32;
        (-MAX_REASONABLE_NOISE_VALUE..=MAX_REASONABLE_NOISE_VALUE)
            .contains(&narrowed)
            .then_some(NoiseValue(narrowed))
    }
}

impl<'de> Deserialize<'de> for NoiseValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = f64::deserialize(deserializer)?;
        Self::new(value).ok_or_else(|| {
            D::Error::custom(format_args!(
                "Value must be within range [-{MAX_REASONABLE_NOISE_VALUE};{MAX_REASONABLE_NOISE_VALUE}]: {value}"
            ))
        })
    }
}

impl From<f32> for NoiseValue {
    fn from(value: f32) -> Self {
        NoiseValue(value)
    }
}
