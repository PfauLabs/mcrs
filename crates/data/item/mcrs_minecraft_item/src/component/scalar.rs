use mcrs_minecraft_codec::{NonNegativeInt, PositiveInt, float_value, int_value};
use serde::de::Error as _;
use serde::ser::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::component::common::RgbInt;
use crate::wire::var_int_wire;
use mcrs_minecraft_wire::{Decode, Encode, Result, VarInt, ensure};
use std::io::Write;

macro_rules! var_int_newtype {
    ($($(#[$meta:meta])* $ty:ident($(#[$field:meta])* $inner:ty)),* $(,)?) => {$(
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $ty($(#[$field])* pub $inner);
    )*};
}

var_int_newtype! {
    #[derive(Default)]
    MaxStackSize(mcrs_minecraft_codec::Bounded<1, 99, 64>),
    MaxDamage(PositiveInt),
    Damage(NonNegativeInt),
    RepairCost(NonNegativeInt),
    OminousBottleAmplifier(mcrs_minecraft_codec::Bounded<0, 4, 0>),
    #[derive(Default)]
    MapId(#[serde(deserialize_with = "int_value")] i32),
    #[derive(Default, Encode, Decode)]
    DyedColor(RgbInt),
}

macro_rules! record_codec {
    ($($ty:ident $(<$param:ident>)?),* $(,)?) => {$(
        impl<'de $(, $param: serde::Deserialize<'de>)?> serde::Deserialize<'de> for $ty $(<$param>)? {
            fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                struct MapOnly<T>(std::marker::PhantomData<T>);

                impl<'de $(, $param: serde::Deserialize<'de>)?> serde::de::Visitor<'de>
                    for MapOnly<$ty $(<$param>)?>
                {
                    type Value = $ty $(<$param>)?;

                    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                        f.write_str("a map")
                    }

                    fn visit_map<A: serde::de::MapAccess<'de>>(
                        self,
                        map: A,
                    ) -> Result<Self::Value, A::Error> {
                        <$ty $(<$param>)?>::deserialize(serde::de::value::MapAccessDeserializer::new(map))
                    }
                }

                d.deserialize_map(MapOnly(std::marker::PhantomData))
            }
        }

        impl $(<$param: serde::Serialize>)? serde::Serialize for $ty $(<$param>)? {
            fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                <$ty $(<$param>)?>::serialize(self, s)
            }
        }
    )*};
}
pub(crate) use record_codec;

macro_rules! named_record_codec {
    ($($ty:ident),* $(,)?) => {$(
        impl<'de> serde::Deserialize<'de> for $ty<mcrs_minecraft_registries::Named> {
            fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                struct MapOnly;

                impl<'de> serde::de::Visitor<'de> for MapOnly {
                    type Value = $ty<mcrs_minecraft_registries::Named>;

                    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                        f.write_str("a map")
                    }

                    fn visit_map<A: serde::de::MapAccess<'de>>(
                        self,
                        map: A,
                    ) -> Result<Self::Value, A::Error> {
                        <$ty<mcrs_minecraft_registries::Named>>::deserialize(
                            serde::de::value::MapAccessDeserializer::new(map),
                        )
                    }
                }

                d.deserialize_map(MapOnly)
            }
        }

        impl serde::Serialize for $ty<mcrs_minecraft_registries::Named> {
            fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                $ty::<mcrs_minecraft_registries::Named>::serialize(self, s)
            }
        }
    )*};
}
pub(crate) use named_record_codec;

macro_rules! var_int_record {
    ($($ty:ident { $field:ident: $inner:ty }),* $(,)?) => {$(
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(remote = "Self", deny_unknown_fields)]
        pub struct $ty {
            pub $field: $inner,
        }

        record_codec!($ty);
    )*};
}

var_int_record! {
    Enchantable { value: PositiveInt },
    VillagerFood { nutrition: PositiveInt },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AdditionalTradeCost(pub i32);

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize, Encode, Decode,
)]
#[serde(transparent)]
pub struct EnchantmentGlintOverride(pub bool);

fn float_in_range(
    value: f32,
    min: f32,
    max: f32,
    message: impl FnOnce(f32) -> String,
) -> Result<f32, String> {
    if value.total_cmp(&min).is_lt() || value.total_cmp(&max).is_gt() {
        return Err(message(value));
    }
    Ok(value)
}

macro_rules! float_newtype {
    ($($(#[$meta:meta])* $ty:ident [$min:expr, $max:expr] $message:expr),* $(,)?) => {$(
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Default)]
        #[derive(mcrs_minecraft_wire::Encode, mcrs_minecraft_wire::Decode)]
        pub struct $ty(pub f32);

        impl Serialize for $ty {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                let value = float_in_range(self.0, $min, $max, $message).map_err(S::Error::custom)?;
                s.serialize_f32(value)
            }
        }

        impl<'de> Deserialize<'de> for $ty {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let value = float_value(d)?;
                float_in_range(value, $min, $max, $message)
                    .map($ty)
                    .map_err(D::Error::custom)
            }
        }
    )*};
}

float_newtype! {
    MinimumAttackCharge [0.0, 1.0] |n| format!("Value must be within range [0.0;1.0]: {n:?}"),
    PotionDurationScale [0.0, f32::MAX] |n| format!("Value must be non-negative: {n:?}"),
}

var_int_wire!(
    MaxStackSize,
    MaxDamage,
    Damage,
    RepairCost,
    OminousBottleAmplifier,
    MapId,
    AdditionalTradeCost,
);

macro_rules! var_int_record_wire {
    ($($ty:ident { $field:ident } $(=> $guard:expr)?),* $(,)?) => {$(
        impl Encode for $ty {
            fn encode(&self, w: impl Write) -> Result<()> {
                VarInt(self.$field.0).encode(w)
            }
        }

        impl Decode<'_> for $ty {
            fn decode(r: &mut &[u8]) -> Result<Self> {
                let $field = VarInt::decode(r)?.0;
                $($guard;)?
                Ok($ty { $field: mcrs_minecraft_codec::Bounded($field) })
            }
        }
    )*};
}

var_int_record_wire! {
    Enchantable { value }
        => ensure!(value > 0, "Enchantment value must be positive, but was {value}"),
    VillagerFood { nutrition },
}
