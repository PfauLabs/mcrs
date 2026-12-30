use alloc::vec::Vec;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::QueryFilter;
use bevy_ecs::system::{Commands, Local, Query};
use mcrs_minecraft_mob_effect::{ActiveEffects, EffectChange};

use crate::effect_changed::EffectChanged;
use crate::effect_edit::remove_empty_effects;

pub(crate) fn tick_effects<F: QueryFilter>(
    mut entities: Query<(Entity, &mut ActiveEffects), F>,
    mut changed: MessageWriter<EffectChanged>,
    mut changes: Local<Vec<EffectChange>>,
    mut commands: Commands,
) {
    for (entity, mut effects) in &mut entities {
        effects.tick(&mut changes);
        changed.write_batch(changes.drain(..).map(|change| EffectChanged {
            target: entity,
            change,
        }));
        if effects.is_empty() {
            commands.entity(entity).queue_silenced(remove_empty_effects);
        }
    }
}
