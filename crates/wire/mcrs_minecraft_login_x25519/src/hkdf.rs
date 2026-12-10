use core::array;

use hmac::digest::KeyInit;
use hmac::{Hmac, Mac};
use sha2::Sha256;

pub(crate) fn mac(key: &[u8; 32]) -> Hmac<Sha256> {
    let mut block = [0; 64];
    for (slot, byte) in block.iter_mut().zip(key) {
        *slot = *byte;
    }
    Hmac::<Sha256>::new(&block.into())
}

pub(crate) fn extract(salt: &[u8; 32], input_key_material: &[u8; 32]) -> [u8; 32] {
    let mut extract = mac(salt);
    extract.update(input_key_material);
    extract.finalize().into_bytes().into()
}

pub(crate) fn expand<const LEN: usize>(pseudo_random_key: &[u8; 32], info: &[&[u8]]) -> [u8; LEN] {
    const { assert!(LEN <= 32, "one HMAC block gives at most 32 bytes") };
    let mut expand = mac(pseudo_random_key);
    for part in info {
        expand.update(part);
    }
    expand.update(&[1]);
    let block: [u8; 32] = expand.finalize().into_bytes().into();
    array::from_fn(|index| block.get(index).copied().unwrap_or_default())
}
