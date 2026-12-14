use alloc::string::String;
use alloc::vec::Vec;

use sha1::{Digest, Sha1};

use crate::RsaLoginError;

pub fn server_hash(
    server_id: &str,
    secret: &[u8],
    public_key_der: &[u8],
) -> Result<String, RsaLoginError> {
    let identifier: Vec<u8> = server_id
        .chars()
        .map(|character| u8::try_from(character).map_err(|_| RsaLoginError::ServerIdNotLatin1))
        .collect::<Result<_, _>>()?;
    let mut hasher = Sha1::new();
    hasher.update(&identifier);
    hasher.update(secret);
    hasher.update(public_key_der);
    let mut magnitude: [u8; 20] = hasher.finalize().into();
    let negative = magnitude.first().is_some_and(|byte| byte & 0x80 != 0);
    if negative {
        negate(&mut magnitude);
    }
    let mut text = String::with_capacity(41);
    if negative {
        text.push('-');
    }
    let digits: String = magnitude
        .iter()
        .flat_map(|&byte| hex_pair(byte))
        .map(char::from)
        .skip_while(|digit| *digit == '0')
        .collect();
    text.push_str(if digits.is_empty() { "0" } else { &digits });
    Ok(text)
}

fn negate(magnitude: &mut [u8; 20]) {
    let mut carry = true;
    for byte in magnitude.iter_mut().rev() {
        let inverted = !*byte;
        let (sum, overflow) = inverted.overflowing_add(u8::from(carry));
        *byte = sum;
        carry = overflow;
    }
}

const fn hex_pair(byte: u8) -> [u8; 2] {
    [hex_digit(byte >> 4), hex_digit(byte)]
}

const fn hex_digit(nibble: u8) -> u8 {
    let nibble = nibble & 0xF;
    if nibble < 10 {
        b'0' + nibble
    } else {
        b'a' + nibble - 10
    }
}
