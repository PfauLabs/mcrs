use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, Populated, Query, Res};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_player_state::PlayerFileState;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_key::{EntityUuid, KeyedStream};
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetExperience;

use crate::experience_math::add_points;
use crate::orb::{ExperienceAward, ExperienceDirty};

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SentExperience {
    progress_bits: u32,
    level: i32,
    total: i32,
    dimension: Entity,
    was_dying: bool,
}

pub(crate) fn apply_experience_awards(
    mut awards: MessageReader<ExperienceAward>,
    mut players: Query<(&mut PlayerFileState, &mut ExperienceDirty), With<Player>>,
) {
    for award in awards.read() {
        let Ok((mut file_state, mut dirty)) = players.get_mut(award.player) else {
            continue;
        };
        add_points(&mut file_state, award.points);
        dirty.set_if_neq(ExperienceDirty(true));
    }
}

pub(crate) fn mark_respawn_dirty(
    removed: On<Remove<Dying>>,
    mut players: Query<&mut ExperienceDirty, With<Player>>,
) {
    if let Ok(mut dirty) = players.get_mut(removed.entity) {
        dirty.set_if_neq(ExperienceDirty(true));
    }
}

pub(crate) fn init_xp_seed(
    mut players: Populated<(&EntityUuid, &mut PlayerFileState), With<Player>>,
    clock: Option<Res<BirthClock>>,
) {
    let tick = clock.map_or(0, |clock| clock.0);
    for (uuid, mut file_state) in &mut players {
        if file_state.xp_seed == 0 {
            let stream = KeyedStream::new(uuid, tick);
            let raw = (stream.unit(0) * f64::from(u32::MAX)) as u32 as i32;
            file_state.xp_seed = if raw == 0 { 1 } else { raw };
        }
    }
}

pub(crate) fn send_experience(
    mut players: Populated<
        (
            Entity,
            &Owner,
            &InDimension,
            &PlayerFileState,
            &mut ExperienceDirty,
            Option<&Dying>,
            Option<&mut SentExperience>,
        ),
        With<Player>,
    >,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut commands: Commands,
) {
    for (entity, &Owner(session), dimension, file_state, mut dirty, dying, sent) in &mut players {
        let is_dying = dying.is_some();
        let current = SentExperience {
            progress_bits: file_state.xp_progress.to_bits(),
            level: file_state.xp_level,
            total: file_state.xp_total,
            dimension: dimension.0,
            was_dying: is_dying,
        };
        let respawned = sent
            .as_deref()
            .is_some_and(|prev| prev.was_dying && !is_dying);
        let should_send = dirty.0
            || respawned
            || sent.as_deref().is_none_or(|prev| {
                prev.progress_bits != current.progress_bits
                    || prev.level != current.level
                    || prev.total != current.total
                    || prev.dimension != current.dimension
            });
        match sent {
            Some(mut sent) => {
                if *sent != current {
                    *sent = current;
                }
            }
            None => {
                commands.entity(entity).insert(current);
            }
        }
        if dirty.0 {
            dirty.set_if_neq(ExperienceDirty(false));
        }
        if should_send {
            packets.write(to(
                session,
                PacketPayload::SetExperience(ClientboundSetExperience {
                    experience_progress: file_state.xp_progress,
                    experience_level: VarInt(file_state.xp_level),
                    total_experience: VarInt(file_state.xp_total),
                }),
            ));
        }
    }
}
