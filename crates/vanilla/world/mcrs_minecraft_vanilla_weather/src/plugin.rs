use bevy_app::{App, FixedUpdate, Plugin, Update};
use bevy_ecs::change_detection::Tick;
use bevy_ecs::prelude::*;
use glam::DVec3;
use mcrs_minecraft_command_effects::{AppCommandsExt, report_registration};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_dimension::{
    AddDimensionPlugins, CellEntityIds, Dimension, GameRules, HasWeather,
};
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_shared::Weather;
use mcrs_minecraft_engine_tick::{GameTickSystems, TickSet, tick_runs_normally};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_protocol_clientbound::GameEventKind;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundGameEvent;
use uuid::Uuid;

use crate::command::{self, apply_weather_edit};
use crate::lightning::{
    ActiveLightningBolts, LIGHTNING_LIFETIME_TICKS, LightningSpawned, encode_lightning_bolt,
    encode_remove_entities,
};
use crate::weather_cycle::WeatherCycle;

const LIGHTNING_HORIZONTAL_RADIUS: f64 = 48.0;
const FALLBACK_ENTITY_ID_BASE: i32 = 1_000_000;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct HostWeatherSync {
    pub(crate) local_edit: Option<(Weather, Tick)>,
    pub(crate) host_echo: Option<Weather>,
}

pub struct VanillaWeatherPlugin;

impl Plugin for VanillaWeatherPlugin {
    fn build(&self, app: &mut App) {
        app.add_command_effect(apply_weather_edit);
        report_registration("weather", app.add_command(command::build, command::run));
        app.add_dimension_plugin(DimensionWeatherPlugin);
    }
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WeatherTickSet;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WeatherJoinSet;

#[derive(Clone, Copy, Default)]
pub struct DimensionWeatherPlugin;

impl Plugin for DimensionWeatherPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WeatherCycle>()
            .init_resource::<ActiveLightningBolts>()
            .init_resource::<HostWeatherSync>()
            .add_message::<LightningSpawned>()
            .add_systems(
                FixedUpdate,
                (sync_host_weather, tick_weather)
                    .chain()
                    .run_if(tick_runs_normally)
                    .in_set(GameTickSystems)
                    .in_set(TickSet::Output)
                    .in_set(WeatherTickSet),
            )
            .add_systems(
                Update,
                sync_weather_to_joined_players.in_set(WeatherJoinSet),
            );
    }
}

fn dimension_has_weather(dimensions: &Query<Has<HasWeather>, With<Dimension>>) -> bool {
    let mut saw_dimension = false;
    for has_weather in dimensions {
        saw_dimension = true;
        if has_weather {
            return true;
        }
    }
    !saw_dimension
}

fn sync_host_weather(
    dimensions: Query<Has<HasWeather>, With<Dimension>>,
    host_weather: Option<Res<Weather>>,
    mut sync: ResMut<HostWeatherSync>,
    mut cycle: ResMut<WeatherCycle>,
) {
    if !dimension_has_weather(&dimensions) {
        *sync = HostWeatherSync::default();
        return;
    }
    let Some(weather) = host_weather else {
        *sync = HostWeatherSync::default();
        return;
    };
    if !weather.is_changed() {
        *sync = HostWeatherSync::default();
        return;
    }
    let current = *weather;
    if let Some((expected, change_tick)) = sync.local_edit.take()
        && expected == current
    {
        if weather.last_changed() != change_tick {
            sync.host_echo = None;
        }
        return;
    }
    if sync.host_echo.take() == Some(current) {
        return;
    }
    cycle.apply_host_weather(current);
}

fn send_game_event(
    players: &Query<(&Owner, Option<&Transform>), With<Player>>,
    writer: &mut MessageWriter<OutboundPlayerPacket>,
    game_event: GameEventKind,
) {
    for (&Owner(session), _) in players {
        writer.write(to(
            session,
            PacketPayload::GameEvent(ClientboundGameEvent { game_event }),
        ));
    }
}

fn broadcast_replication(
    players: &Query<(&Owner, Option<&Transform>), With<Player>>,
    writer: &mut MessageWriter<OutboundPlayerPacket>,
    encoded: bytes::Bytes,
) {
    for (&Owner(session), _) in players {
        writer.write(to(
            session,
            PacketPayload::Replication(vec![encoded.clone()]),
        ));
    }
}

