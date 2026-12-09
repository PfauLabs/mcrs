use core::fmt;

#[derive(Clone, PartialEq, Eq)]
pub struct StreamKey {
    pub key: [u8; 16],
    pub iv: [u8; 16],
}

impl StreamKey {
    pub const LEN: usize = 16;

    #[must_use]
    pub const fn new(key: [u8; 16], iv: [u8; 16]) -> Self {
        Self { key, iv }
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
