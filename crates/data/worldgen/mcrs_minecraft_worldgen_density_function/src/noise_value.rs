use serde::{Deserialize, Serialize};
use std::hash::{Hash, Hasher};

pub const MAX_REASONABLE_NOISE_VALUE: f32 = 1_000_000.0;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(try_from = "f64")]
pub struct NoiseValue(pub f64);

impl PartialEq for NoiseValue {
    fn eq(&self, other: &Self) -> bool {
        (self.0 as f32).to_bits() == (other.0 as f32).to_bits()
    }
}

impl Eq for NoiseValue {}

impl Hash for NoiseValue {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (self.0 as f32).to_bits().hash(state);
    }
}

impl TryFrom<f64> for NoiseValue {
    type Error = String;

    fn try_from(value: f64) -> Result<Self, Self::Error> {
        let narrowed = value as f32;
        if !(-MAX_REASONABLE_NOISE_VALUE..=MAX_REASONABLE_NOISE_VALUE).contains(&narrowed) {
            return Err(format!(
                "Value must be within range [-{MAX_REASONABLE_NOISE_VALUE};{MAX_REASONABLE_NOISE_VALUE}]: {value}"
            ));
        }
        Ok(NoiseValue(value))
    }
}

impl From<f32> for NoiseValue {
    fn from(value: f32) -> Self {
        NoiseValue(value.to_string().parse().unwrap_or(f64::from(value)))
    }
}