fn tick_weather(
    dimensions: Query<Has<HasWeather>, With<Dimension>>,
    rules: Option<Res<GameRules>>,
    mut cycle: ResMut<WeatherCycle>,
    mut active_bolts: ResMut<ActiveLightningBolts>,
    players: Query<(&Owner, Option<&Transform>), With<Player>>,
    mut entity_ids: Option<ResMut<CellEntityIds>>,
    mut fallback_id: Local<i32>,
    mut last_raining_sent: Local<bool>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut strikes: MessageWriter<LightningSpawned>,
) {
    if !dimension_has_weather(&dimensions) {
        return;
    }
    let expired = active_bolts.tick_expired();
    if let Some(encoded) = encode_remove_entities(&expired) {
        broadcast_replication(&players, &mut packets, encoded);
    }

    let advance_weather = rules.is_none_or(|rules| rules.is_on(GameRule::AdvanceWeather));
    let mut draw = |min: u32, max: u32| {
        if min >= max {
            min
        } else {
            rand::random_range(min..=max)
        }
    };
    let step = cycle.step(advance_weather, &mut draw);

    if step.rain_started || (cycle.raining && !*last_raining_sent) {
        send_game_event(&players, &mut packets, GameEventKind::BeginRaining);
        *last_raining_sent = true;
    } else if step.rain_ended || (!cycle.raining && *last_raining_sent) {
        send_game_event(&players, &mut packets, GameEventKind::EndRaining);
        *last_raining_sent = false;
    }

    if let Some(rain) = step.rain_level_changed {
        send_game_event(&players, &mut packets, GameEventKind::RainLevelChange(rain));
    }
    if let Some(thunder) = step.thunder_level_changed {
        send_game_event(
            &players,
            &mut packets,
            GameEventKind::ThunderLevelChange(thunder),
        );
    }

    if step.strike_lightning
        && let Some(anchor) = pick_lightning_anchor(&players)
    {
        let dx = rand::random_range(-LIGHTNING_HORIZONTAL_RADIUS..=LIGHTNING_HORIZONTAL_RADIUS);
        let dz = rand::random_range(-LIGHTNING_HORIZONTAL_RADIUS..=LIGHTNING_HORIZONTAL_RADIUS);
        let position = DVec3::new(anchor.x + dx, anchor.y, anchor.z + dz);
        let entity_id = allocate_entity_id(entity_ids.as_deref_mut(), &mut fallback_id);
        let uuid = Uuid::from_u128(rand::random());
        if let Some(encoded) = encode_lightning_bolt(entity_id, uuid, position) {
            broadcast_replication(&players, &mut packets, encoded);
            active_bolts.track(entity_id, LIGHTNING_LIFETIME_TICKS);
            strikes.write(LightningSpawned {
                entity_id,
                position,
            });
        }
    }
}

fn pick_lightning_anchor(
    players: &Query<(&Owner, Option<&Transform>), With<Player>>,
) -> Option<DVec3> {
    let count = players.iter().count();
    if count == 0 {
        return None;
    }
    let chosen = rand::random_range(0..count);
    players
        .iter()
        .nth(chosen)
        .map(|(_, transform)| transform.map_or(DVec3::ZERO, |t| t.translation))
}

fn allocate_entity_id(entity_ids: Option<&mut CellEntityIds>, fallback: &mut i32) -> i32 {
    if let Some(ids) = entity_ids
        && let Some(id) = ids.allocate()
        && let Ok(raw) = i32::try_from(id.0)
    {
        return raw;
    }
    if *fallback < FALLBACK_ENTITY_ID_BASE {
        *fallback = FALLBACK_ENTITY_ID_BASE;
    }
    let next = *fallback;
    *fallback = fallback.saturating_add(1);
    next
}

fn sync_weather_to_joined_players(
    dimensions: Query<Has<HasWeather>, With<Dimension>>,
    cycle: Res<WeatherCycle>,
    joined: Query<&Owner, (With<Player>, Added<Owner>)>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    if !dimension_has_weather(&dimensions) {
        return;
    }
    for &Owner(session) in &joined {
        if cycle.raining {
            packets.write(to(
                session,
                PacketPayload::GameEvent(ClientboundGameEvent {
                    game_event: GameEventKind::BeginRaining,
                }),
            ));
        }
        if cycle.rain_level > 0.0 {
            packets.write(to(
                session,
                PacketPayload::GameEvent(ClientboundGameEvent {
                    game_event: GameEventKind::RainLevelChange(cycle.rain_level),
                }),
            ));
        }
        if cycle.thunder_level > 0.0 {
            packets.write(to(
                session,
                PacketPayload::GameEvent(ClientboundGameEvent {
                    game_event: GameEventKind::ThunderLevelChange(cycle.thunder_level),
                }),
            ));
        }
    }
}
