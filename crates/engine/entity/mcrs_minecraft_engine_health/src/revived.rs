use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::message::Messages;
use bevy_ecs::observer::On;
use bevy_ecs::system::{Commands, Query, ResMut};
use mcrs_minecraft_damage::{HealthState, HitRecordState, HurtTimersState, max_health};
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_environment_damage::Air;

use crate::{HealthRequest, HealthSnapshot, HealthWriter};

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
    mut requests: ResMut<Messages<HealthRequest>>,
    mut healths: HealthWriter,
) {
    let of_others: Vec<_> = requests
        .drain()
        .filter(|request| request.target != reset.player)
        .collect();
    requests.write_batch(of_others);
    if let Ok(attributes) = players.get(reset.player) {
        healths.set(
            reset.player,
            &HealthSnapshot {
                health: HealthState::new(max_health(attributes.instances())),
                timers: HurtTimersState::default(),
                record: HitRecordState::default(),
            },
        );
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
