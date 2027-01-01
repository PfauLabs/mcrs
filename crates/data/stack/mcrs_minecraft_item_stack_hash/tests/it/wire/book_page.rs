use mcrs_minecraft_item_stack_fixtures::IndexedNames;
use mcrs_minecraft_item_stack_wire::WireError;
use mcrs_minecraft_item_stack_wire::read_wire;
use mcrs_minecraft_nbt::Budget;

use super::stack::stone_with;
use mcrs_minecraft_fixtures::unhex;

fn book_with_page(units: usize) -> Vec<u8> {
    let mut book = unhex("01 74 00 01 61 00 01 08");
    book.extend(
        u16::try_from(units)
            .expect("a page fits a string tag")
            .to_be_bytes(),
    );
    book.extend(vec![b'a'; units]);
    book.extend(unhex("00 00"));
    stone_with("written_book_content", &book)
}

#[test]
fn a_wire_stack_with_a_page_above_the_bound_is_a_decode_error() {
    for (units, accepted) in [(32765, true), (32766, false)] {
        let bytes = book_with_page(units);
        let read = read_wire(&mut bytes.as_slice(), &IndexedNames, &mut Budget::default());
        assert_eq!(
            read.is_ok(),
            accepted,
            "{units}: {:?}",
            read.as_ref().map(|_| ()).map_err(WireError::clone)
        );
    }
}
