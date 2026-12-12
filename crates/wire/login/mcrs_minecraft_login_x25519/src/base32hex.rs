use alloc::string::String;

const GROUP_BYTES: usize = 5;
const GROUP_CHARACTERS: u32 = 8;

pub(crate) fn encode_upper(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len().div_ceil(GROUP_BYTES) * 8);
    for group in bytes.chunks(GROUP_BYTES) {
        let bits = group
            .iter()
            .fold(0_u64, |bits, byte| bits << 8 | u64::from(*byte));
        let padding = (GROUP_BYTES - group.len()) * 8;
        let bits = bits << padding;
        let used = (group.len() * 8).div_ceil(5) as u32;
        for position in 0..used {
            let shift = 5 * (GROUP_CHARACTERS - 1 - position);
            let digit = ((bits >> shift) & 31) as u32;
            text.extend(char::from_digit(digit, 32).map(|digit| digit.to_ascii_uppercase()));
        }
    }
    text
}
