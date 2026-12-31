use alloc::string::{String, ToString};
use bevy_math::DVec3;
use mcrs_minecraft_engine_shared::PersistedForm;
use mcrs_minecraft_motion_state::{Rotation, Transform};
use mcrs_minecraft_nbt::Number;
use mcrs_minecraft_nbt::{NbtTag, TagRef};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

const MAX_LOADED_XZ: f64 = 30_000_512.0;
const MAX_LOADED_Y: f64 = 20_000_000.0;

#[derive(Serialize, Deserialize)]
pub struct SavedTransform {
    #[serde(
        rename = "Pos",
        default,
        deserialize_with = "saved_numbers",
        skip_serializing_if = "Option::is_none"
    )]
    pub pos: Option<[f64; 3]>,
    #[serde(
        rename = "Rotation",
        default,
        deserialize_with = "saved_angles",
        skip_serializing_if = "Option::is_none"
    )]
    pub rotation: Option<[f32; 2]>,
}

#[derive(Debug, thiserror::Error)]
#[error("Pos {0} has a NaN")]
pub struct NanPos(DVec3);

impl SavedTransform {
    pub fn translation(&self) -> Result<Option<DVec3>, NanPos> {
        const MAX_LOADED: DVec3 = DVec3::new(MAX_LOADED_XZ, MAX_LOADED_Y, MAX_LOADED_XZ);
        let Some(pos) = self.pos.map(DVec3::from_array) else {
            return Ok(None);
        };
        if pos.is_nan() {
            return Err(NanPos(pos));
        }
        Ok(Some(pos.clamp(-MAX_LOADED, MAX_LOADED)))
    }
}

fn saved_numbers<'de, D: Deserializer<'de>, const N: usize>(
    deserializer: D,
) -> Result<Option<[f64; N]>, D::Error> {
    let NbtTag::List(entries) = <NbtTag as Deserialize>::deserialize(deserializer)? else {
        return Ok(None);
    };
    let mut numbers = entries
        .iter()
        .filter_map(TagRef::as_number)
        .map(Number::to_f64);
    let mut saved = [0.0; N];
    for slot in &mut saved {
        let Some(number) = numbers.next() else {
            return Ok(None);
        };
        *slot = number;
    }
    Ok(Some(saved))
}

fn saved_angles<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<[f32; 2]>, D::Error> {
    Ok(saved_numbers(deserializer)?.map(|angles| angles.map(|angle| angle as f32)))
}

impl PersistedForm<Transform> for SavedTransform {
    fn from_value(transform: &Transform) -> Self {
        Self {
            pos: Some(transform.translation.to_array()),
            rotation: Some([transform.rotation.yaw(), transform.rotation.pitch()]),
        }
    }

    fn into_value(self) -> Result<Transform, String> {
        let [yaw, pitch] = self.rotation.unwrap_or_default();
        Ok(Transform {
            translation: self
                .translation()
                .map_err(|error| error.to_string())?
                .unwrap_or_default(),
            rotation: Rotation::new(yaw, pitch),
        })
    }
}

pub(crate) fn serialize<S: Serializer>(
    transform: &Transform,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    SavedTransform::from_value(transform).serialize(serializer)
}

pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Transform, D::Error> {
    SavedTransform::deserialize(deserializer)?
        .into_value()
        .map_err(serde::de::Error::custom)
}
