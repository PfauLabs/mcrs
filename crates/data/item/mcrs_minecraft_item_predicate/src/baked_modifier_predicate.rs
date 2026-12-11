use fixedbitset::FixedBitSet;
use mcrs_minecraft_attribute_key::ModifierOperation;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_item_equipment::AttributeModifier;
use mcrs_minecraft_item_equipment::SlotGroup;
use mcrs_minecraft_item_shape::shapes::{
    ATTRIBUTE_MODIFIER_PREDICATE_AMOUNT, ATTRIBUTE_MODIFIER_PREDICATE_ATTRIBUTE,
    ATTRIBUTE_MODIFIER_PREDICATE_ID, ATTRIBUTE_MODIFIER_PREDICATE_OPERATION,
    ATTRIBUTE_MODIFIER_PREDICATE_SLOT,
};
use mcrs_minecraft_item_shape::{Leaf, ValueRef, ValueView};
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use mcrs_minecraft_value_provider::bounds::MinMaxBounds;

use crate::item_predicate_issue::ItemPredicateIssue;
use crate::saved_leaf::{double_bounds, id_bits, unreadable};

const UNREADABLE: ItemPredicateIssue = ItemPredicateIssue::UnreadableItemPredicate(None);

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BakedModifierPredicate {
    attribute: Option<FixedBitSet>,
    id: Option<ResourceLocationBuf>,
    amount: MinMaxBounds<f64>,
    operation: Option<ModifierOperation>,
    slot: Option<SlotGroup>,
}

impl BakedModifierPredicate {
    pub(crate) fn read(
        value: ValueRef<'_>,
        registries: &Registries,
    ) -> Result<Self, ItemPredicateIssue> {
        let ValueView::Record(record) = ValueView::of(value).map_err(unreadable)? else {
            return Err(UNREADABLE);
        };
        let optional = |index: u8| {
            record
                .field(index)
                .and_then(ValueView::optional)
                .map_err(unreadable)
        };
        let word = |value: ValueRef<'_>| match ValueView::of(value) {
            Ok(ValueView::Leaf(Leaf::Word(word))) => {
                usize::try_from(word.id).map_err(|_| UNREADABLE)
            }
            _ => Err(UNREADABLE),
        };
        Ok(Self {
            attribute: optional(ATTRIBUTE_MODIFIER_PREDICATE_ATTRIBUTE)?
                .map(|set| {
                    id_bits::<Attribute>(set, registries, ItemPredicateIssue::UnloadedAttributeTags)
                })
                .transpose()?,
            id: optional(ATTRIBUTE_MODIFIER_PREDICATE_ID)?
                .map(|id| match ValueView::of(id) {
                    Ok(ValueView::Leaf(Leaf::Name(name))) => ResourceLocation::read(name)
                        .map(ResourceLocation::to_buf)
                        .map_err(|_| UNREADABLE),
                    _ => Err(UNREADABLE),
                })
                .transpose()?,
            amount: record
                .field(ATTRIBUTE_MODIFIER_PREDICATE_AMOUNT)
                .and_then(double_bounds)
                .map_err(unreadable)?,
            operation: optional(ATTRIBUTE_MODIFIER_PREDICATE_OPERATION)?
                .map(|operation| {
                    let id = u8::try_from(word(operation)?).map_err(|_| UNREADABLE)?;
                    ModifierOperation::try_from(id).map_err(|_| UNREADABLE)
                })
                .transpose()?,
            slot: optional(ATTRIBUTE_MODIFIER_PREDICATE_SLOT)?
                .map(|slot| SlotGroup::ALL.get(word(slot)?).copied().ok_or(UNREADABLE))
                .transpose()?,
        })
    }

    pub(crate) fn matches(&self, modifier: &AttributeModifier<'_>) -> bool {
        self.attribute
            .as_ref()
            .is_none_or(|bits| bits.contains(modifier.attribute.index()))
            && self
                .id
                .as_ref()
                .is_none_or(|id| id.as_location() == modifier.id)
            && self.amount.matches(modifier.amount)
            && self
                .operation
                .is_none_or(|operation| operation == modifier.operation)
            && self.slot.is_none_or(|slot| slot == modifier.slot)
    }
}
