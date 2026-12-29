use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::observer::On;
use bevy_ecs::system::{Commands, Query};
use mcrs_minecraft_damage::{Air, max_health};
use mcrs_minecraft_engine_mob_attributes::Attributes;

use crate::HealthRequest;

#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Revived {
    #[event_target]
    pub player: Entity,
}

pub(crate) fn fill_health(
    revived: On<Revived>,
    players: Query<&Attributes>,
    mut requests: MessageWriter<HealthRequest>,
) {
    if let Ok(attributes) = players.get(revived.player) {
        requests.write(HealthRequest::reset(
            revived.player,
            max_health(attributes.instances()),
        ));
    }
}

pub(crate) fn fill_air(revived: On<Revived>, players: Query<&Air>, mut commands: Commands) {
    if players
        .get(revived.player)
        .is_ok_and(|air| *air != Air::default())
    {
        commands.entity(revived.player).try_insert(Air::default());
    }
}
