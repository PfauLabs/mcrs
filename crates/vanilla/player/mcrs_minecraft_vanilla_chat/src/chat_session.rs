use bevy_ecs::component::Component;
use mcrs_minecraft_engine_shared::PersistedForm;
use mcrs_minecraft_profile_key::ProfilePublicKey;
use mcrs_minecraft_protocol::uuid::Uuid;
use serde::{Deserialize, Serialize};

#[derive(Component, Clone, Debug)]
pub(crate) struct ChatSession {
    pub(crate) session_id: Uuid,
    pub(crate) expires_at: i64,
    pub(crate) public_key: ProfilePublicKey,
    pub(crate) key_signature: Box<[u8]>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct SavedChatSession {
    session_id: Uuid,
    expires_at: i64,
    public_key: Vec<u8>,
    key_signature: Vec<u8>,
}

impl PersistedForm<ChatSession> for SavedChatSession {
    fn from_value(session: &ChatSession) -> Self {
        Self {
            session_id: session.session_id,
            expires_at: session.expires_at,
            public_key: session.public_key.der().to_vec(),
            key_signature: session.key_signature.to_vec(),
        }
    }

    fn into_value(self) -> Result<ChatSession, String> {
        let public_key = ProfilePublicKey::try_from(self.public_key.as_slice())
            .map_err(|error| error.to_string())?;
        Ok(ChatSession {
            session_id: self.session_id,
            expires_at: self.expires_at,
            public_key,
            key_signature: self.key_signature.into(),
        })
    }
}
