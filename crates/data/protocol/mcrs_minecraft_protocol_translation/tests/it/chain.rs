use mcrs_minecraft_protocol::EndpointProfile;
use mcrs_minecraft_protocol::bytes::BytesMut;
use mcrs_minecraft_protocol::frame::{Subjects, Translated};
use mcrs_minecraft_protocol_clientbound::packet_ids::v777 as clientbound_v777;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778 as clientbound_v778;
use mcrs_minecraft_protocol_translation::TranslationBuffers;
use mcrs_minecraft_protocol_translation::{
    Hop, HopRules, HopStates, RouteStep, RouteTable, Selector, Stage, down,
};
use mcrs_minecraft_protocol_translation_core::{
    Direction, DownScope, Frame, HopContext, Phase, Records, Schema, SessionState, TranslateError,
};

use crate::pipeline::{PLAYER, Pipeline, ZOMBIE, packet, var_int};

fn split(
    _: &HopContext,
    _: &mut SessionState,
    _: &mut HopStates,
    phase: Phase,
    frame: Frame<'_>,
    mut out: Records<'_>,
    _: &mut Vec<u8>,
) -> Result<Translated, TranslateError> {
    if phase != Phase::Game
        || ![
            clientbound_v778::play_clientbound::KEEP_ALIVE,
            clientbound_v778::play_clientbound::BLOCK_UPDATE,
        ]
        .contains(&frame.id)
    {
        return Ok(Translated::Unchanged);
    }
    out.copy(frame.id, frame.body)?;
    out.copy(frame.id, frame.body)?;
    Ok(Translated::Written)
}

fn never(_: Phase, _: i32, _: Subjects) -> bool {
    false
}

fn no_profile() -> Option<&'static EndpointProfile> {
    None
}

fn emulate(
    _: &HopContext,
    shared: &mut SessionState,
    _: &mut HopStates,
    _: Phase,
    _: Frame<'_>,
    _: Records<'_>,
    _: &mut Vec<u8>,
) -> Result<Translated, TranslateError> {
    shared.count_emulation();
    Ok(Translated::Unchanged)
}

fn older_keep_alive(phase: Phase, id: i32, _: Subjects) -> bool {
    phase == Phase::Game && id == clientbound_v777::play_clientbound::KEEP_ALIVE
}

fn always(_: &HopContext, _: Direction, _: Phase, _: i32) -> bool {
    true
}

fn stage(stage: Stage) -> HopRules {
    HopRules {
        profile: no_profile,
        down: stage,
        up: stage,
        stops: always,
        session_scope: never,
        play_scope: |_, _, _, _| DownScope::Queue,
        level_end: None,
        ..Hop::V777.route()[0]
    }
}

#[test]
fn a_session_scope_packet_leaves_stage_one_in_source_form() {
    let session = Selector::default().session(Hop::V777).unwrap();
    let mut pipeline = Pipeline::play(session);
    let data = [var_int(PLAYER), vec![20, 1, 5, 0xFF]].concat();

    pipeline.pump(&packet(
        clientbound_v778::play_clientbound::SET_ENTITY_DATA,
        &data,
    ));

    assert_eq!(
        pipeline.queued(),
        vec![(
            -1 - clientbound_v778::play_clientbound::SET_ENTITY_DATA,
            data.clone()
        )]
    );
    assert_eq!(
        pipeline.sent(),
        vec![(clientbound_v777::play_clientbound::SET_ENTITY_DATA, data)]
    );
}

#[test]
fn a_packet_that_a_later_hop_holds_for_stage_two_runs_no_earlier_hop_in_stage_one() {
    let mut state = Selector::default().session(Hop::V776).unwrap();
    state.shared.phase = Phase::Game;
    let first = stage(emulate);
    let second = HopRules {
        session_scope: older_keep_alive,
        play_scope: |_, _, _, _| DownScope::Queue,
        ..Hop::V776.route()[1]
    };
    let steps = [first, second].into_iter().zip(state.table.steps());
    let steps = steps.map(|(rules, step)| RouteStep { rules, ..*step });
    *state.table.own() = RouteTable::new(steps.collect()).unwrap();
    let body = [0; 8];
    let mut records = BytesMut::new();

    let translated = down(
        &mut state,
        &packet(clientbound_v778::play_clientbound::KEEP_ALIVE, &body),
        &mut records,
        &mut TranslationBuffers::default(),
    );

    let mark = packet(-1 - clientbound_v778::play_clientbound::KEEP_ALIVE, &body);
    let expected = [
        u32::try_from(mark.len()).unwrap().to_be_bytes().to_vec(),
        mark,
    ]
    .concat();
    assert_eq!(translated, Ok(Translated::Written));
    assert_eq!(records.to_vec(), expected);
    assert_eq!(state.shared.counters.emulated, 0);
}

#[test]
fn a_packet_without_an_id_in_the_oldest_schema_is_a_counted_drop() {
    let session = Selector::default().session(Hop::V776).unwrap();
    let mut pipeline = Pipeline::play(session);
    let dropped = pipeline.dropped();

    pipeline.pump(&packet(
        clientbound_v778::play_clientbound::POST_EFFECTS,
        &[0],
    ));

    assert_eq!(pipeline.sent(), vec![]);
    assert_eq!(pipeline.dropped(), dropped + 1);
}

#[test]
fn each_hop_of_a_chain_reads_every_frame_that_the_hop_before_it_wrote() {
    let single = Selector::default().session(Hop::V777).unwrap();
    let mut chained = single.clone();
    let added = RouteStep {
        rules: stage(split),
        hop: HopContext::new(Schema::native(), Schema::native()).unwrap(),
    };
    let steps = [added, chained.table.steps()[0]];
    *chained.table.own() = RouteTable::new(steps.to_vec()).unwrap();
    let mut single = Pipeline::play(single);
    let mut chained = Pipeline::play(chained);
    let cases = [
        (
            packet(clientbound_v778::play_clientbound::KEEP_ALIVE, &[0; 8]),
            2,
        ),
        (
            packet(
                clientbound_v778::play_clientbound::BLOCK_UPDATE,
                &[vec![0; 8], var_int(1)].concat(),
            ),
            2,
        ),
        (
            packet(
                clientbound_v778::play_clientbound::SET_ENTITY_DATA,
                &[var_int(ZOMBIE), vec![20, 1, 5, 0xFF]].concat(),
            ),
            1,
        ),
    ];

    for (packet, copies) in cases {
        single.pump(&packet);
        chained.pump(&packet);

        let expected: Vec<_> = (0..copies).flat_map(|_| single.sent()).collect();
        assert_eq!(chained.sent(), expected, "{packet:?}");
    }
}
