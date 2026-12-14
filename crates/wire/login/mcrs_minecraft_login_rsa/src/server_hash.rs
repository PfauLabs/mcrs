use alloc::string::String;
use alloc::vec::Vec;

use sha1::{Digest, Sha1};

use crate::RsaLoginError;

#[expect(clippy::disallowed_methods, reason = "the radix is the constant 16")]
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
        .flat_map(|byte| [byte >> 4, byte & 15])
        .filter_map(|digit| char::from_digit(u32::from(digit), 16))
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
