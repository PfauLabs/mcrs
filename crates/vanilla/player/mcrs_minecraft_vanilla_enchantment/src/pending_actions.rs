use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::system::Res;
use mcrs_minecraft_enchantment_effects::PostAttackAction;
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_engine_damage::HitKey;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_resource_id::Id;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EnchantmentSet {
    React,
    Filter,
    Run,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnchantmentAction {
    pub enchantment: Id<Enchantment>,
    pub owner: Entity,
    pub stack: Entity,
    pub slot: EquipmentSlot,
    pub target: Entity,
    pub hit: HitKey,
    pub action: PostAttackAction,
}

#[derive(Resource, Clone, Debug, Default)]
pub struct PendingActions(Vec<EnchantmentAction>);

impl PendingActions {
    pub fn retain(&mut self, keep: impl FnMut(&mut EnchantmentAction) -> bool) {
        self.0.retain_mut(keep);
    }

    pub(crate) fn push(&mut self, action: EnchantmentAction) {
        self.0.push(action);
    }

    pub(crate) fn drain(&mut self) -> impl Iterator<Item = EnchantmentAction> + '_ {
        self.0.drain(..)
    }
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
pub(crate) fn has_pending_actions(pending: Res<PendingActions>) -> bool {
    !pending.0.is_empty()
}
