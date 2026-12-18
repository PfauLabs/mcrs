use bevy::prelude::Resource;
use glam::DVec3;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_client_options::SoundCategory;
use mcrs_minecraft_fog::CameraMedium;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_volume::BlockVolume;
use mcrs_voxel::{BlockPos, BlockStateId};

use crate::block_sound::{BlockSoundKind, resolve_block_sound};
use crate::sink::{AmbientSlot, AudioEngine, PlaySoundRequest};

const WALK_STEP_SCALE: f64 = 0.6;
const WALK_STEP_THRESHOLD: f64 = 1.0;
const SWIM_STEP_THRESHOLD: f64 = 2.2;
const TELEPORT_DISTANCE_SQ: f64 = 16.0;
const HIGH_SPEED_SPLASH_THRESHOLD: f64 = 0.5;
const UNDERWATER_LOOP_GAIN: f32 = 0.65;
const RAIN_OPEN_GAIN: f32 = 0.5;
const RAIN_SHELTERED_GAIN: f32 = 0.25;
const RAIN_THRESHOLD: f32 = 0.01;
const THUNDER_FALLBACK_VOLUME: f32 = 10_000.0;

pub const EVENT_UNDERWATER_ENTER: &str = "minecraft:ambient.underwater.enter";
pub const EVENT_UNDERWATER_EXIT: &str = "minecraft:ambient.underwater.exit";
pub const EVENT_UNDERWATER_LOOP: &str = "minecraft:ambient.underwater.loop";
pub const EVENT_WEATHER_RAIN: &str = "minecraft:weather.rain";
pub const EVENT_WEATHER_RAIN_ABOVE: &str = "minecraft:weather.rain.above";
pub const EVENT_LIGHTNING_THUNDER: &str = "minecraft:entity.lightning_bolt.thunder";
pub const EVENT_LIGHTNING_IMPACT: &str = "minecraft:entity.lightning_bolt.impact";
pub const EVENT_PLAYER_SPLASH: &str = "minecraft:entity.player.splash";
pub const EVENT_PLAYER_SPLASH_HIGH_SPEED: &str = "minecraft:entity.player.splash.high_speed";
pub const EVENT_PLAYER_SWIM: &str = "minecraft:entity.player.swim";
pub const EVENT_PLAYER_SWING: &str = "minecraft:entity.player.attack.nodamage";

#[derive(Clone, Copy, Debug)]
pub struct PendingThunder {
    pub position: DVec3,
    pub remaining_frames: u8,
}

#[derive(Resource, Default, Debug)]
pub struct ReactiveAudioState {
    pub last_player_pos: Option<DVec3>,
    pub walk_distance: f64,
    pub next_step_distance: f64,
    pub swim_distance: f64,
    pub was_in_water: bool,
    pub was_underwater: bool,
    pub pending_thunder: Vec<PendingThunder>,
}

impl ReactiveAudioState {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn queue_thunder_fallback(&mut self, position: DVec3) {
        self.pending_thunder.push(PendingThunder {
            position,
            remaining_frames: 1,
        });
    }

    pub fn cancel_thunder_fallback(&mut self) {
        self.pending_thunder.clear();
    }

    pub fn flush_thunder_fallbacks(&mut self, engine: &mut AudioEngine) {
        let mut ready = Vec::new();
        self.pending_thunder.retain_mut(|entry| {
            if entry.remaining_frames == 0 {
                ready.push(entry.position);
                false
            } else {
                entry.remaining_frames = entry.remaining_frames.saturating_sub(1);
                true
            }
        });
        for position in ready {
            let thunder_seed = engine.next_seed();
            let impact_seed = engine.next_seed();
            engine.play_sound(PlaySoundRequest {
                event: EVENT_LIGHTNING_THUNDER.to_owned(),
                category: SoundCategory::Weather,
                position: Some(position),
                volume: THUNDER_FALLBACK_VOLUME,
                pitch: 0.9,
                fixed_range: None,
                seed: thunder_seed,
            });
            engine.play_sound(PlaySoundRequest {
                event: EVENT_LIGHTNING_IMPACT.to_owned(),
                category: SoundCategory::Weather,
                position: Some(position),
                volume: 2.0,
                pitch: 0.6,
                fixed_range: None,
                seed: impact_seed,
            });
        }
    }
}

pub struct PlayerAudioSnapshot {
    pub position: DVec3,
    pub velocity: DVec3,
    pub on_ground: bool,
    pub in_water: bool,
    pub crouching: bool,
    pub support: Option<BlockPos>,
}

