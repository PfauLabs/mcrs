use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::common_conditions::on_message;
use glam::DVec3;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_damage::HitOutcome;
use mcrs_minecraft_engine_block_update::{BlockBroken, BlockPlaced};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_damage::{Damaged, Died};
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_entity_motion_state::MotionState;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_entity_data_key::{damage_type_keys::PLAYER_ATTACK, registry_keys::DAMAGE_TYPE};
use mcrs_minecraft_protocol_clientbound::sound::SoundSource;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_vanilla_weather::{LightningSpawned, WeatherTickSet};
use mcrs_voxel::BlockPos;
use rustc_hash::FxHashSet;

use crate::encode::{
    BlockSoundKind, EVENT_ATTACK_STRONG, EVENT_ATTACK_WEAK, EVENT_GENERIC_DEATH,
    EVENT_GENERIC_HURT, EVENT_LIGHTNING_IMPACT, EVENT_LIGHTNING_THUNDER, EVENT_PLAYER_DEATH,
    EVENT_PLAYER_HURT, LIGHTNING_IMPACT_VOLUME, LIGHTNING_THUNDER_VOLUME, block_sound,
    encode_sound, hearing_range, mob_death_sound, mob_hurt_sound, sound_holder_for,
};

#[derive(Clone, Copy, Debug, Default)]
pub struct VanillaSoundPlugin;

impl Plugin for VanillaSoundPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(DimensionSoundPlugin);
    }
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SoundEmitSet;

#[derive(Clone, Copy, Debug, Default)]
pub struct DimensionSoundPlugin;

impl Plugin for DimensionSoundPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<LightningSpawned>()
            .add_message::<Damaged>()
            .add_message::<Died>()
            .add_message::<BlockPlaced>()
            .add_message::<BlockBroken>()
            .add_systems(
                FixedUpdate,
                (
                    emit_thunder_sounds.run_if(on_message::<LightningSpawned>),
                    emit_damage_and_death_sounds
                        .run_if(on_message::<Damaged>.or_eager(on_message::<Died>)),
                    emit_block_sounds
                        .run_if(on_message::<BlockPlaced>.or_eager(on_message::<BlockBroken>)),
                )
                    .chain()
                    .in_set(TickSet::Output)
                    .in_set(SoundEmitSet)
                    .after(WeatherTickSet),
            );
    }
}

fn broadcast_in_range(
    players: &Query<(&Owner, Option<&Transform>), With<Player>>,
    writer: &mut MessageWriter<OutboundPlayerPacket>,
    position: DVec3,
    volume: f32,
    encoded: &bytes::Bytes,
) {
    let range = hearing_range(volume);
    let range_sq = range * range;
    for (&Owner(session), transform) in players {
        let listener_pos = transform.map_or(DVec3::ZERO, |t| t.translation);
        if listener_pos.distance_squared(position) <= range_sq {
            writer.write(to(
                session,
                PacketPayload::Replication(vec![encoded.clone()]),
            ));
        }
    }
}

fn random_pitch(min: f32, max: f32) -> f32 {
    rand::random_range(min..=max)
}

fn random_seed() -> i64 {
    rand::random()
}

fn emit_thunder_sounds(
    mut strikes: MessageReader<LightningSpawned>,
    registries: Option<Res<CurrentRegistries>>,
    players: Query<(&Owner, Option<&Transform>), With<Player>>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    let regs = registries.as_deref();
    for strike in strikes.read() {
        if let Some(holder) = sound_holder_for(regs, EVENT_LIGHTNING_THUNDER)
            && let Some(encoded) = encode_sound(
                holder,
                SoundSource::Weather,
                strike.position,
                LIGHTNING_THUNDER_VOLUME,
                random_pitch(0.8, 1.0),
                random_seed(),
            )
        {
            broadcast_in_range(
                &players,
                &mut packets,
                strike.position,
                LIGHTNING_THUNDER_VOLUME,
                &encoded,
            );
        }
        if let Some(holder) = sound_holder_for(regs, EVENT_LIGHTNING_IMPACT)
            && let Some(encoded) = encode_sound(
                holder,
                SoundSource::Weather,
                strike.position,
                LIGHTNING_IMPACT_VOLUME,
                random_pitch(0.5, 0.7),
                random_seed(),
            )
        {
            broadcast_in_range(
                &players,
                &mut packets,
                strike.position,
                LIGHTNING_IMPACT_VOLUME,
                &encoded,
            );
        }
    }
}

