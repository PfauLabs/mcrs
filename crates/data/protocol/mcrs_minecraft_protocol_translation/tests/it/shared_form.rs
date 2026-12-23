use mcrs_minecraft_protocol::EndpointProfile;
use mcrs_minecraft_protocol::bytes::BytesMut;
use mcrs_minecraft_protocol::frame::{FrameTransform, TransformSelector, Translated};
use mcrs_minecraft_protocol_clientbound::packet_ids::v778::play_clientbound;
use mcrs_minecraft_protocol_translation::{
    Hop, Selector, SharedForm, Transform, TranslationBuffers,
};
use mcrs_minecraft_protocol_translation_core::Counters;

use crate::capture::{CAPTURE, split};

const LOGIN: usize = 2;
const CONFIGURATION: usize = 3;
const PLAY: usize = 4;

const SEED: i64 = -4_172_144_997_902_289_642;

const HOPS: [Hop; 9] = [
    Hop::V777,
    Hop::V776,
    Hop::V775,
    Hop::V774,
    Hop::V773,
    Hop::V772,
    Hop::V771,
    Hop::V770,
    Hop::V769,
];

fn chunk() -> &'static [u8] {
    CAPTURE
        .iter()
        .filter(|record| record.clientbound && record.state == PLAY)
        .find(|record| split(&record.packet).0 == play_clientbound::LEVEL_CHUNK_WITH_LIGHT)
        .map(|record| record.packet.as_slice())
        .unwrap()
}

fn outbound(transform: &mut Transform, packet: &[u8]) -> Vec<u8> {
    let mut records = BytesMut::new();
    let translated = transform
        .outbound(packet, &mut records, &mut TranslationBuffers::default())
        .unwrap();
    match translated {
        Translated::Unchanged => packet.to_vec(),
        Translated::Written => records.to_vec(),
    }
}

fn joined(profile: &'static EndpointProfile, play_packets: usize) -> Transform {
    let mut transform = Selector::default()
        .with_hashed_seed(SEED)
        .select(profile)
        .unwrap();
    let records = CAPTURE.iter().filter(|record| record.clientbound);
    let join = records
        .clone()
        .filter(|record| record.state == LOGIN || record.state == CONFIGURATION);
    let play = records
        .filter(|record| record.state == PLAY)
        .take(play_packets);
    for record in join.chain(play) {
        outbound(&mut transform, &record.packet);
    }
    transform
}

fn edited(transform: &Transform, edit: fn(&mut Transform)) -> Option<SharedForm> {
    let mut transform = transform.clone();
    edit(&mut transform);
    transform.shared_form(chunk())
}

#[test]
fn a_form_covers_each_input_of_a_shared_chunk_frame() {
    let edits: [fn(&mut Transform); 4] = [
        |transform| {
            if let Transform::Translated(_, session, _) = transform {
                session.shared.hashed_seed = Some(SEED + 1);
            }
        },
        |transform| {
            if let Transform::Translated(_, session, _) = transform {
                session.shared.level_min_y = Some(0);
            }
        },
        |transform| {
            if let Transform::Translated(_, session, _) = transform {
                session.shared.level_height = Some(256);
            }
        },
        |transform| {
            if let Transform::Translated(_, session, _) = transform {
                session.shared.registries.biome_count = Some(1);
            }
        },
    ];
    let mut forms = Vec::new();
    for hop in HOPS {
        let profile = hop.profile().unwrap();
        let mut first = joined(profile, 1);
        let mut second = joined(profile, usize::MAX);
        let form = first.shared_form(chunk()).unwrap();
        assert_eq!(second.shared_form(chunk()), Some(form), "{hop:?}");
        assert!(!forms.contains(&form), "{hop:?}");
        forms.push(form);
        for edit in edits {
            let other = edited(&first, edit);
            assert!(other.is_some_and(|other| other != form), "{hop:?}");
        }

        let mut reusing = second.clone();
        let before = first.tally();
        let frame = outbound(&mut first, chunk());
        let change = first.tally_since(&before);
        assert_eq!(outbound(&mut second, chunk()), frame, "{hop:?}");
        reusing.add_tally(&change);
        assert_eq!(reusing.counters(), second.counters(), "{hop:?}");
        assert_ne!(change, Counters::default(), "{hop:?}");
    }
}
