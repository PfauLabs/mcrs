use aes::Aes128;
use cfb8::cipher::KeyIvInit;
use cfb8::{Decryptor, Encryptor};

use crate::StreamKey;

pub struct StreamEncryptor {
    state: Encryptor<Aes128>,
}

impl StreamEncryptor {
    #[must_use]
    pub fn new(stream_key: &StreamKey) -> Self {
        Self {
            state: Encryptor::new(&(*stream_key.key()).into(), &(*stream_key.iv()).into()),
        }
    }

    pub fn encrypt(&mut self, bytes: &mut [u8]) {
        self.state.encrypt(bytes);
    }
}

pub struct StreamDecryptor {
    state: Decryptor<Aes128>,
}

impl StreamDecryptor {
    #[must_use]
    pub fn new(stream_key: &StreamKey) -> Self {
        Self {
            state: Decryptor::new(&(*stream_key.key()).into(), &(*stream_key.iv()).into()),
        }
    }

    pub fn decrypt(&mut self, bytes: &mut [u8]) {
        self.state.decrypt(bytes);
    }
}
