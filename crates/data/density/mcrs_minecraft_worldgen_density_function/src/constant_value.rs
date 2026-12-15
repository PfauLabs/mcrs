use crate::noise_value::NoiseValue;
use serde::{Deserialize, Serialize};

#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConstantValue {
    pub value: NoiseValue,
}

impl From<f64> for ConstantValue {
    #[inline]
    fn from(value: f64) -> Self {
        ConstantValue {
            value: NoiseValue(value as f32),
        }
    }
}

pub(crate) mod bare_value {
    use super::ConstantValue;
    use crate::noise_value::NoiseValue;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(
        value: &ConstantValue,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        value.value.0.serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<ConstantValue, D::Error> {
        NoiseValue::deserialize(deserializer).map(|value| ConstantValue { value })
    }
}
