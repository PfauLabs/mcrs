use alloc::boxed::Box;
use mcrs_minecraft_item_equipment::AttributeModifier;
use mcrs_minecraft_item_shape::shapes::{
    COLLECTION_ATTRIBUTE_MODIFIERS_CONTAINS, COLLECTION_ATTRIBUTE_MODIFIERS_COUNT,
    COLLECTION_ATTRIBUTE_MODIFIERS_SIZE,
};
use mcrs_minecraft_item_shape::{Elements, ValueRef, ValueView};
use mcrs_minecraft_value_provider::bounds::MinMaxBounds;

use crate::baked_modifier_predicate::BakedModifierPredicate;
use crate::item_predicate_issue::ItemPredicateIssue;
use crate::saved_leaf::{int_bounds, unreadable};

const UNREADABLE: ItemPredicateIssue = ItemPredicateIssue::UnreadableItemPredicate(None);
const COUNT_TEST: u8 = 0;
const COUNT_COUNT: u8 = 1;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BakedCollection {
    contains: Box<[BakedModifierPredicate]>,
    count: Box<[BakedCount]>,
    size: MinMaxBounds<i32>,
}

#[derive(Clone, Debug, PartialEq)]
struct BakedCount {
    test: BakedModifierPredicate,
    count: MinMaxBounds<i32>,
}

impl BakedCollection {
    pub(crate) fn read(
        value: ValueRef<'_>,
        mut read: impl FnMut(ValueRef<'_>) -> Result<BakedModifierPredicate, ItemPredicateIssue>,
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
        let contains: Box<[BakedModifierPredicate]> =
            elements(optional(COLLECTION_ATTRIBUTE_MODIFIERS_CONTAINS)?)?
                .into_iter()
                .flatten()
                .map(|element| read(element.map_err(unreadable)?))
                .collect::<Result<_, _>>()?;
        let count: Box<[BakedCount]> = elements(optional(COLLECTION_ATTRIBUTE_MODIFIERS_COUNT)?)?
            .into_iter()
            .flatten()
            .map(|entry| {
                let ValueView::Record(entry) =
                    ValueView::of(entry.map_err(unreadable)?).map_err(unreadable)?
                else {
                    return Err(UNREADABLE);
                };
                Ok(BakedCount {
                    test: read(entry.field(COUNT_TEST).map_err(unreadable)?)?,
                    count: entry
                        .field(COUNT_COUNT)
                        .and_then(int_bounds)
                        .map_err(unreadable)?,
                })
            })
            .collect::<Result<_, ItemPredicateIssue>>()?;
        let size = optional(COLLECTION_ATTRIBUTE_MODIFIERS_SIZE)?
            .map(int_bounds)
            .transpose()
            .map_err(unreadable)?
            .unwrap_or(MinMaxBounds::ANY);
        Ok(Self {
            contains,
            count,
            size,
        })
    }

    pub(crate) fn matches<'a>(
        &self,
        elements: impl Iterator<Item = AttributeModifier<'a>> + Clone,
    ) -> bool {
        self.size
            .matches(saturating_count(elements.clone().count()))
            && self
                .contains
                .iter()
                .all(|predicate| elements.clone().any(|element| predicate.matches(&element)))
            && self.count.iter().all(|entry| {
                let passing = elements
                    .clone()
                    .filter(|element| entry.test.matches(element))
                    .count();
                entry.count.matches(saturating_count(passing))
            })
    }
}

fn elements(value: Option<ValueRef<'_>>) -> Result<Option<Elements<'_>>, ItemPredicateIssue> {
    match value.map(ValueView::of) {
        None => Ok(None),
        Some(Ok(ValueView::Elements(elements))) => Ok(Some(elements)),
        Some(_) => Err(UNREADABLE),
    }
}

fn saturating_count(count: usize) -> i32 {
    i32::try_from(count).unwrap_or(i32::MAX)
}
