use mcrs_minecraft_protocol::bytes::BytesMut;
use mcrs_minecraft_protocol::frame::{FrameTransform, Subjects, TransformSelector, Translated};
use mcrs_minecraft_protocol::{Encode, EndpointProfile, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids::v778::play_clientbound;
use mcrs_minecraft_protocol_translation::{Selector, SharedForm, Transform, TranslationBuffers};
use mcrs_minecraft_protocol_translation_core::{Counters, put_raw};

use crate::capture::{CAPTURE, split};
use crate::copies::{CONFIGURATION, LOGIN, PLAY};
use crate::prepared::older_profiles;

const SEED: i64 = -4_172_144_997_902_289_642;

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
        .outbound(
            packet,
            Subjects::Any,
            &mut records,
            &mut TranslationBuffers::default(),
        )
        .unwrap();
    transform.take_outbound_fact();
    match translated {
        Translated::Unchanged => packet.to_vec(),
        Translated::Written => records.to_vec(),
    }
}

pub(crate) fn joined(profile: &'static EndpointProfile, play_packets: usize) -> Transform {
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
                session.shared.settings.own().hashed_seed = Some(SEED + 1);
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
    for profile in older_profiles() {
        let protocol = profile.protocol();
        let mut first = joined(profile, 1);
        let mut second = joined(profile, usize::MAX);
        let form = first.shared_form(chunk()).unwrap();
        assert_eq!(second.shared_form(chunk()), Some(form), "{protocol:?}");
        assert!(!forms.contains(&form), "{protocol:?}");
        forms.push(form);
        for edit in edits {
            let other = edited(&first, edit);
            assert!(other.is_some_and(|other| other != form), "{protocol:?}");
        }

        let mut reusing = second.clone();
        let before = first.tally();
        let frame = outbound(&mut first, chunk());
        let change = first.tally_since(&before);
        assert_eq!(outbound(&mut second, chunk()), frame, "{protocol:?}");
        reusing.add_tally(&change);
        assert_eq!(reusing.counters(), second.counters(), "{protocol:?}");
        assert_ne!(change, Counters::default(), "{protocol:?}");
    }
}

#[test]
fn a_shared_packet_has_the_same_bytes_for_each_session_of_a_version() {
    let play: Vec<&[u8]> = CAPTURE
        .iter()
        .filter(|record| record.clientbound && record.state == PLAY)
        .map(|record| record.packet.as_slice())
        .collect();
    for profile in older_profiles() {
        let protocol = profile.protocol();
        let mut first = joined(profile, 1);
        let mut second = joined(profile, usize::MAX);
        let mut shared = 0;
        for packet in &play {
            let mut record = BytesMut::new();
            put_raw(&mut record, packet).unwrap();
            if !first.shares_records(&record, Subjects::Any) {
                continue;
            }
            let id = split(packet).0;
            let form = first.shared_form(packet);
            shared += 1;
            assert_eq!(second.shared_form(packet), form, "{protocol} {id}");
            let before = [first.tally(), second.tally()];
            assert_eq!(
                outbound(&mut first, packet),
                outbound(&mut second, packet),
                "{protocol} {id}"
            );
            assert_eq!(
                first.tally_since(&before[0]),
                second.tally_since(&before[1]),
                "{protocol} {id}"
            );
        }
        assert!(shared > 0, "{protocol}");
        let broadcasts = [
            play_clientbound::PLAYER_INFO_UPDATE,
            play_clientbound::PLAYER_INFO_REMOVE,
            play_clientbound::SYSTEM_CHAT,
            play_clientbound::MAP_ITEM_DATA,
        ];
        for id in broadcasts {
            let mut packet = Vec::new();
            VarInt(id).encode(&mut packet).unwrap();
            let form = first.shared_form(&packet);
            assert_eq!(form, Some(SharedForm::Packet { protocol }), "{id}");
        }
    }
}
