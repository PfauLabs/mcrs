use alloc::vec::Vec;
use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::system::Command;
use bevy_ecs::world::{EntityWorldMut, World};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_effect::{ActiveEffects, Effect, EffectChange, immune};
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_registries::CurrentRegistries;

use crate::effect_changed::EffectChanged;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectEdit {
    pub target: Entity,
    pub action: EffectAction,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EffectAction {
    Add(Effect),
    Remove(MobEffect),
    Clear,
}

#[derive(EntityEvent, Clone, Debug, PartialEq, Eq)]
pub struct EffectEditReview {
    #[event_target]
    pub target: Entity,
    pub action: EffectAction,
    pub cancelled: bool,
}

impl Command for EffectEdit {
    type Out = ();

    fn apply(self, world: &mut World) {
        let Self { target, action } = self;
        if !world
            .get_entity(target)
            .is_ok_and(|entity| entity.contains::<Player>() || entity.contains::<Mob>())
        {
            return;
        }
        let mut review = EffectEditReview {
            target,
            action,
            cancelled: false,
        };
        world.trigger_ref(&mut review);
        if review.cancelled {
            return;
        }
        edit_effects(world, target, review.action);
    }
}

fn edit_effects(world: &mut World, target: Entity, action: EffectAction) {
    let refuses = |kind| {
        world
            .get_resource::<CurrentRegistries>()
            .zip(world.get::<EntityType>(target))
            .is_some_and(|(registries, &entity_type)| immune(registries, entity_type, kind))
    };
    if matches!(&action, EffectAction::Add(effect) if refuses(effect.kind)) {
        return;
    }
    let Ok(mut entity) = world.get_entity_mut(target) else {
        return;
    };
    let mut changes = Vec::new();
    let first = if let Some(mut effects) = entity.get_mut::<ActiveEffects>() {
        apply(&mut effects, action, &mut changes);
        None
    } else {
        let mut effects = ActiveEffects::default();
        apply(&mut effects, action, &mut changes);
        (!effects.is_empty()).then_some(effects)
    };
    world.write_message_batch(
        changes
            .into_iter()
            .map(|change| EffectChanged { target, change }),
    );
    let Ok(mut entity) = world.get_entity_mut(target) else {
        return;
    };
    match first {
        Some(effects) => {
            entity.insert(effects);
        }
        None => remove_empty_effects(entity),
    }
}

fn apply(effects: &mut ActiveEffects, action: EffectAction, changes: &mut Vec<EffectChange>) {
    let _ = match action {
        EffectAction::Add(effect) => effects.add(effect, |_| true, changes),
        EffectAction::Remove(kind) => effects.remove(kind, changes),
        EffectAction::Clear => effects.clear(changes),
    };
}

pub(crate) fn remove_empty_effects(mut entity: EntityWorldMut) {
    if entity
        .get::<ActiveEffects>()
        .is_some_and(ActiveEffects::is_empty)
    {
        entity.remove::<ActiveEffects>();
    }
}
