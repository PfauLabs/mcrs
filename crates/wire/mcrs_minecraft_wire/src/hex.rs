pub enum Hex {}

impl Hex {
    #[inline]
    #[must_use]
    pub const fn digit(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }

    #[must_use]
    pub fn parse_u32(text: &str) -> Option<u32> {
        if text.is_empty() {
            return None;
        }
        text.bytes().try_fold(0u32, |value, byte| {
            value
                .checked_mul(16)?
                .checked_add(u32::from(Self::digit(byte)?))
        })
    }
}
