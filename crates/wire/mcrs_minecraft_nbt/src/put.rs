use mcrs_minecraft_wire::Sink;

use crate::{MAX_DEPTH, WriteError};

const BLOCK: usize = 64;

pub(crate) trait Output {
    fn reserve_bytes(&mut self, additional: usize);
    fn put_bytes(&mut self, bytes: &[u8]);
}

impl Output for Vec<u8> {
    #[inline(always)]
    fn reserve_bytes(&mut self, additional: usize) {
        self.reserve(additional);
    }

    #[inline(always)]
    fn put_bytes(&mut self, bytes: &[u8]) {
        self.extend_from_slice(bytes);
    }
}

pub(crate) struct SinkOutput<'a, S>(pub(crate) &'a mut S);

impl<S: Sink> Output for SinkOutput<'_, S> {
    #[inline]
    fn reserve_bytes(&mut self, _additional: usize) {}

    #[inline]
    fn put_bytes(&mut self, bytes: &[u8]) {
        self.0.put(bytes);
    }
}

pub(crate) fn copy(to: &mut [u8], from: &[u8]) {
    for (slot, &byte) in to.iter_mut().zip(from) {
        *slot = byte;
    }
}

#[cold]
#[inline(never)]
pub(crate) fn too_long(text: &str) -> WriteError {
    WriteError::TooLong {
        len: u32::try_from(modified_length(text)).unwrap_or(u32::MAX),
        max: u16::MAX.into(),
    }
}

fn modified_length(text: &str) -> usize {
    text.bytes()
        .map(|byte| match byte {
            0 => 2,
            0xF0.. => 3,
            _ => 1,
        })
        .sum()
}

#[inline(always)]
pub(crate) fn is_plain(text: &[u8]) -> bool {
    #[inline(always)]
    fn odd(word: u64) -> u64 {
        (word | word.wrapping_sub(0x0101_0101_0101_0101)) & 0x8080_8080_8080_8080
    }
    let (words, _) = text.as_chunks::<8>();
    let fast = if let Some(&last) = text.last_chunk::<8>() {
        words
            .iter()
            .fold(odd(u64::from_ne_bytes(last)), |seen, &word| {
                seen | odd(u64::from_ne_bytes(word))
            })
            == 0
    } else if let (Some(&first), Some(&last)) = (text.first_chunk::<4>(), text.last_chunk::<4>()) {
        odd(u64::from(u32::from_ne_bytes(last)) << 32 | u64::from(u32::from_ne_bytes(first))) == 0
    } else {
        false
    };
    fast || is_plain_by_bytes(text)
}

#[inline(never)]
fn is_plain_by_bytes(text: &[u8]) -> bool {
    !text
        .iter()
        .fold(false, |odd, &byte| odd | (byte.wrapping_sub(1) >= 0xEF))
}

#[inline(always)]
pub(crate) fn string_length(length: usize) -> Result<[u8; 2], WriteError> {
    match u16::try_from(length) {
        Ok(length) => Ok(length.to_be_bytes()),
        Err(_) => Err(WriteError::TooLong {
            len: u32::try_from(length).unwrap_or(u32::MAX),
            max: u16::MAX.into(),
        }),
    }
}

#[inline(always)]
pub(crate) fn put_string(out: &mut impl Output, text: &str) -> Result<(), WriteError> {
    if is_plain(text.as_bytes()) {
        let length = string_length(text.len())?;
        out.reserve_bytes(2 + text.len());
        out.put_bytes(&length);
        out.put_bytes(text.as_bytes());
        Ok(())
    } else {
        put_modified(out, text)
    }
}

#[cold]
fn put_modified(out: &mut impl Output, text: &str) -> Result<(), WriteError> {
    let modified = modified_length(text);
    let length = string_length(modified)?;
    out.reserve_bytes(2 + modified);
    out.put_bytes(&length);
    let mut rest = text;
    while let Some(at) = rest.bytes().position(|byte| byte == 0 || byte >= 0xF0) {
        let Some((plain, odd)) = rest.split_at_checked(at) else {
            break;
        };
        out.put_bytes(plain.as_bytes());
        let mut characters = odd.chars();
        match characters.next() {
            Some('\0') => out.put_bytes(&[0xC0, 0x80]),
            Some(character) => {
                let mut units = [0; 2];
                for &mut unit in character.encode_utf16(&mut units) {
                    out.put_bytes(&[
                        0xE0 | (unit >> 12) as u8,
                        0x80 | ((unit >> 6) & 0x3F) as u8,
                        0x80 | (unit & 0x3F) as u8,
                    ]);
                }
            }
            None => {}
        }
        rest = characters.as_str();
    }
    out.put_bytes(rest.as_bytes());
    Ok(())
}

#[inline(always)]
pub(crate) fn put_array<const N: usize, T: Copy>(
    out: &mut impl Output,
    values: &[T],
    bytes: impl Fn(T) -> [u8; N],
) {
    out.reserve_bytes(4 + values.len() * N);
    out.put_bytes(&(values.len() as u32).to_be_bytes());
    let mut block = [[0; N]; BLOCK];
    for chunk in values.chunks(BLOCK) {
        for (to, &from) in block.iter_mut().zip(chunk) {
            *to = bytes(from);
        }
        out.put_bytes(block.get(..chunk.len()).unwrap_or_default().as_flattened());
    }
}

#[inline]
pub(crate) fn check_level(level: u32) -> Result<(), WriteError> {
    if level > MAX_DEPTH {
        Err(WriteError::TooDeep)
    } else {
        Ok(())
    }
}

#[inline]
pub(crate) fn positive_zero_f32(value: f32) -> f32 {
    if value == 0.0 { 0.0 } else { value }
}

#[inline]
pub(crate) fn positive_zero_f64(value: f64) -> f64 {
    if value == 0.0 { 0.0 } else { value }
}

pub(crate) fn check_length(
    out: &mut Vec<u8>,
    start: usize,
    result: Result<(), WriteError>,
) -> Result<(), WriteError> {
    let result = result.and_then(|()| {
        if out.len() - start > i32::MAX as usize {
            Err(WriteError::TooLarge)
        } else {
            Ok(())
        }
    });
    if result.is_err() {
        out.truncate(start);
    }
    result
}
