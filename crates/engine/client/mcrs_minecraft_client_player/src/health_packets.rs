use bevy::prelude::*;
use mcrs_minecraft_engine_damage::HealthRequest;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundDamageEvent, ClientboundRespawn, ClientboundSetEntityData, ClientboundSetHealth,
};
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_protocol_field::entity_data_index::HEALTH;

use mcrs_minecraft_client_session::{JoinedGame, Player};

const PLAYER_ABSORPTION_INDEX: u8 = 17;
const HURT_COOLDOWN_DECREASE: u8 = 20;
const HURT_COOLDOWN_INCREASE: u8 = 10;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HurtCooldownSet;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct HealthHurtCooldown {
    pub ticks: u8,
    last_packet_health: Option<f32>,
}

impl HealthHurtCooldown {
    fn on_health_packet(&mut self, next: f32) {
        let Some(previous) = self.last_packet_health.replace(next) else {
            return;
        };
        if next < previous {
            self.ticks = HURT_COOLDOWN_DECREASE;
        } else if next > previous {
            self.ticks = HURT_COOLDOWN_INCREASE;
        }
    }

    fn on_damage(&mut self) {
        self.ticks = HURT_COOLDOWN_DECREASE;
    }

    fn tick(&mut self) {
        self.ticks = self.ticks.saturating_sub(1);
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct FoodLevel {
    pub food: i32,
    pub saturation: f32,
}

pub(crate) const NEW_PLAYER_HEALTH: f32 = 20.0;
pub(crate) const NEW_PLAYER_FOOD: FoodLevel = FoodLevel {
    food: 20,
    saturation: 5.0,
};

pub(crate) fn on_set_health(
    event: On<Received<ClientboundSetHealth>>,
    mut player: Query<(Entity, &mut FoodLevel, &mut HealthHurtCooldown), With<Player>>,
    mut requests: MessageWriter<HealthRequest>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let Ok((entity, mut food_level, mut cooldown)) = player.single_mut() else {
        return;
    };
    requests.write(HealthRequest::set(entity, packet.health));
    let mut next_cooldown = *cooldown;
    next_cooldown.on_health_packet(packet.health);
    cooldown.set_if_neq(next_cooldown);
    food_level.set_if_neq(FoodLevel {
        food: packet.food.0,
        saturation: packet.saturation,
    });
}

pub(crate) fn on_set_entity_data(
    event: On<Received<ClientboundSetEntityData<'static>>>,
    connections: Query<&JoinedGame>,
    mut player: Query<(Entity, &mut HealthHurtCooldown), With<Player>>,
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
    let mut health = None;
    let mut absorption = None;
    for entry in packet.metadata.0.iter().rev() {
        match (entry.index, &entry.value) {
            (HEALTH, MetaDataValue::Float(value)) if health.is_none() => health = Some(*value),
            (PLAYER_ABSORPTION_INDEX, MetaDataValue::Float(value)) if absorption.is_none() => {
                absorption = Some(*value);
            }
            _ => {}
        }
        if health.is_some() && absorption.is_some() {
            break;
        }
    }
    if (health.is_some() || absorption.is_some())
        && let Ok((entity, mut cooldown)) = player.single_mut()
    {
        if let Some(health) = health {
            requests.write(HealthRequest::set(entity, health));
            let mut next_cooldown = *cooldown;
            next_cooldown.on_health_packet(health);
            cooldown.set_if_neq(next_cooldown);
        }
        if let Some(absorption) = absorption {
            requests.write(HealthRequest::set_absorption(entity, absorption));
        }
    }
}

pub(crate) fn on_damage_event(
    event: On<Received<ClientboundDamageEvent>>,
    connections: Query<&JoinedGame>,
    mut player: Query<&mut HealthHurtCooldown, With<Player>>,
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
    if let Ok(mut cooldown) = player.single_mut() {
        let mut next = *cooldown;
        next.on_damage();
        cooldown.set_if_neq(next);
    }
}

pub(crate) fn on_respawn(
    event: On<Received<ClientboundRespawn>>,
    mut player: Query<(Entity, &mut FoodLevel, &mut HealthHurtCooldown), With<Player>>,
    mut requests: MessageWriter<HealthRequest>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let Ok((entity, mut food_level, mut cooldown)) = player.single_mut() else {
        return;
    };
    cooldown.set_if_neq(HealthHurtCooldown::default());
    if packet.data_to_keep & ClientboundRespawn::KEEP_ENTITY_DATA == 0 {
        requests.write(HealthRequest::reset(entity, NEW_PLAYER_HEALTH));
        food_level.set_if_neq(NEW_PLAYER_FOOD);
    }
}

pub(crate) fn has_hurt_cooldown(players: Query<&HealthHurtCooldown, With<Player>>) -> bool {
    players.iter().any(|cooldown| cooldown.ticks > 0)
}

pub(crate) fn tick_hurt_cooldown(mut players: Query<&mut HealthHurtCooldown, With<Player>>) {
    for mut cooldown in &mut players {
        if cooldown.ticks > 0 {
            let mut next = *cooldown;
            next.tick();
            cooldown.set_if_neq(next);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::DVec3;
    use mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD;
    use mcrs_minecraft_engine_damage::{
        Health, HealthRequestPlugin, InitialHealth, spawn_health_now,
    };
    use mcrs_minecraft_engine_packet_events::PacketDispatcher;
    use mcrs_minecraft_game_mode::GameMode;
    use mcrs_minecraft_protocol::{Encode, Packet, VarInt};
    use mcrs_minecraft_protocol_field::entity::{Metadata, MetadataEntry};
    use mcrs_minecraft_protocol_field::player::PlayerSpawnInfo;
    use mcrs_minecraft_resource_id::Id;

    fn deliver<P: Packet + Encode>(app: &mut App, conn: Entity, packet: &P) {
        let mut data = Vec::new();
        packet.encode(&mut data).unwrap();
        let trigger = PacketDispatcher::clientbound()
            .with_play(mcrs_minecraft_client_session::GAME_CLIENTBOUND)
            .dispatch(P::STATE, P::ID, &data)
            .unwrap()
            .unwrap();
        trigger.raise(app.world_mut().commands(), conn, data.into());
        app.world_mut().flush();
    }

    fn meta(index: u8, value: f32) -> MetadataEntry<'static> {
        MetadataEntry {
            index,
            value: MetaDataValue::Float(value),
        }
    }

    enum Step {
        Health(f32),
        Data(i32, &'static [(u8, f32)]),
        Damage(i32),
        Tick(u8),
        Respawn,
    }

    #[test]
    fn chh_src_003_and_chh_blk_001_track_absorption_and_hurt_cooldown() {
        let mut app = App::new();
        app.add_plugins(HealthRequestPlugin)
            .register_required_components::<Player, HealthHurtCooldown>()
            .add_observer(on_set_health)
            .add_observer(on_set_entity_data)
            .add_observer(on_damage_event)
            .add_observer(on_respawn)
            .add_systems(
                FixedPostUpdate,
                tick_hurt_cooldown
                    .in_set(HurtCooldownSet)
                    .run_if(has_hurt_cooldown),
            );
        let conn = app
            .world_mut()
            .spawn(JoinedGame {
                player_id: 7,
                dimensions: vec![OVERWORLD.into()],
            })
            .id();
        let player = app.world_mut().spawn((Player, NEW_PLAYER_FOOD)).id();
        spawn_health_now(
            &mut app.world_mut().entity_mut(player),
            InitialHealth::new(NEW_PLAYER_HEALTH),
        );
        let cases = [
            (Step::Health(20.0), 20.0, 0.0, 0),
            (Step::Health(15.0), 15.0, 0.0, 20),
            (Step::Health(15.0), 15.0, 0.0, 20),
            (Step::Health(18.0), 18.0, 0.0, 10),
            (
                Step::Data(99, &[(HEALTH, 1.0), (PLAYER_ABSORPTION_INDEX, 6.0)]),
                18.0,
                0.0,
                10,
            ),
            (
                Step::Data(7, &[(HEALTH, 12.0), (PLAYER_ABSORPTION_INDEX, 4.0)]),
                12.0,
                4.0,
                20,
            ),
            (Step::Data(7, &[(HEALTH, 14.0)]), 14.0, 4.0, 10),
            (Step::Damage(99), 14.0, 4.0, 10),
            (Step::Damage(7), 14.0, 4.0, 20),
            (Step::Tick(25), 14.0, 4.0, 0),
            (Step::Respawn, 20.0, 0.0, 0),
            (Step::Health(10.0), 10.0, 0.0, 0),
        ];
        for (step, expected_hp, expected_abs, expected_k) in cases {
            match step {
                Step::Health(health) => deliver(
                    &mut app,
                    conn,
                    &ClientboundSetHealth {
                        health,
                        food: VarInt(20),
                        saturation: 5.0,
                    },
                ),
                Step::Data(id, entries) => deliver(
                    &mut app,
                    conn,
                    &ClientboundSetEntityData {
                        entity_id: VarInt(id),
                        metadata: Metadata(entries.iter().map(|&(i, v)| meta(i, v)).collect()),
                    },
                ),
                Step::Damage(id) => deliver(
                    &mut app,
                    conn,
                    &ClientboundDamageEvent {
                        entity_id: VarInt(id),
                        damage_type: VarInt(0),
                        cause_entity_id: VarInt(0),
                        direct_entity_id: VarInt(0),
                        source_position: Some(DVec3::ZERO),
                    },
                ),
                Step::Tick(n) => {
                    for _ in 0..n {
                        app.world_mut().run_schedule(FixedPostUpdate);
                    }
                }
                Step::Respawn => deliver(
                    &mut app,
                    conn,
                    &ClientboundRespawn {
                        player_spawn_info: PlayerSpawnInfo::new(
                            Id::checked(0, 1).unwrap(),
                            OVERWORLD.into(),
                            GameMode::Survival,
                        ),
                        data_to_keep: 0,
                    },
                ),
            }
            app.world_mut().run_schedule(Update);
            let state = *app.world().get::<Health>(player).unwrap().state();
            let k = app.world().get::<HealthHurtCooldown>(player).unwrap().ticks;
            assert_eq!(
                (state.health, state.absorption, k),
                (expected_hp, expected_abs, expected_k)
            );
        }
    }

    #[test]
    fn chh_blk_001_consecutive_same_frame_packets_track_direction() {
        let mut app = App::new();
        app.add_plugins(HealthRequestPlugin)
            .register_required_components::<Player, HealthHurtCooldown>()
            .add_observer(on_set_health);
        let conn = app
            .world_mut()
            .spawn(JoinedGame {
                player_id: 7,
                dimensions: vec![OVERWORLD.into()],
            })
            .id();
        let player = app.world_mut().spawn((Player, NEW_PLAYER_FOOD)).id();
        spawn_health_now(
            &mut app.world_mut().entity_mut(player),
            InitialHealth::new(NEW_PLAYER_HEALTH),
        );
        for health in [20.0, 12.0, 16.0] {
            deliver(
                &mut app,
                conn,
                &ClientboundSetHealth {
                    health,
                    food: VarInt(20),
                    saturation: 5.0,
                },
            );
        }
        assert_eq!(
            app.world().get::<HealthHurtCooldown>(player).unwrap().ticks,
            HURT_COOLDOWN_INCREASE
        );
        app.world_mut().run_schedule(Update);
        assert_eq!(
            app.world().get::<Health>(player).unwrap().state().health,
            16.0
        );
    }
}
