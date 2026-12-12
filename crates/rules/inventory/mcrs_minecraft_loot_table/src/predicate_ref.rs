use mcrs_minecraft_loot::registry_keys::LootCondition;
use mcrs_minecraft_loot_condition::Condition;
use mcrs_minecraft_resource_id::Id;

#[derive(Clone, Copy, Debug)]
pub enum PredicateRef<'a> {
    Named(Id<LootCondition>),
    Baked(&'a Condition),
}
