use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_bus::{DisconnectCause, OutboundPlayerPacket, disconnect};
use mcrs_minecraft_engine_packet_events::{Malformed, Received};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_shared::{GameProfile, PersistedForm};
use mcrs_minecraft_profile_key::{ProfilePublicKey, ServicesKeys};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatSessionUpdate;
use mcrs_minecraft_text::Text;
use serde::{Deserialize, Serialize};

#[derive(Component, Clone, Debug)]
pub(crate) enum ChatSession {
    Held(HeldSession),
    Refused,
}

#[derive(Clone, Debug)]
pub(crate) struct HeldSession {
    pub(crate) session_id: Uuid,
    pub(crate) expires_at: i64,
    pub(crate) public_key: ProfilePublicKey,
    pub(crate) key_signature: Box<[u8]>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct SavedChatSession {
    #[serde(skip_serializing_if = "Option::is_none")]
    held: Option<SavedHeldSession>,
}

#[derive(Serialize, Deserialize)]
struct SavedHeldSession {
    session_id: Uuid,
    expires_at: i64,
    public_key: Vec<u8>,
    key_signature: Vec<u8>,
}

impl PersistedForm<ChatSession> for SavedChatSession {
    fn from_value(session: &ChatSession) -> Self {
        let held = match session {
            ChatSession::Held(held) => Some(SavedHeldSession {
                session_id: held.session_id,
                expires_at: held.expires_at,
                public_key: held.public_key.der().to_vec(),
                key_signature: held.key_signature.to_vec(),
            }),
            ChatSession::Refused => None,
        };
        Self { held }
    }

    fn into_value(self) -> Result<ChatSession, String> {
        let Some(saved) = self.held else {
            return Ok(ChatSession::Refused);
        };
        let public_key = ProfilePublicKey::try_from(saved.public_key.as_slice())
            .map_err(|error| error.to_string())?;
        Ok(ChatSession::Held(HeldSession {
            session_id: saved.session_id,
            expires_at: saved.expires_at,
            public_key,
            key_signature: saved.key_signature.into(),
        }))
    }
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
    let held = match held {
        Some(ChatSession::Refused) => return,
        Some(ChatSession::Held(held)) => Some(held),
        None => None,
    };
    let update = &packet.0;
    let mut refuse = |cause: DisconnectCause, reason: Text| {
        packet_writer.write(disconnect(owner.0, cause, reason));
        commands
            .entity(event.entity)
            .try_insert(ChatSession::Refused);
    };
    let public_key = match ProfilePublicKey::try_from(update.public_key.0) {
        Ok(public_key) => public_key,
        Err(error) => {
            let reason = Malformed {
                cause: error.to_string(),
                log: None,
            }
            .reason();
            refuse(DisconnectCause::MalformedPacket, reason);
            return;
        }
    };
    if let Some(held) = held {
        if held.expires_at == update.expires_at
            && held.public_key == public_key
            && *held.key_signature == *update.key_signature.0
        {
            return;
        }
        if update.expires_at < held.expires_at {
            refuse(
                DisconnectCause::ChatValidation,
                Text::translate("multiplayer.disconnect.expired_public_key", Vec::new()),
            );
            return;
        }
    }
    let Some(services) = services.filter(|services| !services.is_empty()) else {
        return;
    };
    if !services.verify(
        profile.id.into_bytes(),
        update.expires_at,
        &public_key,
        update.key_signature.0,
    ) {
        refuse(
            DisconnectCause::ChatValidation,
            Text::translate(
                "multiplayer.disconnect.invalid_public_key_signature",
                Vec::new(),
            ),
        );
        return;
    }
    commands
        .entity(event.entity)
        .try_insert(ChatSession::Held(HeldSession {
            session_id: update.session_id,
            expires_at: update.expires_at,
            public_key,
            key_signature: update.key_signature.0.into(),
        }));
}
