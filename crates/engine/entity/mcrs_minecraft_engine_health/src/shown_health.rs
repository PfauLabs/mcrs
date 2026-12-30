use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::{Insert, Remove};
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, Query};
use mcrs_minecraft_damage::HealthState;
use mcrs_minecraft_engine_entity_data::{EntryData, EntryView};
use mcrs_minecraft_entity_value::ShownHealth;
use mcrs_minecraft_environment_damage::Air;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol_field::entity::MetaDataValue;

use crate::health::{Dying, Health};

pub(crate) struct HealthEntry;

impl EntryView for HealthEntry {
    type Source = ShownHealth;

    fn entry(health: &ShownHealth) -> EntryData {
        EntryData::Value(MetaDataValue::Float(health.0))
    }

    fn default_entry() -> EntryData {
        Self::entry(&ShownHealth::default())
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
    owner: Entity,
    previous: &HealthState,
    next: &HealthState,
) {
    if next.health != previous.health {
        commands.entity(owner).try_insert(ShownHealth(next.health));
    }
}

pub(crate) fn show_inserted_health(
    insert: On<Insert<Health>>,
    owners: Query<(&Health, Option<&ShownHealth>)>,
    mut commands: Commands,
) {
    if let Ok((health, shown)) = owners.get(insert.entity) {
        let current = ShownHealth(health.state().health);
        if shown != Some(&current) {
            commands.entity(insert.entity).try_insert(current);
        }
    }
}

pub(crate) fn hide_removed_health(
    remove: On<Remove<Health>>,
    owners: Query<(), With<ShownHealth>>,
    mut commands: Commands,
) {
    if owners.contains(remove.entity) {
        commands
            .entity(remove.entity)
            .try_remove::<(ShownHealth, DeathPose)>();
    }
}

pub(crate) fn show_death(
    insert: On<Insert<Dying>>,
    owners: Query<&Dying, With<Health>>,
    mut commands: Commands,
) {
    if owners.get(insert.entity).is_ok_and(Dying::died) {
        commands.entity(insert.entity).try_insert(DeathPose);
    }
}

pub(crate) fn hide_death(
    remove: On<Remove<Dying>>,
    owners: Query<(), With<DeathPose>>,
    mut commands: Commands,
) {
    if owners.contains(remove.entity) {
        commands.entity(remove.entity).try_remove::<DeathPose>();
    }
}
