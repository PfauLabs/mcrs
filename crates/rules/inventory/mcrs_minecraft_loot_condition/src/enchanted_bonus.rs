use mcrs_minecraft_enchantment::level_based_value::LevelBasedValue;
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_predicate::ItemSubject;
use mcrs_minecraft_predicate::EntityView;
use mcrs_minecraft_resource_id::Id;

use crate::tool::enchantment_level;

#[derive(Debug, Clone, PartialEq)]
pub struct EnchantedBonus {
    pub enchantment: Option<Id<Enchantment>>,
    pub slots: Box<[EquipmentSlot]>,
    pub unenchanted_chance: f32,
    pub enchanted_chance: LevelBasedValue,
}

impl EnchantedBonus {
    pub(crate) fn chance<W: EntityView>(&self, world: &W, attacker: Option<W::Entity>) -> f32 {
        let level = attacker
            .zip(self.enchantment)
            .map_or(0, |(entity, enchantment)| {
                equipment_level(world, entity, enchantment, &self.slots)
            });
        let level = i32::try_from(level).unwrap_or(i32::MAX);
        if level > 0 {
            self.enchanted_chance.calculate(level)
        } else {
            self.unenchanted_chance
        }
    }
}

#[must_use]
pub fn equipment_level<W: EntityView>(
    world: &W,
    entity: W::Entity,
    enchantment: Id<Enchantment>,
    slots: &[EquipmentSlot],
) -> u32 {
    if world.is_living(entity) != Some(true) {
        return 0;
    }
    slots
        .iter()
        .filter_map(|&slot| match world.equipment(entity, slot)? {
            ItemSubject::Stack { kind, count, patch } => {
                Some(enchantment_level(kind, count, patch, enchantment))
            }
            ItemSubject::Empty => None,
        })
        .max()
        .unwrap_or(0)
}
