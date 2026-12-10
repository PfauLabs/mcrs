use mcrs_minecraft_cipher::StreamKey;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CipherKeys {
    pub inbound: StreamKey,
    pub outbound: StreamKey,
}

impl CipherKeys {
    #[must_use]
    pub fn shared_secret(secret: [u8; 16]) -> Self {
        Self {
            inbound: StreamKey::shared_secret(secret),
            outbound: StreamKey::shared_secret(secret),
        }
    }
}
