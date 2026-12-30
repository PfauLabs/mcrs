use mcrs_minecraft_protocol::bytes::{Bytes, BytesMut};
use mcrs_minecraft_protocol::frame::{
    FaultKind, FrameTransform, PacketFrame, Subjects, TransformFault, TransformSelector, Translated,
};
use mcrs_minecraft_protocol::{EndpointProfile, PROTOCOL_1_21_4, PROTOCOL_26_3};
use mcrs_minecraft_protocol_clientbound::packet_ids::v777 as clientbound_v777;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778 as clientbound_v778;
use mcrs_minecraft_protocol_serverbound::packet_ids::v777 as serverbound_v777;
use mcrs_minecraft_protocol_translation::TranslationBuffers;
use mcrs_minecraft_protocol_translation::{Hop, Selector, Transform};

#[test]
fn the_selector_picks_the_hop_of_the_profile_and_reports_its_faults_by_packet_id() {
    let selector = Selector::default();
    let older = EndpointProfile::of(PROTOCOL_26_3).unwrap();
    assert_eq!(selector.oldest().protocol(), PROTOCOL_1_21_4);
    assert!(matches!(
        selector.select(EndpointProfile::NATIVE),
        Some(Transform::Native)
    ));

    let mut transform = selector.select(older).unwrap();
    assert!(matches!(transform, Transform::Translated(Hop::V777, _, _)));
    let mut records = BytesMut::new();
    assert_eq!(
        transform.outbound(
            &[],
            Subjects::Any,
            &mut records,
            &mut TranslationBuffers::default()
        ),
        Err(TransformFault {
            id: -1,
            kind: FaultKind::Malformed
        })
    );
    for id in [
        clientbound_v777::login_clientbound::LOGIN_FINISHED,
        clientbound_v778::configuration_clientbound::FINISH_CONFIGURATION,
    ] {
        assert_eq!(
            transform.outbound(
                &[u8::try_from(id).unwrap()],
                Subjects::Any,
                &mut records,
                &mut TranslationBuffers::default()
            ),
            Ok(Translated::Unchanged)
        );
    }
    let action = PacketFrame {
        id: serverbound_v777::play_serverbound::PLAYER_ACTION,
        body: Bytes::from_static(&[9, 0, 0, 0, 0, 0, 0, 0, 1, 2, 5]),
    };
    assert_eq!(
        transform.inbound(&action, &mut Vec::new(), &mut TranslationBuffers::default()),
        Err(TransformFault {
            id: serverbound_v777::play_serverbound::PLAYER_ACTION,
            kind: FaultKind::Malformed
        })
    );
    assert_eq!(
        transform.counters().map(|counters| counters.translated),
        Some(0)
    );
}
