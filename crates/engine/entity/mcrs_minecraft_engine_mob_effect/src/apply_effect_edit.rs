use alloc::vec::Vec;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::observer::On;
use bevy_ecs::query::{Or, With};
use bevy_ecs::system::{Commands, Local, Query, Res};
use bevy_ecs::world::EntityWorldMut;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_effect::{ActiveEffects, EffectChange};
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_registries::CurrentRegistries;

use crate::effect_changed::EffectChanged;
use crate::effect_edit::{EffectAction, EffectEdit};

type Targets<'w, 's> = Query<
    'w,
    's,
    (
        Option<&'static EntityType>,
        Option<&'static mut ActiveEffects>,
    ),
    Or<(With<Mob>, With<Player>)>,
>;

pub(crate) fn apply_effect_edit(
    edit: On<EffectEdit>,
    mut targets: Targets,
    registries: Option<Res<CurrentRegistries>>,
    mut changed: MessageWriter<EffectChanged>,
    mut changes: Local<Vec<EffectChange>>,
    mut commands: Commands,
) {
    let target = edit.target;
    let Ok((entity_type, effects)) = targets.get_mut(target) else {
        return;
    };
    let Some(mut effects) = effects else {
        if matches!(edit.action, EffectAction::Add(_)) {
            commands
                .entity(target)
                .try_insert_if_new(ActiveEffects::default());
            commands.trigger(edit.clone());
        }
        return;
    };
    let _ = match &edit.action {
        EffectAction::Add(effect) => effects.add(
            effect.clone(),
            |kind| !immune(registries.as_deref(), entity_type.copied(), kind),
            &mut changes,
        ),
        EffectAction::Remove(kind) => effects.remove(*kind, &mut changes),
        EffectAction::Clear => effects.clear(&mut changes),
    };
    publish(target, &mut changes, &mut changed);
    if effects.is_empty() {
        remove_empty_effects(&mut commands, target);
    }
}

pub(crate) fn publish(
    target: Entity,
    changes: &mut Vec<EffectChange>,
    changed: &mut MessageWriter<EffectChanged>,
) {
    changed.write_batch(
        changes
            .drain(..)
            .map(|change| EffectChanged { target, change }),
    );
}

pub(crate) fn remove_empty_effects(commands: &mut Commands, target: Entity) {
    commands
        .entity(target)
        .queue_silenced(|mut entity: EntityWorldMut| {
            if entity
                .get::<ActiveEffects>()
                .is_some_and(ActiveEffects::is_empty)
            {
                entity.remove::<ActiveEffects>();
            }
        });
}

fn immune(
    registries: Option<&CurrentRegistries>,
    entity_type: Option<EntityType>,
    kind: MobEffect,
) -> bool {
    registries
        .zip(entity_type)
        .is_some_and(|(registries, entity_type)| {
            mcrs_minecraft_mob_effect::immune(registries, entity_type, kind)
        })
}
