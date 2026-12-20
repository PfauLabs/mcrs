use crate::AttackBases;
use crate::EnchantmentTooltips;

#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct TooltipInputs<'a> {
    pub view: TooltipView,
    pub detail: TooltipDetail,
    pub availability: ItemAvailability,
    pub enchantments: &'a EnchantmentTooltips,
    pub maps: &'a [MapSummary],
    pub attack: AttackBases,
}

impl<'a> TooltipInputs<'a> {
    #[must_use]
    pub fn new(attack: AttackBases, enchantments: &'a EnchantmentTooltips) -> Self {
        Self {
            view: TooltipView::Standard,
            detail: TooltipDetail::Basic,
            availability: ItemAvailability::Enabled,
            enchantments,
            maps: &[],
            attack,
        }
    }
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
