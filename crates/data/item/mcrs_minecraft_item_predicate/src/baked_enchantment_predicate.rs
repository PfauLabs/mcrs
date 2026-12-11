use fixedbitset::FixedBitSet;
use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_item_shape::shapes::{
    ENCHANTMENT_PREDICATE_ENCHANTMENTS, ENCHANTMENT_PREDICATE_LEVELS,
};
use mcrs_minecraft_item_shape::{ValueRef, ValueView};
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_value_provider::bounds::MinMaxBounds;

use crate::item_predicate_issue::ItemPredicateIssue;
use crate::saved_leaf::{id_bits, int_bounds, unreadable};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BakedEnchantmentPredicate {
    enchantments: Option<FixedBitSet>,
    levels: MinMaxBounds<i32>,
}

impl BakedEnchantmentPredicate {
    pub(crate) fn read(
        value: ValueRef<'_>,
        registries: &Registries,
    ) -> Result<Self, ItemPredicateIssue> {
        let ValueView::Record(record) = ValueView::of(value).map_err(unreadable)? else {
            return Err(ItemPredicateIssue::UnreadableItemPredicate(None));
        };
        Ok(Self {
            enchantments: record
                .field(ENCHANTMENT_PREDICATE_ENCHANTMENTS)
                .and_then(ValueView::optional)
                .map_err(unreadable)?
                .map(|set| {
                    id_bits::<Enchantment>(
                        set,
                        registries,
                        ItemPredicateIssue::UnloadedEnchantmentTags,
                    )
                })
                .transpose()?,
            levels: record
                .field(ENCHANTMENT_PREDICATE_LEVELS)
                .and_then(int_bounds)
                .map_err(unreadable)?,
        })
    }

    pub(crate) fn matches(&self, component: &Enchantments<'_>) -> bool {
        component.iter().any(|entry| {
            self.enchantments
                .as_ref()
                .is_none_or(|bits| bits.contains(entry.enchantment.index()))
                && self.levels.matches(i32::from(entry.level.get()))
        })
    }
}
