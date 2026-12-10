use mcrs_minecraft_cipher::StreamKey;

#[derive(Clone, Debug)]
pub struct StreamKeyPair {
    pub inbound: StreamKey,
    pub outbound: StreamKey,
}

impl StreamKeyPair {
    #[must_use]
    pub fn shared_secret(secret: [u8; 16]) -> Self {
        Self {
            inbound: StreamKey::shared_secret(secret),
            outbound: StreamKey::shared_secret(secret),
        }
    }
}
