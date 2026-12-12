use std::mem::size_of;

use mcrs_minecraft_text::Text;

#[test]
fn text_handle_is_one_pointer() {
    assert_eq!(size_of::<Text>(), size_of::<usize>());
}
