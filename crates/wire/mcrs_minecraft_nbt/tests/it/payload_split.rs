use mcrs_minecraft_nbt::{COMPOUND_ID, END_ID, split_wire_payload};

#[test]
fn a_payload_split_advances_past_the_payload() {
    let input = [COMPOUND_ID, END_ID, 0xAB];
    let mut rest = &input[1..];
    assert_eq!(
        split_wire_payload(&mut rest, COMPOUND_ID, 0).ok(),
        Some(&[END_ID][..])
    );
    assert_eq!(rest, [0xAB]);
}
