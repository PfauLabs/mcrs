use bevy::prelude::*;
use glam::{DVec3, Vec3};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_connection::ConnectionEnded;
use mcrs_minecraft_client_entity::NetworkEntities;
use mcrs_minecraft_client_local_player::SwingTrigger;
use mcrs_minecraft_client_options::{ClientOptions, SoundCategory};
use mcrs_minecraft_client_player::LocalMotion;
use mcrs_minecraft_client_session::{JoinedGame, Player, look_direction, session_boundary};
use mcrs_minecraft_dimension_environment::environment::WeatherLevel;
use mcrs_minecraft_engine_entity::Transform as PhysicsTransform;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::Motion;
use mcrs_minecraft_fog::CameraMedium;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundAddEntity, ClientboundLevelEvent, ClientboundSound, ClientboundSoundEntity,
    ClientboundTakeItemEntity,
};
use mcrs_minecraft_protocol_clientbound::sound::SoundHolder;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_render_frame::{ActiveCameraMedium, CameraWorldPosition};
use mcrs_minecraft_render_weather::{BiomeClimateTable, PrecipitationKind, Roofs};
use mcrs_minecraft_sound_key::registry_keys::SOUND_EVENT;
use mcrs_minecraft_volume::BiomeVolume;
use mcrs_voxel::{BlockPos, BlockStateId};

use crate::block_sound::{BlockSoundKind, resolve_block_sound};
use crate::reactive::{
    EVENT_LIGHTNING_THUNDER, EVENT_PLAYER_SWING, PlayerAudioSnapshot, ReactiveAudioState,
    step_ambient_audio, step_player_reactive_audio,
};
use crate::sink::{AmbientSlot, AudioEngine, PlaySoundRequest};
use crate::spatial::sound_category_of;

const LEVEL_EVENT_BLOCK_BREAK: i32 = 2001;

#[derive(Clone, Copy, Debug, Default)]
pub struct ClientAudioPlugin;

impl Plugin for ClientAudioPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<AudioEngine>() {
            app.insert_resource(AudioEngine::discover());
        }
        app.init_resource::<ReactiveAudioState>()
            .add_message::<ConnectionEnded>()
            .add_message::<SwingTrigger>()
            .add_observer(on_clientbound_sound)
            .add_observer(on_clientbound_sound_entity)
            .add_observer(on_level_event)
            .add_observer(on_add_entity)
            .add_observer(on_take_item_entity)
            .add_systems(
                Update,
                (
                    reset_on_session_boundary.run_if(session_boundary),
                    sync_audio_volumes.run_if(resource_exists::<ClientOptions>),
                    update_audio_listener,
                    tick_reactive_audio,
                    poll_audio_engine,
                )
                    .chain(),
            );
    }
}

fn resolve_sound_holder(
    holder: &SoundHolder,
    registries: Option<&CurrentRegistries>,
) -> Option<(String, Option<f32>)> {
    match holder {
        SoundHolder::Direct {
            location,
            fixed_range,
        } => Some((location.as_str().to_owned(), *fixed_range)),
        SoundHolder::Registry(id) => {
            let names = registries?.names_of(SOUND_EVENT.location())?;
            let name = names.get(usize::from(*id))?;
            Some((name.as_str().to_owned(), None))
        }
    }
}

fn on_clientbound_sound(
    event: On<Received<ClientboundSound>>,
    registries: Option<Res<CurrentRegistries>>,
    mut engine: ResMut<AudioEngine>,
    mut reactive: ResMut<ReactiveAudioState>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let Some((event_name, fixed_range)) =
        resolve_sound_holder(&packet.sound, registries.as_deref())
    else {
        return;
    };
    if event_name == EVENT_LIGHTNING_THUNDER || event_name == "entity.lightning_bolt.thunder" {
        reactive.cancel_thunder_fallback();
    }
    engine.play_sound(PlaySoundRequest {
        event: event_name,
        category: sound_category_of(packet.source),
        position: Some(packet.position()),
        volume: packet.volume,
        pitch: packet.pitch,
        fixed_range,
        seed: packet.seed,
    });
}

