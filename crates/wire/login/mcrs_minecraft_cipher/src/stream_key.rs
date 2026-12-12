use core::fmt;

#[derive(Clone)]
pub struct StreamKey {
    key: [u8; 16],
    iv: [u8; 16],
}

impl StreamKey {
    pub const LEN: usize = 16;

    #[must_use]
    pub const fn new(key: [u8; 16], iv: [u8; 16]) -> Self {
        Self { key, iv }
    }

    #[must_use]
    pub const fn key(&self) -> &[u8; 16] {
        &self.key
    }

    #[must_use]
    pub const fn iv(&self) -> &[u8; 16] {
        &self.iv
    }

    #[must_use]
    pub const fn shared_secret(secret: [u8; 16]) -> Self {
        Self {
            key: secret,
            iv: secret,
        }
    }
}

impl fmt::Debug for StreamKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("StreamKey").finish_non_exhaustive()
    }
}
