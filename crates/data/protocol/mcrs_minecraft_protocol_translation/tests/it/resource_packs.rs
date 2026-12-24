use std::collections::BTreeMap;

use mcrs_minecraft_protocol::bytes::{Bytes, BytesMut};
use mcrs_minecraft_protocol::common::{
    ResourcePack, ResourcePackPop, ResourcePackPush, ResourcePackStatus,
};
use mcrs_minecraft_protocol::frame::PacketFrame;
use mcrs_minecraft_protocol::table::row_of;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{Bounded, ConnectionState, Encode, Packet, configuration};
use mcrs_minecraft_protocol_clientbound::clientbound;
use mcrs_minecraft_protocol_serverbound::serverbound;
use mcrs_minecraft_protocol_translation::{Hop, Session, TranslationBuffers, down, up};
use mcrs_minecraft_protocol_translation_core::{Phase, Settings};
use mcrs_minecraft_text::Text;

use crate::allocation::HOPS;
use crate::capture::{records_of, split};

const PACK: Uuid = Uuid::from_u128(0x0123_4567_89ab_cdef_fedc_ba98_7654_3210);

fn push(prompt: &str) -> ResourcePackPush {
    ResourcePackPush {
        id: PACK,
        url: "https://example.com/pack.zip".to_owned(),
        hash: Bounded("0123456789abcdef0123456789abcdef01234567".to_owned()),
        required: true,
        prompt: Some(serde_json::from_str::<Text>(prompt).unwrap()),
    }
}

fn encoded(value: &impl Encode) -> Vec<u8> {
    let mut out = Vec::new();
    value.encode(&mut out).unwrap();
    out
}

fn older_id(hop: Hop, table: &str, name: &str) -> i32 {
    let protocol = hop.profile().unwrap().protocol();
    let path = format!(
        "{}/assets/mcrs/protocol_translation/{protocol}/packets.json",
        std::fs::canonicalize("../../../..").unwrap().display()
    );
    let tables: BTreeMap<String, Vec<String>> =
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let names: Vec<&str> = tables[table].iter().map(String::as_str).collect();
    row_of(&names, &format!("minecraft:{name}")).unwrap()
}

fn session(hop: Hop, state: ConnectionState) -> (Session, &'static str) {
    let mut session = hop.session(Settings::default()).unwrap();
    let (phase, name) = match state {
        ConnectionState::Configuration => (Phase::Configuration, "configuration"),
        _ => (Phase::Game, "play"),
    };
    session.shared.phase = phase;
    (session, name)
}

fn received<P: Packet + Encode>(hop: Hop, packet: &P) -> (i32, Vec<u8>) {
    let (mut session, state) = session(hop, P::STATE);
    let mut native = Vec::new();
    packet.encode_with_id(&mut native).unwrap();
    let mut records = BytesMut::new();
    let mut buffers = TranslationBuffers::default();
    down(
        hop.route(),
        &mut session,
        &native,
        &mut records,
        &mut buffers,
    )
    .unwrap();
    let sent = match records_of(&records)[..] {
        [] => native.as_slice(),
        [sent] => sent,
        _ => panic!("{hop:?}: one packet becomes more"),
    };
    let (id, body) = split(sent);
    assert_eq!(
        id,
        older_id(hop, &format!("{state}/clientbound"), P::NAME),
        "{hop:?} {state} {}",
        P::NAME
    );
    (id, body.to_vec())
}

fn answered<P: Packet + Encode>(hop: Hop, answer: &P) {
    let (mut session, state) = session(hop, P::STATE);
    let frame = PacketFrame {
        id: older_id(hop, &format!("{state}/serverbound"), P::NAME),
        body: Bytes::from(encoded(answer)),
    };
    let mut frames = Vec::new();
    up(
        hop.route(),
        &mut session,
        &frame,
        &mut frames,
        &mut TranslationBuffers::default(),
    )
    .unwrap();
    let native = frames.first().unwrap_or(&frame);
    assert_eq!(
        (native.id, &native.body[..]),
        (P::ID, &encoded(answer)[..]),
        "{hop:?} {state}"
    );
}

#[test]
fn rpo_play_002_each_older_client_gets_the_push_and_the_pop_and_its_answer_arrives() {
    let native = r#"{"text": "t", "click_event": {"action": "open_url", "url": "https://a.b"}}"#;
    let push = push(native);
    let without_prompt = encoded(&ResourcePackPush {
        prompt: None,
        ..push.clone()
    });
    let fields = &without_prompt[..without_prompt.len() - 1];
    for hop in HOPS {
        let bodies = [
            received(
                hop,
                &configuration::ClientboundResourcePackPush(push.clone()),
            ),
            received(hop, &clientbound::ClientboundResourcePackPush(push.clone())),
        ];
        for (_, body) in bodies {
            let prompt = body.strip_prefix(fields).expect("the fields do not change");
            let older_event = prompt.windows(10).any(|key| key == b"clickEvent");
            assert_eq!(
                older_event,
                hop == Hop::V769,
                "{hop:?}: the prompt follows the text rules of the hop"
            );
            assert_eq!(prompt == &encoded(&push)[fields.len()..], !older_event);
        }

        for id in [Some(PACK), None] {
            let pop = ResourcePackPop { id };
            let bodies = [
                received(hop, &configuration::ClientboundResourcePackPop(pop)).1,
                received(hop, &clientbound::ClientboundResourcePackPop(pop)).1,
            ];
            assert_eq!(bodies, [encoded(&pop), encoded(&pop)], "{hop:?}");
        }

        let answer = ResourcePack {
            id: PACK,
            status: ResourcePackStatus::Discarded,
        };
        answered(hop, &configuration::ServerboundResourcePack(answer));
        answered(hop, &serverbound::ServerboundResourcePack(answer));
    }
}
