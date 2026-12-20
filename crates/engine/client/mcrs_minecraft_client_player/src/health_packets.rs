use bevy::prelude::*;
use mcrs_minecraft_engine_damage::{HealthRequest, HurtTimers};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundDamageEvent, ClientboundLogin, ClientboundRespawn, ClientboundSetEntityData,
    ClientboundSetHealth,
};
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_protocol_field::entity_data_index::{HEALTH, PLAYER_ABSORPTION};

use mcrs_minecraft_client_session::{JoinedGame, Player};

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
    mut player: Query<(Entity, &mut FoodLevel, &mut HealthPackets), With<Player>>,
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
    event: On<Received<ClientboundSetEntityData<'static>>>,
    connections: Query<&JoinedGame>,
    mut player: Query<(Entity, &mut HealthPackets), With<Player>>,
    mut requests: MessageWriter<HealthRequest>,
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
    let last_float = |index: u8| {
        packet
            .metadata
            .0
            .iter()
            .rev()
            .find_map(|entry| match entry.value {
                MetaDataValue::Float(value) if entry.index == index => Some(value),
                _ => None,
            })
    };
    let health = last_float(HEALTH);
    let absorption = last_float(PLAYER_ABSORPTION);
    if health.is_none() && absorption.is_none() {
        return;
    }
    let Ok((entity, mut packets)) = player.single_mut() else {
        return;
    };
    if let Some(health) = health {
        requests.write(packets.request(entity, health));
        packets.set_if_neq(HealthPackets::Seen);
    }
    if let Some(absorption) = absorption {
        requests.write(HealthRequest::set_absorption(entity, absorption));
    }
}

pub(crate) fn on_damage_event(
    event: On<Received<ClientboundDamageEvent>>,
    connections: Query<&JoinedGame>,
    player: Query<Entity, With<Player>>,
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

fn renew_player(
    entity: Entity,
    mut food_level: Mut<FoodLevel>,
    mut packets: Mut<HealthPackets>,
    requests: &mut MessageWriter<HealthRequest>,
) {
    packets.set_if_neq(HealthPackets::Awaited);
    food_level.set_if_neq(NEW_PLAYER_FOOD);
    requests.write(HealthRequest::reset(entity, NEW_PLAYER_HEALTH));
}

pub(crate) fn on_login(
    _event: On<Received<ClientboundLogin>>,
    mut player: Query<(Entity, &mut FoodLevel, &mut HealthPackets), With<Player>>,
    mut requests: MessageWriter<HealthRequest>,
) {
    if let Ok((entity, food_level, packets)) = player.single_mut() {
        renew_player(entity, food_level, packets, &mut requests);
    }
}

pub(crate) fn on_respawn(
    event: On<Received<ClientboundRespawn>>,
    mut player: Query<(Entity, &mut FoodLevel, &mut HealthPackets), With<Player>>,
    mut requests: MessageWriter<HealthRequest>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let Ok((entity, food_level, mut packets)) = player.single_mut() else {
        return;
    };
    if packet.data_to_keep & ClientboundRespawn::KEEP_ENTITY_DATA == 0 {
        renew_player(entity, food_level, packets, &mut requests);
    } else {
        packets.set_if_neq(HealthPackets::Awaited);
        requests.write(HealthRequest::set_damage_cooldown(entity, 0));
    }
}

pub(crate) fn has_damage_cooldown(players: Query<&HurtTimers, With<Player>>) -> bool {
    players
        .iter()
        .any(|timers| timers.state().damage_cooldown > 0)
}

pub(crate) fn count_damage_cooldown(mut players: Query<&mut HurtTimers, With<Player>>) {
    for mut timers in &mut players {
        if timers.state().damage_cooldown > 0 {
            timers.decrease_damage_cooldown();
        }
    }
}
