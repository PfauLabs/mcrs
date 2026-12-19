use mcrs_minecraft_protocol::bytes::{Bytes, BytesMut};
use mcrs_minecraft_protocol::frame::{
    FaultKind, FrameTransform, PacketFrame, TransformFault, TransformSelector, Translated,
};
use mcrs_minecraft_protocol::{EndpointProfile, PROTOCOL_1_21_11, PROTOCOL_26_3};
use mcrs_minecraft_protocol_translation::{Hop, Selector, Transform};
use mcrs_minecraft_protocol_translation_core::ids::{v777, v778};

#[test]
fn the_selector_picks_the_hop_of_the_profile_and_reports_its_faults_by_packet_id() {
    let selector = Selector::default();
    let older = EndpointProfile::of(PROTOCOL_26_3).unwrap();
    assert_eq!(selector.oldest().protocol(), PROTOCOL_1_21_11);
    assert!(matches!(
        selector.select(EndpointProfile::NATIVE),
        Some(Transform::Native)
    ));

    let mut transform = selector.select(older).unwrap();
    assert!(matches!(transform, Transform::Translated(Hop::V777, _)));
    let mut records = BytesMut::new();
    assert_eq!(
        transform.outbound(&[], &mut records),
        Err(TransformFault {
            id: -1,
            kind: FaultKind::Malformed
        })
    );
    for id in [
        v777::login_clientbound::LOGIN_FINISHED,
        v778::configuration_clientbound::FINISH_CONFIGURATION,
    ] {
        assert_eq!(
            transform.outbound(&[u8::try_from(id).unwrap()], &mut records),
            Ok(Translated::Unchanged)
        );
    }
    let action = PacketFrame {
        id: v777::play_serverbound::PLAYER_ACTION,
        body: Bytes::from_static(&[9, 0, 0, 0, 0, 0, 0, 0, 1, 2, 5]),
    };
    assert_eq!(
        transform.inbound(&action, &mut Vec::new()),
        Err(TransformFault {
            id: v777::play_serverbound::PLAYER_ACTION,
            kind: FaultKind::Malformed
        })
    );
    assert_eq!(
        transform.counters().map(|counters| counters.translated),
        Some(0)
    );
}

#[test]
fn a_complete_route_needs_no_admission_of_incomplete_routes() {
    let older = EndpointProfile::of(PROTOCOL_1_21_11).unwrap();
    for admit in [false, true] {
        let selector = Selector::default().with_incomplete_routes(admit);
        assert!(selector.select(older).is_some());
        assert_eq!(selector.oldest().protocol(), PROTOCOL_1_21_11);
    }
}
