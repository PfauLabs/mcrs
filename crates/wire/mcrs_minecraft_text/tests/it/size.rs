use std::mem::size_of;

use mcrs_minecraft_text::{Text, TextNode};

#[test]
fn text_handle_is_one_pointer() {
    let rows = [
        ("Text", size_of::<Text>(), 8),
        ("Option<Text>", size_of::<Option<Text>>(), 8),
        ("TextNode", size_of::<TextNode>(), 376),
    ];
    for (name, actual, expected) in rows {
        assert_eq!(actual, expected, "size of {name}");
    }
}