fn on_clientbound_sound_entity(
    event: On<Received<ClientboundSoundEntity>>,
    registries: Option<Res<CurrentRegistries>>,
    connections: Query<&JoinedGame>,
    local_player: Query<&PhysicsTransform, With<Player>>,
    entities: Option<Res<NetworkEntities>>,
    motions: Query<&Motion>,
    mut engine: ResMut<AudioEngine>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let Some((event_name, fixed_range)) =
        resolve_sound_holder(&packet.sound, registries.as_deref())
    else {
        return;
    };
    let entity_id = packet.entity_id.0;
    let is_local = connections
        .get(event.entity)
        .is_ok_and(|joined| joined.player_id == entity_id);
    let position = if is_local {
        local_player.single().ok().map(|t| t.translation)
    } else {
        entities
            .as_deref()
            .and_then(|table| table.get(entity_id))
            .and_then(|entity| motions.get(entity).ok())
            .map(|motion| motion.current.position)
    };
    let Some(position) = position else {
        return;
    };
    engine.play_sound(PlaySoundRequest {
        event: event_name,
        category: sound_category_of(packet.source),
        position: Some(position),
        volume: packet.volume,
        pitch: packet.pitch,
        fixed_range,
        seed: packet.seed,
    });
}

fn on_level_event(
    event: On<Received<ClientboundLevelEvent>>,
    blocks: Option<Res<Blocks>>,
    registries: Option<Res<CurrentRegistries>>,
    mut engine: ResMut<AudioEngine>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    if packet.effect != LEVEL_EVENT_BLOCK_BREAK {
        return;
    }
    let Some(blocks) = blocks else {
        return;
    };
    let Ok(raw_state) = u16::try_from(packet.effect_data) else {
        return;
    };
    let Some(state_id) = BlockStateId::checked(raw_state, blocks.state_count()) else {
        return;
    };
    let Some(resolved) = resolve_block_sound(
        &blocks,
        registries.as_deref(),
        state_id,
        BlockSoundKind::Break,
    ) else {
        return;
    };
    let seed = engine.next_seed();
    engine.play_sound(PlaySoundRequest {
        event: resolved.event,
        category: SoundCategory::Blocks,
        position: Some(packet.pos.as_dvec3() + DVec3::splat(0.5)),
        volume: (resolved.volume + 1.0) * 0.5,
        pitch: resolved.pitch * 0.8,
        fixed_range: None,
        seed,
    });
}

fn on_add_entity(
    event: On<Received<ClientboundAddEntity>>,
    mut reactive: ResMut<ReactiveAudioState>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    if packet.kind == EntityType::LightningBolt {
        reactive.queue_thunder_fallback(packet.pos);
    }
}

fn on_take_item_entity(
    event: On<Received<ClientboundTakeItemEntity>>,
    mut engine: ResMut<AudioEngine>,
) {
    if event.packet().is_none() {
        return;
    }
    let seed = engine.next_seed();
    let jitter = ((seed.unsigned_abs() % 1000) as f32) / 1000.0;
    engine.play_sound(PlaySoundRequest {
        event: "minecraft:entity.item.pickup".to_owned(),
        category: SoundCategory::Players,
        position: None,
        volume: 0.2,
        pitch: 1.0 + jitter * 0.8,
        fixed_range: None,
        seed,
    });
}

fn reset_on_session_boundary(
    mut reactive: ResMut<ReactiveAudioState>,
    mut engine: ResMut<AudioEngine>,
) {
    reactive.reset();
    engine.set_ambient_loop(AmbientSlot::Rain, None, 0.0);
    engine.set_ambient_loop(AmbientSlot::Underwater, None, 0.0);
}

fn sync_audio_volumes(options: Res<ClientOptions>, mut engine: ResMut<AudioEngine>) {
    if engine.volumes() != options.sound_volumes {
        engine.update_volumes(options.sound_volumes);
    }
}

