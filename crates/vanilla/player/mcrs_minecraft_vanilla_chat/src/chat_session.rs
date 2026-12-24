use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_bus::{DisconnectCause, OutboundPlayerPacket, disconnect};
use mcrs_minecraft_engine_packet_events::{Malformed, Received};
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_nbt_serde::nbt_byte_array;
use mcrs_minecraft_profile_key::{ProfilePublicKey, ServicesKeys};
use mcrs_minecraft_protocol::Packet;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatSessionUpdate;
use mcrs_minecraft_protocol_serverbound::table::game_serverbound;
use mcrs_minecraft_text::Text;
use serde::{Deserialize, Serialize};

#[derive(Component, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ChatSession {
    expires_at: i64,
    #[serde(serialize_with = "nbt_byte_array")]
    public_key: Vec<u8>,
    #[serde(serialize_with = "nbt_byte_array")]
    key_signature: Vec<u8>,
}

fn refused(session: PlayerSession, key: &'static str) -> OutboundPlayerPacket {
    disconnect(
        session,
        DisconnectCause::ChatValidation,
        Text::translate(key, Vec::new()),
    )
}

pub(crate) fn handle_chat_session_update(
    event: On<Received<ServerboundChatSessionUpdate<'static>>>,
    players: Query<(&GameProfile, &Owner, Option<&ChatSession>)>,
    services: Option<Res<ServicesKeys>>,
    mut packet_writer: MessageWriter<OutboundPlayerPacket>,
    mut commands: Commands,
) {
    let (Some(packet), Ok((profile, owner, held))) = (event.packet(), players.get(event.entity))
    else {
        return;
    };
    let update = &packet.0;
    let public_key = match ProfilePublicKey::try_from(update.public_key.0) {
        Ok(public_key) => public_key,
        Err(error) => {
            tracing::warn!(player = %profile.username, %error, "chat session refused");
            let reason =
                Malformed::undecodable(&game_serverbound::TABLE, ServerboundChatSessionUpdate::ID)
                    .reason();
            packet_writer.write(disconnect(
                owner.0,
                DisconnectCause::MalformedPacket,
                reason,
            ));
            return;
        }
    };
    let session = ChatSession {
        expires_at: update.expires_at,
        public_key: public_key.der().to_vec(),
        key_signature: update.key_signature.0.to_vec(),
    };
    if held == Some(&session) {
        return;
    }
    if held.is_some_and(|held| session.expires_at < held.expires_at) {
        packet_writer.write(refused(
            owner.0,
            "multiplayer.disconnect.expired_public_key",
        ));
        return;
    }
    let Some(services) = services else {
        tracing::debug!(
            player = %profile.username,
            "chat session ignored: the server has no services keys yet"
        );
        return;
    };
    if !services.verify(
        profile.id.into_bytes(),
        session.expires_at,
        &public_key,
        &session.key_signature,
    ) {
        packet_writer.write(refused(
            owner.0,
            "multiplayer.disconnect.invalid_public_key_signature",
        ));
        return;
    }
    commands.entity(event.entity).try_insert(session);
}
