use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol_field::Hand;

#[test]
fn there_is_no_third_hand() {
    assert!(Hand::decode(&mut &[2][..]).is_err());
}
