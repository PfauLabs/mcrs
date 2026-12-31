use mcrs_minecraft_protocol::{Bounded, Decode, Encode, VarInt};
use mcrs_minecraft_protocol_field::player::{CommandArgumentSignature, MessageSignature};
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundChat, ServerboundChatCommandSigned,
};

const LAST_SEEN: MessageSignature = MessageSignature {
    offset: VarInt(300),
    acknowledged: [1, 2, 3],
    checksum: 9,
};
const LAST_SEEN_BYTES: [u8; 6] = [0xac, 0x02, 1, 2, 3, 9];
const TIMESTAMP: [u8; 8] = [0, 0, 0, 0, 0, 0, 0x01, 0x02];
const SALT: [u8; 8] = [0, 0, 0, 0, 0, 0, 0x03, 0x04];

fn encoded(value: &impl Encode) -> Vec<u8> {
    let mut out = Vec::new();
    value.encode(&mut out).unwrap();
    out
}

#[test]
fn a_chat_line_writes_the_message_the_times_and_then_the_signature() {
    let signature = [7; 256];
    for (signature, signature_bytes) in [
        (None, vec![0]),
        (Some(&signature), [&[1][..], &signature].concat()),
    ] {
        let packet = ServerboundChat {
            message: Bounded("hi"),
            timestamp: 0x0102,
            salt: 0x0304,
            signature,
            last_seen_messages: LAST_SEEN,
        };
        let expected = [
            &[2, b'h', b'i'][..],
            &TIMESTAMP,
            &SALT,
            &signature_bytes,
            &LAST_SEEN_BYTES,
        ]
        .concat();
        assert_eq!(encoded(&packet), expected);

        let mut reader = &expected[..];
        let read = ServerboundChat::decode(&mut reader).unwrap();
        assert_eq!(format!("{read:?}"), format!("{packet:?}"));
        assert!(reader.is_empty());
    }
}

#[test]
fn a_signed_command_signs_each_argument_by_name() {
    let signature = [7; 256];
    let packet = ServerboundChatCommandSigned {
        command: Bounded("msg"),
        timestamp: 0x0102,
        salt: 0x0304,
        argument_signatures: vec![CommandArgumentSignature {
            argument_name: Bounded("to"),
            signature: &signature,
        }],
        last_seen_messages: LAST_SEEN,
    };
    let expected = [
        &[3, b'm', b's', b'g'][..],
        &TIMESTAMP,
        &SALT,
        &[1, 2, b't', b'o'],
        &signature,
        &LAST_SEEN_BYTES,
    ]
    .concat();
    assert_eq!(encoded(&packet), expected);

    let mut reader = &expected[..];
    let read = ServerboundChatCommandSigned::decode(&mut reader).unwrap();
    assert_eq!(format!("{read:?}"), format!("{packet:?}"));
    assert!(reader.is_empty());
}

#[test]
fn an_argument_name_has_at_most_sixteen_characters() {
    for (length, accepted) in [(16, true), (17, false)] {
        let bytes = [&[length][..], &vec![b'a'; length.into()], &[0; 256]].concat();
        let read = CommandArgumentSignature::decode(&mut &bytes[..]);
        assert_eq!(read.is_ok(), accepted, "{length}");
    }
}
