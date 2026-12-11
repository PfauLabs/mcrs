use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use serde::Deserialize;
use serde::Serialize;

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