fn emit_damage_and_death_sounds(
    mut damaged: MessageReader<Damaged>,
    mut died: MessageReader<Died>,
    registries: Option<Res<CurrentRegistries>>,
    entities: Query<(
        Option<&Transform>,
        Option<&MotionState>,
        Option<&Mob>,
        Has<Player>,
    )>,
    players: Query<(&Owner, Option<&Transform>), With<Player>>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    let regs = registries.as_deref();
    let player_attack_type = regs
        .and_then(|r| r.id_of(DAMAGE_TYPE.location(), PLAYER_ATTACK.location()))
        .map(u32::from);

    for hit in damaged.read() {
        if hit.report.outcome == HitOutcome::Rejected {
            continue;
        }
        let Ok((transform, motion, mob, is_player)) = entities.get(hit.target) else {
            continue;
        };
        let position = transform
            .map(|t| t.translation)
            .or_else(|| motion.map(|m| m.0.body.position))
            .unwrap_or(DVec3::ZERO);

        if player_attack_type == Some(hit.source.damage_type) {
            let attack_event = if hit.report.health >= 4.0 {
                EVENT_ATTACK_STRONG
            } else {
                EVENT_ATTACK_WEAK
            };
            if let Some(holder) = sound_holder_for(regs, attack_event)
                && let Some(encoded) = encode_sound(
                    holder,
                    SoundSource::Players,
                    position,
                    1.0,
                    1.0,
                    random_seed(),
                )
            {
                broadcast_in_range(&players, &mut packets, position, 1.0, &encoded);
            }
        }

        if hit.report.died {
            continue;
        }
        let (event_name, source) = if is_player {
            (EVENT_PLAYER_HURT, SoundSource::Players)
        } else if let Some(mob) = mob {
            (mob_hurt_sound(mob.kind.entity_type), SoundSource::Neutral)
        } else {
            (EVENT_GENERIC_HURT, SoundSource::Neutral)
        };
        if let Some(holder) = sound_holder_for(regs, event_name)
            && let Some(encoded) = encode_sound(
                holder,
                source,
                position,
                1.0,
                random_pitch(0.8, 1.2),
                random_seed(),
            )
        {
            broadcast_in_range(&players, &mut packets, position, 1.0, &encoded);
        }
    }

    for death in died.read() {
        let entity_info = entities.get(death.target).ok();
        let is_player = entity_info.is_some_and(|(_, _, _, is_player)| is_player);
        let mob_kind = entity_info.and_then(|(_, _, mob, _)| mob.map(|m| m.kind.entity_type));
        let (event_name, source) = if is_player {
            (EVENT_PLAYER_DEATH, SoundSource::Players)
        } else if let Some(kind) = mob_kind {
            (mob_death_sound(kind), SoundSource::Neutral)
        } else {
            (EVENT_GENERIC_DEATH, SoundSource::Neutral)
        };
        if let Some(holder) = sound_holder_for(regs, event_name)
            && let Some(encoded) = encode_sound(
                holder,
                source,
                death.position,
                1.0,
                random_pitch(0.8, 1.2),
                random_seed(),
            )
        {
            broadcast_in_range(&players, &mut packets, death.position, 1.0, &encoded);
        }
    }
}

fn emit_block_sounds(
    mut placed: MessageReader<BlockPlaced>,
    mut broken: MessageReader<BlockBroken>,
    blocks: Option<Res<Blocks>>,
    registries: Option<Res<CurrentRegistries>>,
    breakers: Query<&Owner, With<Player>>,
    players: Query<(&Owner, Option<&Transform>), With<Player>>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut broken_positions: Local<FxHashSet<BlockPos>>,
) {
    let Some(blocks) = blocks else {
        placed.clear();
        broken.clear();
        return;
    };
    let regs = registries.as_deref();
    broken_positions.clear();

    for event in broken.read() {
        broken_positions.insert(event.at);
        if let Some((other_pos, _)) = event.other {
            broken_positions.insert(other_pos);
        }
        let Ok(&Owner(session)) = breakers.get(event.breaker) else {
            continue;
        };
        if let Some((holder, volume, pitch)) =
            block_sound(&blocks, regs, event.state, BlockSoundKind::Break)
            && let Some(encoded) = encode_sound(
                holder,
                SoundSource::Blocks,
                event.at.as_dvec3() + DVec3::splat(0.5),
                volume,
                pitch,
                random_seed(),
            )
        {
            packets.write(to(session, PacketPayload::Replication(vec![encoded])));
        }
    }

    for event in placed.read() {
        if broken_positions.contains(&event.block_pos) {
            continue;
        }
        if blocks.state(event.new_state).fluid.is_some() {
            continue;
        }
        if let Some((holder, volume, pitch)) =
            block_sound(&blocks, regs, event.new_state, BlockSoundKind::Place)
            && let Some(encoded) = encode_sound(
                holder,
                SoundSource::Blocks,
                event.block_pos.as_dvec3() + DVec3::splat(0.5),
                volume,
                pitch,
                random_seed(),
            )
        {
            broadcast_in_range(
                &players,
                &mut packets,
                event.block_pos.as_dvec3() + DVec3::splat(0.5),
                volume,
                &encoded,
            );
        }
    }
}