pub fn step_player_reactive_audio<V: BlockVolume>(
    state: &mut ReactiveAudioState,
    snapshot: &PlayerAudioSnapshot,
    blocks: Option<&BlockDefinitions>,
    registries: Option<&CurrentRegistries>,
    volume: Option<&V>,
    engine: &mut AudioEngine,
) {
    if !state.was_in_water && snapshot.in_water {
        let impact_speed = (-snapshot.velocity.y).max(snapshot.velocity.length() * 0.5);
        let event = if impact_speed > HIGH_SPEED_SPLASH_THRESHOLD {
            EVENT_PLAYER_SPLASH_HIGH_SPEED
        } else {
            EVENT_PLAYER_SPLASH
        };
        let seed = engine.next_seed();
        engine.play_sound(PlaySoundRequest {
            event: event.to_owned(),
            category: SoundCategory::Players,
            position: Some(snapshot.position),
            volume: (impact_speed as f32 * 0.4).clamp(0.2, 1.0),
            pitch: pitch_jitter(seed, 1.0, 0.15),
            fixed_range: None,
            seed,
        });
    }
    state.was_in_water = snapshot.in_water;

    let Some(previous) = state.last_player_pos.replace(snapshot.position) else {
        state.next_step_distance = WALK_STEP_THRESHOLD;
        return;
    };
    let delta = snapshot.position - previous;
    if !delta.is_finite() || delta.length_squared() > TELEPORT_DISTANCE_SQ {
        return;
    }

    if snapshot.in_water {
        state.swim_distance += delta.length();
        if state.swim_distance >= SWIM_STEP_THRESHOLD {
            state.swim_distance %= SWIM_STEP_THRESHOLD;
            let seed = engine.next_seed();
            engine.play_sound(PlaySoundRequest {
                event: EVENT_PLAYER_SWIM.to_owned(),
                category: SoundCategory::Players,
                position: Some(snapshot.position),
                volume: 0.35,
                pitch: pitch_jitter(seed, 1.0, 0.15),
                fixed_range: None,
                seed,
            });
        }
        return;
    }

    if !snapshot.on_ground || snapshot.crouching {
        return;
    }

    let horizontal = (delta.x * delta.x + delta.z * delta.z).sqrt();
    state.walk_distance += horizontal * WALK_STEP_SCALE;
    if state.next_step_distance <= 0.0 {
        state.next_step_distance = WALK_STEP_THRESHOLD;
    }
    if state.walk_distance < state.next_step_distance {
        return;
    }
    state.next_step_distance = state.walk_distance + WALK_STEP_THRESHOLD;

    let Some(blocks) = blocks else {
        return;
    };
    let underfoot = snapshot.support.unwrap_or_else(|| {
        BlockPos::new(
            snapshot.position.x.floor() as i32,
            (snapshot.position.y - 0.2).floor() as i32,
            snapshot.position.z.floor() as i32,
        )
    });
    let underfoot_state = volume
        .and_then(|vol| vol.block(underfoot).ok())
        .unwrap_or(BlockStateId::AIR);
    let Some(step_sound) =
        resolve_block_sound(blocks, registries, underfoot_state, BlockSoundKind::Step)
    else {
        return;
    };
    let seed = engine.next_seed();
    engine.play_sound(PlaySoundRequest {
        event: step_sound.event,
        category: SoundCategory::Players,
        position: Some(snapshot.position),
        volume: step_sound.volume * 0.15,
        pitch: step_sound.pitch,
        fixed_range: None,
        seed,
    });
}

pub fn step_ambient_audio(
    state: &mut ReactiveAudioState,
    medium: CameraMedium,
    rain_level: f32,
    sheltered: bool,
    engine: &mut AudioEngine,
) {
    let underwater = medium == CameraMedium::Water;
    if underwater && !state.was_underwater {
        let seed = engine.next_seed();
        engine.play_sound(PlaySoundRequest {
            event: EVENT_UNDERWATER_ENTER.to_owned(),
            category: SoundCategory::Ambient,
            position: None,
            volume: 1.0,
            pitch: 1.0,
            fixed_range: None,
            seed,
        });
    } else if !underwater && state.was_underwater {
        let seed = engine.next_seed();
        engine.play_sound(PlaySoundRequest {
            event: EVENT_UNDERWATER_EXIT.to_owned(),
            category: SoundCategory::Ambient,
            position: None,
            volume: 1.0,
            pitch: 1.0,
            fixed_range: None,
            seed,
        });
    }
    state.was_underwater = underwater;

    if underwater {
        engine.set_ambient_loop(
            AmbientSlot::Underwater,
            Some(EVENT_UNDERWATER_LOOP),
            UNDERWATER_LOOP_GAIN,
        );
        engine.set_ambient_loop(AmbientSlot::Rain, None, 0.0);
        return;
    }

    engine.set_ambient_loop(AmbientSlot::Underwater, None, 0.0);
    if rain_level.is_finite() && rain_level > RAIN_THRESHOLD {
        let rain = rain_level.clamp(0.0, 1.0);
        let (event, gain) = if sheltered {
            (EVENT_WEATHER_RAIN_ABOVE, rain * RAIN_SHELTERED_GAIN)
        } else {
            (EVENT_WEATHER_RAIN, rain * RAIN_OPEN_GAIN)
        };
        engine.set_ambient_loop(AmbientSlot::Rain, Some(event), gain);
    } else {
        engine.set_ambient_loop(AmbientSlot::Rain, None, 0.0);
    }
}

#[must_use]
fn pitch_jitter(seed: i64, base: f32, spread: f32) -> f32 {
    let bits = (seed as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 40;
    let unit = (bits as f32) / ((1u32 << 24) as f32);
    base + (unit * 2.0 - 1.0) * spread
}
