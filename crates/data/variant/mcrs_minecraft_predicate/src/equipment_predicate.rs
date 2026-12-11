use mcrs_minecraft_item::component::equippable::EquipmentSlot;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_registries::Registries;
use serde::Deserialize;

use crate::entity_view::EntityView;
use crate::predicate_issue::PredicateIssue;
use mcrs_minecraft_item_predicate::BakedItemPredicate;

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(crate) struct EquipmentPredicate {
    head: Option<NbtTag>,
    chest: Option<NbtTag>,
    legs: Option<NbtTag>,
    feet: Option<NbtTag>,
    body: Option<NbtTag>,
    saddle: Option<NbtTag>,
    mainhand: Option<NbtTag>,
    offhand: Option<NbtTag>,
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
                item: BakedItemPredicate::read(item, names, registries)?,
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