fn update_audio_listener(
    camera_pos: Option<Res<CameraWorldPosition>>,
    cameras: Query<&GlobalTransform, With<Camera>>,
    local_player: Query<&PhysicsTransform, With<Player>>,
    mut engine: ResMut<AudioEngine>,
) {
    let position = camera_pos
        .as_deref()
        .map(|pos| pos.0)
        .or_else(|| local_player.single().ok().map(|t| t.translation))
        .unwrap_or(DVec3::ZERO);
    let (forward, up) = if let Ok(cam) = cameras.single() {
        (cam.forward().as_vec3(), cam.up().as_vec3())
    } else if let Ok(player) = local_player.single() {
        let dir = look_direction(player.rotation.yaw(), player.rotation.pitch());
        (Vec3::new(dir.x, dir.y, dir.z), Vec3::Y)
    } else {
        (Vec3::NEG_Z, Vec3::Y)
    };
    engine.update_listener(position, forward, up);
}

fn tick_reactive_audio(
    mut reactive: ResMut<ReactiveAudioState>,
    mut engine: ResMut<AudioEngine>,
    mut swings: MessageReader<SwingTrigger>,
    local_player: Query<&LocalMotion, With<Player>>,
    blocks: Option<Res<Blocks>>,
    registries: Option<Res<CurrentRegistries>>,
    columns: Option<Res<ColumnStore>>,
    camera_pos: Option<Res<CameraWorldPosition>>,
    camera_medium: Option<Res<ActiveCameraMedium>>,
    weather: Option<Res<WeatherLevel>>,
    roofs: Option<Res<Roofs>>,
    climates: Option<Res<BiomeClimateTable>>,
) {
    reactive.flush_thunder_fallbacks(&mut engine);

    for _ in swings.read() {
        let seed = engine.next_seed();
        engine.play_sound(PlaySoundRequest {
            event: EVENT_PLAYER_SWING.to_owned(),
            category: SoundCategory::Players,
            position: None,
            volume: 0.6,
            pitch: 1.0,
            fixed_range: None,
            seed,
        });
    }

    let mut eyes_in_water = false;
    let mut fallback_pos = DVec3::ZERO;
    if let Ok(motion) = local_player.single() {
        let state = motion.0;
        eyes_in_water = state.body.eyes_in_water;
        fallback_pos = state.body.position;
        let snapshot = PlayerAudioSnapshot {
            position: state.body.position,
            velocity: state.body.velocity,
            on_ground: state.body.flags.on_ground,
            in_water: state.body.in_water,
            crouching: state.crouching,
            support: state.body.support,
        };
        step_player_reactive_audio(
            &mut reactive,
            &snapshot,
            blocks.as_deref().map(|b| b.0.as_ref()),
            registries.as_deref(),
            columns.as_deref(),
            &mut engine,
        );
    }

    let medium = camera_medium.as_deref().map_or_else(
        || {
            if eyes_in_water {
                CameraMedium::Water
            } else {
                CameraMedium::Air
            }
        },
        |m| m.0,
    );
    let listener_pos = camera_pos.as_deref().map_or(fallback_pos, |pos| pos.0);
    let sky_light = roofs.as_deref().is_none_or(Roofs::sky_light);
    let cell = BlockPos::new(
        listener_pos.x.floor() as i32,
        listener_pos.y.floor() as i32,
        listener_pos.z.floor() as i32,
    );
    let rain_allowed = if !sky_light {
        false
    } else if let Some(climates) = climates.as_deref() {
        let biome_id = columns
            .as_deref()
            .and_then(|columns| columns.biome_at(cell).ok())
            .or_else(|| {
                roofs
                    .as_deref()
                    .and_then(|roofs| roofs.surface_at(cell.x, cell.z))
                    .and_then(|surface| surface.biome_id)
            });
        climates.precipitation_at(biome_id, cell.y, sky_light) == PrecipitationKind::Rain
    } else {
        true
    };
    let rain_level = if rain_allowed {
        weather.as_deref().map_or(0.0, |level| level.rain)
    } else {
        0.0
    };
    let sheltered = roofs
        .as_deref()
        .is_some_and(|roofs| roofs.is_sheltered(listener_pos));
    step_ambient_audio(&mut reactive, medium, rain_level, sheltered, &mut engine);
}

fn poll_audio_engine(mut engine: ResMut<AudioEngine>) {
    engine.poll();
}
