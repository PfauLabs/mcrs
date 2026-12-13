#![no_std]

mod stream_cipher;
mod stream_key;

pub use stream_cipher::{StreamDecryptor, StreamEncryptor};
pub use stream_key::StreamKey;
