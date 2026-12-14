#[inline]
#[must_use]
pub const fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[must_use]
pub fn parse_hex_u32(text: &str) -> Option<u32> {
    if text.is_empty() {
        return None;
    }
    text.bytes().try_fold(0u32, |value, byte| {
        value
            .checked_mul(16)?
            .checked_add(u32::from(hex_value(byte)?))
    })
}

#[inline]
#[must_use]
pub const fn hex_pair(byte: u8) -> [u8; 2] {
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

#[inline]
#[must_use]
pub const fn base32hex_digit(value: u8) -> u8 {
    let value = value & 0x1F;
    if value < 10 {
        b'0' + value
    } else {
        b'A' + value - 10
    }
}
