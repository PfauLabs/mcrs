use mcrs_minecraft_core::codec::default_true;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_resource::ResourceLocationBuf;

use mcrs_minecraft_registries::{Refs, Resolved, registry_value};
use mcrs_minecraft_sound::Sound;
use serde::{Deserialize, Serialize};

use crate::component::registry_ref::null_as_default;
use mcrs_minecraft_registries::Wire;
use mcrs_minecraft_wire::{Decode, Encode, Result, VarInt};
use std::io::Write;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[repr(u8)]
pub enum EquipmentSlot {
    MainHand,
    OffHand,
    Feet,
    Legs,
    Chest,
    Head,
    Body,
    Saddle,
}

impl EquipmentSlot {
    pub const ALL: [Self; 8] = [
        Self::MainHand,
        Self::OffHand,
        Self::Feet,
        Self::Legs,
        Self::Chest,
        Self::Head,
        Self::Body,
        Self::Saddle,
    ];

    pub fn from_id(id: u8) -> Option<Self> {
        Self::ALL.get(id as usize).copied()
    }

    pub const fn equippable_id(self) -> u8 {
        match self {
            Self::MainHand => 0,
            Self::Feet => 1,
            Self::Legs => 2,
            Self::Chest => 3,
            Self::Head => 4,
            Self::OffHand => 5,
            Self::Body => 6,
            Self::Saddle => 7,
        }
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::MainHand => "mainhand",
            Self::OffHand => "offhand",
            Self::Feet => "feet",
            Self::Legs => "legs",
            Self::Chest => "chest",
            Self::Head => "head",
            Self::Body => "body",
            Self::Saddle => "saddle",
        }
    }

    pub const fn from_equippable_id(id: u8) -> Self {
        match id {
            1 => Self::Feet,
            2 => Self::Legs,
            3 => Self::Chest,
            4 => Self::Head,
            5 => Self::OffHand,
            6 => Self::Body,
            7 => Self::Saddle,
            _ => Self::MainHand,
        }
    }
}

impl std::str::FromStr for EquipmentSlot {
    type Err = UnknownEquipmentSlot;

    fn from_str(name: &str) -> std::result::Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|slot| slot.name() == name)
            .ok_or(UnknownEquipmentSlot)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnknownEquipmentSlot;

impl std::fmt::Display for UnknownEquipmentSlot {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("unknown equipment slot")
    }
}

impl std::error::Error for UnknownEquipmentSlot {}

#[registry_value]
#[derive(mcrs_minecraft_registries::FromWire, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Equippable<M: Refs = Resolved> {
    pub slot: EquipmentSlot,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equip_sound: Option<Sound<M>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<ResourceLocationBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera_overlay: Option<ResourceLocationBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_entities: Option<M::Set<EntityType>>,
    #[serde(
        default = "default_true",
        deserialize_with = "true_or_default",
        skip_serializing_if = "std::clone::Clone::clone"
    )]
    pub dispensable: bool,
    #[serde(
        default = "default_true",
        deserialize_with = "true_or_default",
        skip_serializing_if = "std::clone::Clone::clone"
    )]
    pub swappable: bool,
    #[serde(
        default = "default_true",
        deserialize_with = "true_or_default",
        skip_serializing_if = "std::clone::Clone::clone"
    )]
    pub damage_on_hurt: bool,
    #[serde(
        default,
        deserialize_with = "false_or_default",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub equip_on_interact: bool,
    #[serde(
        default,
        deserialize_with = "false_or_default",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub can_be_sheared: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shearing_sound: Option<Sound<M>>,
}

null_as_default! {
    true_or_default: bool = true;
    false_or_default: bool = false;
}

impl<M: Refs> Equippable<M> {
    pub fn new(slot: EquipmentSlot) -> Self {
        Equippable {
            slot,
            equip_sound: None,
            asset_id: None,
            camera_overlay: None,
            allowed_entities: None,
            dispensable: true,
            swappable: true,
            damage_on_hurt: true,
            equip_on_interact: false,
            can_be_sheared: false,
            shearing_sound: None,
        }
    }
}

impl Encode for Equippable<Wire> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        VarInt(i32::from(self.slot.equippable_id())).encode(&mut w)?;
        self.equip_sound.encode(&mut w)?;
        self.asset_id.encode(&mut w)?;
        self.camera_overlay.encode(&mut w)?;
        self.allowed_entities.encode(&mut w)?;
        self.dispensable.encode(&mut w)?;
        self.swappable.encode(&mut w)?;
        self.damage_on_hurt.encode(&mut w)?;
        self.equip_on_interact.encode(&mut w)?;
        self.can_be_sheared.encode(&mut w)?;
        self.shearing_sound.encode(w)
    }
}

impl Decode<'_> for Equippable<Wire> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(Equippable {
            slot: u8::try_from(VarInt::decode(r)?.0)
                .map_or(EquipmentSlot::MainHand, EquipmentSlot::from_equippable_id),
            equip_sound: Option::decode(r)?,
            asset_id: Option::decode(r)?,
            camera_overlay: Option::decode(r)?,
            allowed_entities: Option::decode(r)?,
            dispensable: bool::decode(r)?,
            swappable: bool::decode(r)?,
            damage_on_hurt: bool::decode(r)?,
            equip_on_interact: bool::decode(r)?,
            can_be_sheared: bool::decode(r)?,
            shearing_sound: Option::decode(r)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_slot_name_is_its_serde_name_and_parses_back() {
        for slot in EquipmentSlot::ALL {
            assert_eq!(
                serde_json::to_string(&slot).ok(),
                Some(format!("\"{}\"", slot.name()))
            );
            assert_eq!(slot.name().parse(), Ok(slot));
        }
        assert_eq!("tail".parse::<EquipmentSlot>(), Err(UnknownEquipmentSlot));
    }
}
