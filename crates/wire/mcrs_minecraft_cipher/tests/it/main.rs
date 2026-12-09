#![cfg(test)]

use mcrs_minecraft_cipher::{StreamDecryptor, StreamEncryptor, StreamKey};

const KEY: [u8; 16] = [
    0xfd, 0x81, 0x16, 0x71, 0x5b, 0x0c, 0x0b, 0x73, 0x48, 0x04, 0xac, 0x5c, 0xcb, 0x8d, 0x67, 0xdf,
];
const IV: [u8; 16] = [
    0xdc, 0x41, 0x58, 0x5d, 0x1a, 0xe1, 0x6f, 0xa8, 0xc8, 0xe8, 0x32, 0xf5, 0xe1, 0x09, 0xa1, 0x50,
];
const CIPHERTEXT: [u8; 16] = [
    0xb7, 0xfd, 0x53, 0x74, 0xa0, 0x91, 0x0c, 0x92, 0xf0, 0xa3, 0x4a, 0xff, 0x49, 0x95, 0xca, 0x92,
];

fn plaintext() -> [u8; 16] {
    core::array::from_fn(|index| index as u8)
}

#[test]
fn encrypts_the_worked_example_in_pieces() {
    let mut bytes = plaintext();
    let mut encryptor = StreamEncryptor::new(&StreamKey::new(KEY, IV));
    let (head, tail) = bytes.split_at_mut(5);
    encryptor.encrypt(head);
    encryptor.encrypt(tail);
    assert_eq!(bytes, CIPHERTEXT);
}

#[test]
fn decrypts_the_worked_example() {
    let mut bytes = CIPHERTEXT;
    StreamDecryptor::new(&StreamKey::new(KEY, IV)).decrypt(&mut bytes);
    assert_eq!(bytes, plaintext());
}
