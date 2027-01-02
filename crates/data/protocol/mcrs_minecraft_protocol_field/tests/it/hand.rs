use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_wire::Decode;

#[test]
fn there_is_no_third_hand() {
    assert!(Hand::decode(&mut &[2][..]).is_err());
}
