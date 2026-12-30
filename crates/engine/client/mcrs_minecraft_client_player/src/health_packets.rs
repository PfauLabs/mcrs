use bevy::prelude::*;
use mcrs_minecraft_engine_health::HealthRequest;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_environment_damage::Air;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundDamageEvent, ClientboundSetHealth,
};
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, MetadataEntry};
use mcrs_minecraft_protocol_field::entity_data_index::{AIR_SUPPLY, HEALTH, PLAYER_ABSORPTION};

use mcrs_minecraft_client_session::{
    AcceptedEntityData, JoinedGame, LocalPlayer, LocalPlayerSpawned,
};

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct FoodLevel {
    pub food: i32,
    pub saturation: f32,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum HealthPackets {
    #[default]
    Awaited,
    Seen,
}

impl HealthPackets {
    const fn request(self, target: Entity, health: f32) -> HealthRequest {
        match self {
            Self::Awaited => HealthRequest::set(target, health),
            Self::Seen => HealthRequest::received(target, health),
        }
    }
}

pub(crate) const NEW_PLAYER_HEALTH: f32 = 20.0;
pub(crate) const NEW_PLAYER_FOOD: FoodLevel = FoodLevel {
    food: 20,
    saturation: 5.0,
};

pub(crate) fn on_set_health(
    event: On<Received<ClientboundSetHealth>>,
    mut player: Query<(Entity, &mut FoodLevel, &mut HealthPackets), With<LocalPlayer>>,
    mut requests: MessageWriter<HealthRequest>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let Ok((entity, mut food_level, mut packets)) = player.single_mut() else {
        return;
    };
    requests.write(packets.request(entity, packet.health));
    packets.set_if_neq(HealthPackets::Seen);
    food_level.set_if_neq(FoodLevel {
        food: packet.food.0,
        saturation: packet.saturation,
    });
}

pub(crate) fn on_set_entity_data(
    event: On<AcceptedEntityData>,
    connections: Query<&JoinedGame>,
    mut player: Query<(Entity, &mut HealthPackets), With<LocalPlayer>>,
    mut requests: MessageWriter<HealthRequest>,
    mut commands: Commands,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    if !connections
        .get(event.entity)
        .is_ok_and(|joined| joined.player_id == packet.entity_id.0)
    {
        return;
    }
    let Ok((entity, mut packets)) = player.single_mut() else {
        return;
    };
    let entries = &packet.metadata.0;
    if let Some(health) = last_entry(entries, HEALTH, float) {
        requests.write(packets.request(entity, health));
        packets.set_if_neq(HealthPackets::Seen);
    }
    if let Some(absorption) = last_entry(entries, PLAYER_ABSORPTION, float) {
        requests.write(HealthRequest::set_absorption(entity, absorption));
    }
    if let Some(ticks) = last_entry(entries, AIR_SUPPLY, air_ticks) {
        commands.entity(entity).try_insert(Air::new(ticks));
    }
}

fn last_entry<T>(
    entries: &[MetadataEntry],
    index: u8,
    read: impl Fn(&MetaDataValue) -> Option<T>,
) -> Option<T> {
    entries
        .iter()
        .rev()
        .filter(|entry| entry.index == index)
        .find_map(|entry| read(&entry.value))
}

const fn float(value: &MetaDataValue) -> Option<f32> {
    match value {
        MetaDataValue::Float(value) => Some(*value),
        _ => None,
    }
}

fn air_ticks(value: &MetaDataValue) -> Option<i16> {
    match value {
        MetaDataValue::VarInt(ticks) => i16::try_from(ticks.0).ok(),
        _ => None,
    }
}

pub(crate) fn on_damage_event(
    event: On<Received<ClientboundDamageEvent>>,
    connections: Query<&JoinedGame>,
    player: Query<Entity, With<LocalPlayer>>,
    mut requests: MessageWriter<HealthRequest>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    if connections
        .get(event.entity)
        .is_ok_and(|joined| joined.player_id == packet.entity_id.0)
        && let Ok(entity) = player.single()
    {
        requests.write(HealthRequest::damage_event(entity));
    }
}

fn new_local_player(
    entity: Entity,
    mut food_level: Mut<FoodLevel>,
    mut packets: Mut<HealthPackets>,
    requests: &mut MessageWriter<HealthRequest>,
) {
    packets.set_if_neq(HealthPackets::Awaited);
    food_level.set_if_neq(NEW_PLAYER_FOOD);
    requests.write(HealthRequest::reset(entity, NEW_PLAYER_HEALTH));
}

pub(crate) fn on_local_player_spawned(
    event: On<LocalPlayerSpawned>,
    mut player: Query<(&mut FoodLevel, &mut HealthPackets)>,
    mut requests: MessageWriter<HealthRequest>,
    mut commands: Commands,
) {
    let Ok((mut food_level, mut packets)) = player.get_mut(event.entity) else {
        return;
    };
    if event.spawn.kept().entity_data() {
        packets.set_if_neq(HealthPackets::Awaited);
        food_level.set_if_neq(NEW_PLAYER_FOOD);
        requests.write(HealthRequest::set_damage_cooldown(event.entity, 0));
    } else {
        new_local_player(event.entity, food_level, packets, &mut requests);
        commands.entity(event.entity).try_insert(Air::default());
    }
}
