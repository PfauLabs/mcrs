use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::{Insert, Remove};
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, Query};
use mcrs_minecraft_damage::{Air, HealthState};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_data::{EntryData, EntryValue, EntryView};
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol_field::entity::MetaDataValue;

use crate::health::{Dying, Health};

const CLIENT_DEFAULT_HEALTH: f32 = 1.0;

#[derive(Component, Clone, Copy, Debug, PartialEq)]
#[component(immutable)]
pub(crate) struct ShownHealth(f32);

impl Default for ShownHealth {
    fn default() -> Self {
        Self(CLIENT_DEFAULT_HEALTH)
    }
}

impl EntryValue for ShownHealth {
    fn entry(&self) -> EntryData {
        EntryData::Value(MetaDataValue::Float(self.0))
    }
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[component(immutable, storage = "SparseSet")]
pub(crate) struct DeathPose;

impl EntryView for DeathPose {
    type Source = Self;

    fn entry(_: &Self) -> EntryData {
        EntryData::Value(MetaDataValue::Pose(Pose::Dying))
    }

    fn default_entry() -> EntryData {
        EntryData::Value(MetaDataValue::Pose(Pose::default()))
    }
}

pub(crate) struct ShownAir;

impl EntryView for ShownAir {
    type Source = Air;

    fn entry(air: &Air) -> EntryData {
        EntryData::Value(MetaDataValue::VarInt(i32::from(air.ticks()).into()))
    }

    fn default_entry() -> EntryData {
        Self::entry(&Air::default())
    }
}

pub(crate) fn show_health(
    mut commands: Commands,
    player: Entity,
    shown: Option<&ShownHealth>,
    health: &HealthState,
) {
    let current = ShownHealth(health.health);
    if shown.is_some_and(|shown| *shown != current) {
        commands.entity(player).insert(current);
    }
}

pub(crate) fn show_inserted_health(
    insert: On<Insert<Health>>,
    players: Query<(&Health, Option<&ShownHealth>), With<Player>>,
    mut commands: Commands,
) {
    if let Ok((health, shown)) = players.get(insert.entity) {
        let current = ShownHealth(health.state().health);
        if shown != Some(&current) {
            commands.entity(insert.entity).try_insert(current);
        }
    }
}

pub(crate) fn hide_removed_health(
    remove: On<Remove<Health>>,
    players: Query<(), With<ShownHealth>>,
    mut commands: Commands,
) {
    if players.contains(remove.entity) {
        commands
            .entity(remove.entity)
            .try_remove::<(ShownHealth, DeathPose)>();
    }
}

pub(crate) fn show_death(
    insert: On<Insert<Dying>>,
    players: Query<&Dying, (With<Player>, With<Health>)>,
    mut commands: Commands,
) {
    if players.get(insert.entity).is_ok_and(Dying::died) {
        commands.entity(insert.entity).try_insert(DeathPose);
    }
}

pub(crate) fn hide_death(
    remove: On<Remove<Dying>>,
    players: Query<(), With<DeathPose>>,
    mut commands: Commands,
) {
    if players.contains(remove.entity) {
        commands.entity(remove.entity).try_remove::<DeathPose>();
    }
}
