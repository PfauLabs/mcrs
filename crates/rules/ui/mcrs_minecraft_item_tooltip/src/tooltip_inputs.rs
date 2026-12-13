use crate::AttackBases;
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_text::Text;

#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct TooltipInputs<'a> {
    pub view: TooltipView,
    pub detail: TooltipDetail,
    pub availability: ItemAvailability,
    pub enchantments: &'a [EnchantmentEntry<'a>],
    pub tooltip_order: &'a [Id<Enchantment>],
    pub maps: &'a [MapSummary],
    pub attack: AttackBases,
}

impl TooltipInputs<'_> {
    #[must_use]
    pub fn new(attack: AttackBases) -> Self {
        Self {
            view: TooltipView::Standard,
            detail: TooltipDetail::Basic,
            availability: ItemAvailability::Enabled,
            enchantments: &[],
            tooltip_order: &[],
            maps: &[],
            attack,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnchantmentEntry<'a> {
    pub description: &'a Text,
    pub max_level: u8,
    pub class: EnchantmentClass,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MapId(pub i32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MapSummary {
    pub id: MapId,
    pub locked: bool,
    pub scale: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EnchantmentClass {
    #[default]
    Other,
    Curse,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ItemAvailability {
    #[default]
    Enabled,
    Disabled,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TooltipDetail {
    #[default]
    Basic,
    Advanced,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TooltipView {
    #[default]
    Standard,
    Creative,
}
