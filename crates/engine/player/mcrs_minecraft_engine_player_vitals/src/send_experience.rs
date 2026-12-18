use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::{Changed, With};
use bevy_ecs::system::{Commands, Populated};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_player_state::PlayerFileState;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetExperience;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SentExperience {
    progress_bits: u32,
    level: i32,
    total: i32,
}

pub(crate) fn send_experience(
    mut players: Populated<
        (
            Entity,
            &PlayerFileState,
            &Owner,
            Option<&mut SentExperience>,
        ),
        (With<Player>, Changed<PlayerFileState>),
    >,
    mut writer: MessageWriter<OutboundPlayerPacket>,
    mut commands: Commands,
) {
    for (player, file_state, &Owner(session), sent) in &mut players {
        let progress = if file_state.xp_progress.is_finite() {
            file_state.xp_progress.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let current = SentExperience {
            progress_bits: progress.to_bits(),
            level: file_state.xp_level,
            total: file_state.xp_total,
        };
        match sent {
            Some(mut sent) => {
                if !sent.set_if_neq(current) {
                    continue;
                }
            }
            None => {
                commands.entity(player).insert(current);
            }
        }
        writer.write(mcrs_minecraft_engine_bus::to(
            session,
            PacketPayload::SetExperience(ClientboundSetExperience {
                experience_progress: progress,
                experience_level: VarInt(file_state.xp_level),
                total_experience: VarInt(file_state.xp_total),
            }),
        ));
    }
}
