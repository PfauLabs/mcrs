use mcrs_minecraft_wire::{utf16_byte_offset, utf16_len, utf16_position};

const TEXT: &str = "a\u{e9}\u{1f600}b";

#[test]
fn a_length_counts_utf16_units() {
    for (text, len) in [
        ("", 0),
        ("a", 1),
        ("\u{e9}", 1),
        ("\u{1f600}", 2),
        (TEXT, 5),
    ] {
        assert_eq!(utf16_len(text), len, "{text}");
    }
}

#[test]
fn a_byte_offset_maps_to_the_position_of_its_character() {
    let positions = [
        (0, 0),
        (1, 1),
        (2, 1),
        (3, 2),
        (4, 2),
        (6, 2),
        (7, 4),
        (8, 5),
        (99, 5),
    ];
    for (offset, position) in positions {
        assert_eq!(utf16_position(TEXT, offset), position, "{offset}");
    }
}

#[test]
fn a_position_maps_to_a_character_boundary() {
    let offsets = [(0, 0), (1, 1), (2, 3), (3, 7), (4, 7), (5, 8), (99, 8)];
    for (position, offset) in offsets {
        assert_eq!(utf16_byte_offset(TEXT, position), offset, "{position}");
    }
}
