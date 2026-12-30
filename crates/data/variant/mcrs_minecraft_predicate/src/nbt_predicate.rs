use mcrs_minecraft_data_value::{DataKind, DataValue};
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Debug, Default)]
pub(crate) struct NbtPredicate(pub(crate) NbtCompound);

impl PartialEq for NbtPredicate {
    fn eq(&self, other: &Self) -> bool {
        mcrs_minecraft_snbt::write_compound(&self.0)
            == mcrs_minecraft_snbt::write_compound(&other.0)
    }
}

impl Serialize for NbtPredicate {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&mcrs_minecraft_snbt::write_compound(&self.0))
    }
}

impl<'de> Deserialize<'de> for NbtPredicate {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = DataValue::deserialize(d)?;
        if let Some(text) = value.as_ref().as_str() {
            return mcrs_minecraft_snbt::parse_compound(text)
                .map(NbtPredicate)
                .map_err(D::Error::custom);
        }
        if value.as_ref().kind() != DataKind::Map {
            return Err(D::Error::custom("expected a compound or its SNBT text"));
        }
        value.read::<NbtCompound, D::Error>().map(NbtPredicate)
    }
}
