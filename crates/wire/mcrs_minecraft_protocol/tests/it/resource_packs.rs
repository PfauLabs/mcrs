use mcrs_minecraft_protocol::common::{ResourcePackPop, ResourcePackPush};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{Bounded, Decode, Encode};
use mcrs_minecraft_text::Text;

use crate::encoded;

fn check<P: for<'a> Decode<'a> + Encode + PartialEq + std::fmt::Debug>(packet: &P, bytes: &[u8]) {
    assert_eq!(encoded(packet), bytes);
    let mut rest = bytes;
    assert_eq!(&P::decode(&mut rest).unwrap(), packet);
    assert!(rest.is_empty());
}

#[test]
fn rpo_wire_002_a_push_holds_the_pack_the_flag_and_the_prompt() {
    let id = Uuid::from_bytes([7; 16]);
    let push = ResourcePackPush {
        id,
        url: "u".to_owned(),
        hash: Bounded("ab".to_owned()),
        required: true,
        prompt: Some(Text::text("t")),
    };
    let fields = [&[7; 16][..], b"\x01u", b"\x02ab"].concat();
    check(
        &push,
        &[&fields[..], b"\x01\x01", b"\x08\x00\x01t"].concat(),
    );
    check(
        &ResourcePackPush {
            required: false,
            prompt: None,
            ..push.clone()
        },
        &[&fields[..], b"\x00\x00"].concat(),
    );

    let long_hash = ResourcePackPush {
        hash: Bounded("0".repeat(41)),
        ..push
    };
    assert!(long_hash.encode(Vec::new()).is_err());
}

#[test]
fn rpo_wire_003_a_pop_holds_an_optional_pack_id() {
    check(&ResourcePackPop { id: None }, &[0]);
    check(
        &ResourcePackPop {
            id: Some(Uuid::from_bytes([7; 16])),
        },
        &[&[1][..], &[7; 16]].concat(),
    );
}
