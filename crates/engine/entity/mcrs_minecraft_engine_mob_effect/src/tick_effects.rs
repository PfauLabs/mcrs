use alloc::vec::Vec;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::QueryFilter;
use bevy_ecs::system::{Commands, Local, Query};
use mcrs_minecraft_mob_effect::{ActiveEffects, EffectChange};

use crate::apply_effect_edit::{publish, remove_empty_effects};
use crate::effect_changed::EffectChanged;

pub(crate) fn tick_effects<F: QueryFilter>(
    mut entities: Query<(Entity, &mut ActiveEffects), F>,
    mut changed: MessageWriter<EffectChanged>,
    mut changes: Local<Vec<EffectChange>>,
    mut commands: Commands,
) {
    for (entity, mut effects) in &mut entities {
        effects.tick(&mut changes);
        publish(entity, &mut changes, &mut changed);
        if effects.is_empty() {
            remove_empty_effects(&mut commands, entity);
        }
    }
}
