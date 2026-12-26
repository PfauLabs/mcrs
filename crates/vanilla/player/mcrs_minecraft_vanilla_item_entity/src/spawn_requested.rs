use bevy_ecs::component::Component;
use bevy_ecs::message::MessageReader;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Local;
use bevy_ecs::system::Res;
use glam::DVec3;
use mcrs_minecraft_engine_item::ItemCommandsExt;
use mcrs_minecraft_engine_mob::EntityIndex;
use mcrs_minecraft_entity_key::BirthSource;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_item_entity::Start;
use mcrs_minecraft_vanilla_item_launch::Form;
use mcrs_minecraft_vanilla_item_launch::ItemEntityCommandsExt;
use mcrs_minecraft_vanilla_item_launch::ItemSpawnRequest;
use mcrs_minecraft_vanilla_item_launch::Launch;
use mcrs_minecraft_vanilla_item_launch::Thrower;
use rustc_hash::FxHashSet;

use crate::Owner;

#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct FixedKey(pub(crate) EntityUuid);

pub(crate) fn spawn_requested(
    mut requests: MessageReader<ItemSpawnRequest>,
    index: Option<Res<EntityIndex>>,
    mut requested: Local<FxHashSet<EntityUuid>>,
    mut commands: Commands,
) {
    requested.clear();
    for request in requests.read() {
        let held = index
            .as_deref()
            .is_some_and(|index| index.get(request.key).is_some());
        if held || !requested.insert(request.key) {
            tracing::warn!(
                uuid = request.key.as_u128(),
                "an entity with this UUID exists; the spawn is refused"
            );
            continue;
        }
        let mut stack = commands.spawn_stack(request.stack.clone());
        stack
            .launch(Launch {
                source: BirthSource::Entity(request.key),
                form: Form::Fixed(Start {
                    position: request.position,
                    velocity: DVec3::ZERO,
                }),
                values: request.values,
            })
            .insert(FixedKey(request.key));
        if let Some(owner) = request.owner {
            stack.insert(Owner(owner));
        }
        if let Some(thrower) = request.thrower {
            stack.insert(Thrower(thrower));
        }
    }
}
