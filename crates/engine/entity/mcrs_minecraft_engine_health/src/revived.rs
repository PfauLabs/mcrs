use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::observer::On;
use bevy_ecs::system::{Commands, Query};
use mcrs_minecraft_damage::{Air, max_health};
use mcrs_minecraft_engine_mob_attributes::Attributes;

use crate::HealthRequest;

#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LifeReset {
    #[event_target]
    pub player: Entity,
}

#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Revived {
    #[event_target]
    pub player: Entity,
}

pub(crate) fn fill_health(
    reset: On<LifeReset>,
    players: Query<&Attributes>,
    mut requests: MessageWriter<HealthRequest>,
) {
    if let Ok(attributes) = players.get(reset.player) {
        requests.write(HealthRequest::reset(
            reset.player,
            max_health(attributes.instances()),
        ));
    }
}

pub(crate) fn fill_air(reset: On<LifeReset>, players: Query<&Air>, mut commands: Commands) {
    if players
        .get(reset.player)
        .is_ok_and(|air| *air != Air::default())
    {
        commands.entity(reset.player).try_insert(Air::default());
    }
}
