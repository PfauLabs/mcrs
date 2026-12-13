use bevy::prelude::*;
use mcrs_minecraft_damage::Vitals;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundRespawn, ClientboundSetEntityData, ClientboundSetHealth,
};
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_protocol_field::entity_data_index::HEALTH;

use mcrs_minecraft_client_session::{JoinedGame, Player};

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct FoodLevel {
    pub food: i32,
    pub saturation: f32,
}

pub(crate) const NEW_PLAYER_VITALS: Vitals = Vitals::new(20.0);
pub(crate) const NEW_PLAYER_FOOD: FoodLevel = FoodLevel {
    food: 20,
    saturation: 5.0,
};

fn with_health(current: Vitals, health: f32) -> Vitals {
    Vitals {
        health,
        death_time: (health <= 0.0).then_some(0),
        ..current
    }
}

pub(crate) fn on_set_health(
    event: On<Received<ClientboundSetHealth>>,
    mut player: Query<(&mut Vitals, &mut FoodLevel), With<Player>>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let Ok((mut vitals, mut food_level)) = player.single_mut() else {
        return;
    };
    let received = with_health(*vitals, packet.health);
    vitals.set_if_neq(received);
    food_level.set_if_neq(FoodLevel {
        food: packet.food.0,
        saturation: packet.saturation,
    });
}

pub(crate) fn on_set_entity_data(
    event: On<Received<ClientboundSetEntityData<'static>>>,
    connections: Query<&JoinedGame>,
    mut player: Query<&mut Vitals, With<Player>>,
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
    let health =
        packet
            .metadata
            .0
            .iter()
            .rev()
            .find_map(|entry| match (entry.index, &entry.value) {
                (HEALTH, MetaDataValue::Float(health)) => Some(*health),
                _ => None,
            });
    if let Some(health) = health
        && let Ok(mut vitals) = player.single_mut()
    {
        let received = with_health(*vitals, health);
        vitals.set_if_neq(received);
    }
}

pub(crate) fn on_respawn(
    event: On<Received<ClientboundRespawn>>,
    mut player: Query<(&mut Vitals, &mut FoodLevel), With<Player>>,
) {
    if event
        .packet()
        .is_some_and(|packet| packet.data_to_keep & ClientboundRespawn::KEEP_ENTITY_DATA == 0)
        && let Ok((mut vitals, mut food_level)) = player.single_mut()
    {
        vitals.set_if_neq(NEW_PLAYER_VITALS);
        food_level.set_if_neq(NEW_PLAYER_FOOD);
    }
}
