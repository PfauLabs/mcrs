pub fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

pub fn utf16_position(text: &str, offset: usize) -> usize {
    text.get(..text.floor_char_boundary(offset))
        .map_or(0, utf16_len)
}

pub fn utf16_byte_offset(text: &str, position: usize) -> usize {
    let mut units = 0;
    for (offset, c) in text.char_indices() {
        if units >= position {
            return offset;
        }
        units += c.len_utf16();
    }
    text.len()
}
