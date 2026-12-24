use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape_codec::ItemPredicateFile;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_registries::Registries;
use serde::{Deserialize, Serialize};

use crate::entity_view::EntityView;
use crate::predicate_issue::PredicateIssue;
use mcrs_minecraft_item_predicate::BakedItemPredicate;

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub(crate) struct EquipmentPredicate {
    #[serde(skip_serializing_if = "Option::is_none")]
    head: Option<ItemPredicateFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    chest: Option<ItemPredicateFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    legs: Option<ItemPredicateFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    feet: Option<ItemPredicateFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    body: Option<ItemPredicateFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    saddle: Option<ItemPredicateFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mainhand: Option<ItemPredicateFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    offhand: Option<ItemPredicateFile>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BakedEquipmentTest {
    slot: EquipmentSlot,
    item: BakedItemPredicate,
}

impl EquipmentPredicate {
    pub(crate) fn bake<L: NameLookup>(
        &self,
        registries: &Registries,
        names: &L,
    ) -> Result<Box<[BakedEquipmentTest]>, PredicateIssue> {
        [
            (EquipmentSlot::Head, &self.head),
            (EquipmentSlot::Chest, &self.chest),
            (EquipmentSlot::Legs, &self.legs),
            (EquipmentSlot::Feet, &self.feet),
            (EquipmentSlot::Body, &self.body),
            (EquipmentSlot::Saddle, &self.saddle),
            (EquipmentSlot::MainHand, &self.mainhand),
            (EquipmentSlot::OffHand, &self.offhand),
        ]
        .into_iter()
        .filter_map(|(slot, item)| item.as_ref().map(|item| (slot, item)))
        .map(|(slot, item)| {
            Ok(BakedEquipmentTest {
                slot,
                item: BakedItemPredicate::read(item.as_ref(), names, registries)?,
            })
        })
        .collect()
    }
}

impl BakedEquipmentTest {
    pub(crate) fn matches<W: EntityView>(
        &self,
        world: &W,
        entity: W::Entity,
        items: &ItemTable,
    ) -> bool {
        world
            .equipment(entity, self.slot)
            .is_some_and(|stack| self.item.matches(stack, items))
    }
}
