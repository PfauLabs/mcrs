use serde::Deserialize;
use serde::Serialize;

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

    #[must_use]
    pub const fn number(self) -> u16 {
        match self {
            Self::MainHand => 98,
            Self::OffHand => 99,
            Self::Feet => 100,
            Self::Legs => 101,
            Self::Chest => 102,
            Self::Head => 103,
            Self::Body => 105,
            Self::Saddle => 106,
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

    pub(crate) const fn from_equippable_id(id: i32) -> Option<Self> {
        match id {
            0 => Some(Self::MainHand),
            1 => Some(Self::Feet),
            2 => Some(Self::Legs),
            3 => Some(Self::Chest),
            4 => Some(Self::Head),
            5 => Some(Self::OffHand),
            6 => Some(Self::Body),
            7 => Some(Self::Saddle),
            _ => None,
        }
    }
}

impl core::str::FromStr for EquipmentSlot {
    type Err = UnknownEquipmentSlot;

    fn from_str(name: &str) -> core::result::Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|slot| slot.name() == name)
            .ok_or(UnknownEquipmentSlot)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnknownEquipmentSlot;

impl core::fmt::Display for UnknownEquipmentSlot {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("unknown equipment slot")
    }
}

impl core::error::Error for UnknownEquipmentSlot {}
