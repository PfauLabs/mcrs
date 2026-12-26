use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use serde::Deserialize;
use serde::Serialize;

use crate::EquipmentSlot;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SlotGroup {
    #[default]
    Any,
    Mainhand,
    Offhand,
    Hand,
    Feet,
    Legs,
    Chest,
    Head,
    Armor,
    Body,
    Saddle,
}

impl SlotGroup {
    pub const ALL: [Self; 11] = [
        Self::Any,
        Self::Mainhand,
        Self::Offhand,
        Self::Hand,
        Self::Feet,
        Self::Legs,
        Self::Chest,
        Self::Head,
        Self::Armor,
        Self::Body,
        Self::Saddle,
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::Mainhand => "mainhand",
            Self::Offhand => "offhand",
            Self::Hand => "hand",
            Self::Feet => "feet",
            Self::Legs => "legs",
            Self::Chest => "chest",
            Self::Head => "head",
            Self::Armor => "armor",
            Self::Body => "body",
            Self::Saddle => "saddle",
        }
    }

    #[must_use]
    pub const fn contains(self, slot: EquipmentSlot) -> bool {
        use EquipmentSlot as S;
        match self {
            Self::Any => true,
            Self::Mainhand => matches!(slot, S::MainHand),
            Self::Offhand => matches!(slot, S::OffHand),
            Self::Hand => matches!(slot, S::MainHand | S::OffHand),
            Self::Feet => matches!(slot, S::Feet),
            Self::Legs => matches!(slot, S::Legs),
            Self::Chest => matches!(slot, S::Chest),
            Self::Head => matches!(slot, S::Head),
            Self::Armor => matches!(slot, S::Feet | S::Legs | S::Chest | S::Head | S::Body),
            Self::Body => matches!(slot, S::Body),
            Self::Saddle => matches!(slot, S::Saddle),
        }
    }

    pub fn matched_slots(groups: &[Self]) -> impl Iterator<Item = EquipmentSlot> + '_ {
        EquipmentSlot::ALL
            .into_iter()
            .filter(|&slot| groups.iter().any(|group| group.contains(slot)))
    }
}

impl SlotGroup {
    pub(crate) fn read(value: ValueRef<'_>) -> Option<Self> {
        match ValueView::of(value) {
            Ok(ValueView::Leaf(Leaf::Word(word))) => {
                Self::ALL.get(usize::try_from(word.id).ok()?).copied()
            }
            _ => None,
        }
    }
}
