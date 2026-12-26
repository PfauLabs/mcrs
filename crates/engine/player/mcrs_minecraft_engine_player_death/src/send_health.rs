use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::{Changed, Or, With};
use bevy_ecs::system::{Commands, Populated};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload};
use mcrs_minecraft_engine_damage::Health;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_player_state::PlayerFileState;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetHealth;

#[derive(Component, Clone, Copy, Debug, PartialEq)]
#[component(storage = "SparseSet")]
pub(crate) struct SentHealth {
    health: f32,
    food: i32,
    saturation: Saturation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Saturation {
    Empty,
    Positive,
}

pub(crate) fn send_health(
    mut players: Populated<
        (
            Entity,
            &Health,
            &PlayerFileState,
            &Owner,
            Option<&mut SentHealth>,
        ),
        (
            With<Player>,
            Or<(Changed<Health>, Changed<PlayerFileState>)>,
        ),
    >,
    mut writer: MessageWriter<OutboundPlayerPacket>,
    mut commands: Commands,
) {
    for (player, health, file_state, &Owner(session), sent) in &mut players {
        let current = SentHealth {
            health: health.state().health,
            food: file_state.food_level,
            saturation: if file_state.food_saturation_level == 0.0 {
                Saturation::Empty
            } else {
                Saturation::Positive
            },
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
            PacketPayload::SetHealth(ClientboundSetHealth {
                health: health.state().health,
                food: VarInt(file_state.food_level),
                saturation: file_state.food_saturation_level,
            }),
        ));
    }
}
