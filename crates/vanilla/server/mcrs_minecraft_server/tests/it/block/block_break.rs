use crate::support::test_item_table;
use crate::support::write_block;
use bevy_app::{App, Last};
use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Commands, ResMut};
use bevy_math::{DVec3, IVec3};
use mcrs_minecraft_attribute_key::ModifierOperation;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_block::definition::{BlockStateData, Blocks};
use mcrs_minecraft_block_entity::{SavedBlockEntity, TypedBlockEntity};
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_block::{BlockBreak, BlockCommandsExt, BlockTurn};
use mcrs_minecraft_engine_bus::{ColumnChange, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_column_streams::ColumnStreams;
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_dimension::{DimensionTypeConfig, GameRules, InDimension};
use mcrs_minecraft_engine_item::{Dropped, ItemCommandsExt};
use mcrs_minecraft_engine_mob_attributes::AttributeEdit;
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_engine_section::{BlockEntity, BlockEntityInSection, SectionIndex};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_entity_attribute::{InstanceEdit, InstanceModifier, ModifierKind};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_stack::{Count, ItemStack, Kind};
use mcrs_minecraft_motion_state::{OnGround, Transform};
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_field::player::PlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundPlayerAction;
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_server::{
    VanillaBlocksPlugin, VanillaCreativeRangePlugin, VanillaEntityAttributesPlugin,
    VanillaEntityPhysicsPlugin, VanillaItemEntityPlugin,
};
use mcrs_minecraft_vanilla_item_entity::BlockDestroyDrops;
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, LocalPos, SectionPos};

use crate::host_app::{self, PlayServer};
use crate::support::{
    Captured, Out, WATCHER, add_section, capture, hears, rows_hold, run_case, ticks,
};

const BREAKER: Uuid = Uuid::from_u128(1);
const STONE: &str = "minecraft:stone";
const NEAR: BlockPos = BlockPos::new(10, 64, 8);
const FAR: BlockPos = BlockPos::new(20, 64, 8);

#[derive(Clone, Copy)]
enum Client {
    Breaker(PlayerSession),
    Watcher,
}

pub(super) struct Breaker {
    anchor: Entity,
    session: PlayerSession,
    pub(super) dimension: Entity,
}

fn start(app: App) -> PlayServer {
    let mut server = PlayServer::start(app, &[], 0);
    let dim = server.dim;
    let sub_app = host_app::sub_app(&mut server.app, dim);
    sub_app.init_resource::<Captured>();
    sub_app.add_systems(Last, capture);
    server
}

pub(super) fn server() -> PlayServer {
    start(host_app::make_host_app())
}

fn start_action(pos: BlockPos, sequence: i32) -> ServerboundPlayerAction {
    action(PlayerAction::StartDestroyBlock, pos, sequence)
}

fn action(action: PlayerAction, pos: BlockPos, sequence: i32) -> ServerboundPlayerAction {
    ServerboundPlayerAction {
        action,
        pos,
        direction: Direction::Up,
        sequence: VarInt(sequence),
    }
}

pub(super) fn default_state(server: &mut PlayServer, block: &str) -> BlockStateId {
    server
        .world()
        .resource::<Blocks>()
        .default_state(block)
        .unwrap()
}

fn state_of(
    server: &mut PlayServer,
    block: &str,
    wanted: impl Fn(&BlockStateData) -> bool,
) -> BlockStateId {
    let blocks = server.world().resource::<Blocks>();
    blocks
        .states()
        .find(|state| {
            blocks.owner(*state).unwrap().identifier == block && wanted(blocks.state(*state))
        })
        .unwrap()
}

pub(super) fn part_state(
    server: &mut PlayServer,
    block: &str,
    values: &[(&str, &str)],
) -> BlockStateId {
    let blocks = server.world().resource::<Blocks>();
    let entry = blocks.block(block).unwrap();
    values.iter().fold(
        blocks.default_state(block).unwrap(),
        |state, (name, value)| entry.with_text(state, name, value).unwrap(),
    )
}

fn holds_water(data: &BlockStateData) -> bool {
    data.fluid.is_some_and(|fluid| fluid.source)
}

fn join(server: &mut PlayServer, mode: GameMode) -> Breaker {
    let (anchor, _) = server.join(BREAKER, "Breaker");
    server.load(anchor);
    let session = server.session_of(anchor).unwrap();
    let player = server.player(anchor);
    server.set_game_mode(player, mode);
    let world = server.world();
    let dimension = world.get::<InDimension>(player).unwrap().0;
    Breaker {
        anchor,
        session,
        dimension,
    }
}

fn place(
    server: &mut PlayServer,
    breaker: &Breaker,
    pos: BlockPos,
    state: BlockStateId,
) -> Vec<Out> {
    add_section(server, breaker.dimension, pos);
    write_block(server.world(), pos, state, BlockUpdateFlags::all());
    ticks(server, 2)
}

pub(super) fn breaker_at(
    server: &mut PlayServer,
    mode: GameMode,
    state: BlockStateId,
    pos: BlockPos,
) -> Breaker {
    let breaker = join(server, mode);
    add_section(server, breaker.dimension, pos);
    server
        .world()
        .entity_mut(breaker.dimension)
        .insert(ColumnStreams::subscribed_to([ColumnPos::from(pos)]));
    if state != BlockStateId::AIR {
        place(server, &breaker, pos, state);
    }
    breaker
}

fn section_entry(update: &PacketPayload, pos: BlockPos) -> Option<u16> {
    let PacketPayload::SectionBlocksUpdate(update) = update else {
        return None;
    };
    if update.chunk_pos != SectionPos::from(pos) {
        return None;
    }
    let local = LocalPos::from(pos);
    update
        .blocks
        .iter()
        .find(|entry| {
            (entry.off_x(), entry.off_y(), entry.off_z()) == (local.x(), local.y(), local.z())
        })
        .map(mcrs_minecraft_protocol_clientbound::chunk::ChunkBlockUpdateEntry::block_state)
}

fn describe(payload: &PacketPayload, pos: BlockPos) -> Option<String> {
    if let Some(state) = section_entry(payload, pos) {
        return Some(format!("section_blocks_update {state}"));
    }
    match payload {
        PacketPayload::BlockUpdate(update) if update.block_pos == pos => {
            Some(format!("block_update {}", update.block_state_id.0))
        }
        PacketPayload::BlockDestruction(destruction) if destruction.pos == pos => Some(format!(
            "block_destruction {} {}",
            destruction.id.0, destruction.progress
        )),
        PacketPayload::LevelEvent(event) if event.pos == pos => Some(format!(
            "level_event {} {}",
            event.effect, event.effect_data
        )),
        PacketPayload::Disconnect { .. } => Some("disconnect".to_owned()),
        _ => None,
    }
}

fn answer_for(out: &[Out], client: Client, pos: BlockPos) -> Vec<String> {
    out.iter()
        .filter_map(|out| match (out, client) {
            (Out::Packet(packet), Client::Breaker(session))
                if matches!(packet.target, PacketTarget::SinglePlayer(target) if target == session) =>
            {
                describe(&packet.data, pos)
            }
            (Out::Change(change), Client::Breaker(session)) if hears(session, change) => {
                describe(&change.payload, pos)
            }
            (Out::Change(change), Client::Watcher) if hears(WATCHER, change) => describe(&change.payload, pos),
            (Out::Ack(ack), Client::Breaker(session)) if ack.session == session => {
                Some(format!("ack {}", ack.sequence))
            }
            _ => None,
        })
        .collect()
}

struct Answer {
    breaker: Vec<String>,
    watcher: Vec<String>,
}

fn answers(out: &[Out], breaker: &Breaker, pos: BlockPos) -> Answer {
    Answer {
        breaker: answer_for(out, Client::Breaker(breaker.session), pos),
        watcher: answer_for(out, Client::Watcher, pos),
    }
}

fn send(server: &mut PlayServer, breaker: &Breaker, action: &ServerboundPlayerAction) -> Vec<Out> {
    server.queue(breaker.anchor, action);
    ticks(server, 2)
}

fn break_at(server: &mut PlayServer, mode: GameMode, state: BlockStateId, pos: BlockPos) -> Answer {
    let breaker = breaker_at(server, mode, state, pos);
    let out = send(server, &breaker, &start_action(pos, 5));
    answers(&out, &breaker, pos)
}

fn brk_ref_001_adventure_and_spectator_modes_get_the_current_state_and_then_the_ack() {
    for mode in [GameMode::Adventure, GameMode::Spectator] {
        let mut server = server();
        let stone = default_state(&mut server, STONE);

        let answer = break_at(&mut server, mode, stone, NEAR);

        assert_eq!(
            answer.breaker,
            [
                format!("block_update {}", stone.number()),
                "ack 5".to_owned()
            ],
            "{mode:?}"
        );
        assert_eq!(answer.watcher, Vec::<String>::new(), "{mode:?}");
    }
}

fn brk_ord_001_reach_comes_before_the_game_mode() {
    for mode in [GameMode::Creative, GameMode::Adventure, GameMode::Spectator] {
        let mut server = server();
        let stone = default_state(&mut server, STONE);

        let answer = break_at(&mut server, mode, stone, FAR);

        assert_eq!(answer.breaker, ["ack 5"], "{mode:?}");
        assert_eq!(answer.watcher, Vec::<String>::new(), "{mode:?}");
    }
}

fn brk_ord_001_an_abort_out_of_reach_gets_only_the_ack() {
    let mut server = server();
    let stone = default_state(&mut server, STONE);
    let breaker = breaker_at(&mut server, GameMode::Creative, stone, FAR);

    let out = send(
        &mut server,
        &breaker,
        &action(PlayerAction::AbortDestroyBlock, FAR, 5),
    );

    let answer = answers(&out, &breaker, FAR);
    assert_eq!(answer.breaker, ["ack 5"]);
    assert_eq!(answer.watcher, Vec::<String>::new());
}

fn brk_srv_012_range_modifier_allows_break_beyond_base_reach() {
    let mut app = host_app::make_host_app();
    app.add_plugins(VanillaEntityAttributesPlugin);
    let mut server = start(app);
    let stone = default_state(&mut server, STONE);
    let breaker = breaker_at(&mut server, GameMode::Creative, stone, NEAR);
    let player = server.player(breaker.anchor);
    let eye_level = f64::from(NEAR.y) + 0.5 - 1.62;
    server
        .world()
        .get_mut::<Transform>(player)
        .unwrap()
        .translation = DVec3::new(f64::from(NEAR.x) - 6.5, eye_level, f64::from(NEAR.z) + 0.5);

    let refused = send(&mut server, &breaker, &start_action(NEAR, 5));
    server.world().trigger(AttributeEdit::instance(
        player,
        Attribute::BlockInteractionRange,
        InstanceEdit::Put(InstanceModifier::new(
            "test:reach".parse().unwrap(),
            2.0,
            ModifierOperation::AddValue,
            ModifierKind::Transient,
        )),
    ));
    ticks(&mut server, 1);
    let broken = send(&mut server, &breaker, &start_action(NEAR, 6));

    assert_eq!(answers(&refused, &breaker, NEAR).breaker, ["ack 5"]);
    assert_eq!(
        answers(&broken, &breaker, NEAR).breaker,
        ["block_update 0", "ack 6"]
    );
}

fn brk_ack_002_air_gets_only_the_ack_and_an_observer_gets_a_level_event() {
    let answer = break_at(&mut server(), GameMode::Creative, BlockStateId::AIR, NEAR);

    assert_eq!(answer.breaker, ["ack 5"]);
    assert_eq!(answer.watcher, ["level_event 2001 0"]);
}

fn brk_brk_001_003_009_srv_002_a_block_that_breaks_at_once_gives_its_event_and_the_new_state() {
    for (mode, block) in [
        (GameMode::Creative, STONE),
        (GameMode::Creative, "minecraft:fire"),
        (GameMode::Creative, "minecraft:soul_fire"),
        (GameMode::Survival, "minecraft:short_grass"),
    ] {
        let mut server = server();
        let old = default_state(&mut server, block);

        let answer = break_at(&mut server, mode, old, NEAR);

        assert_eq!(answer.breaker, ["block_update 0", "ack 5"], "{block}");
        assert_eq!(
            answer.watcher,
            [
                format!("level_event 2001 {}", old.number()),
                "block_update 0".to_owned()
            ],
            "{block}"
        );
    }
}

fn assert_break_leaves(server: &mut PlayServer, old: BlockStateId, new: BlockStateId, case: &str) {
    let answer = break_at(server, GameMode::Creative, old, NEAR);

    let update = format!("block_update {}", new.number());
    assert_eq!(
        answer.breaker,
        [update.clone(), "ack 5".to_owned()],
        "{case}"
    );
    assert_eq!(
        answer.watcher,
        [format!("level_event 2001 {}", old.number()), update],
        "{case}"
    );
}

fn assert_fluid_stays(server: &mut PlayServer, fluid: BlockStateId) {
    let answer = break_at(server, GameMode::Creative, fluid, NEAR);

    assert_eq!(answer.breaker, ["ack 5"], "{fluid:?}");
    assert_eq!(
        answer.watcher,
        [format!("level_event 2001 {}", fluid.number())],
        "{fluid:?}"
    );
}

fn brk_ack_004_a_fluid_at_a_level_up_to_8_stays() {
    let flowing = |data: &BlockStateData| data.fluid.is_some_and(|fluid| !fluid.source);
    for block in ["minecraft:water", "minecraft:lava"] {
        let mut server = server();
        let source = state_of(&mut server, block, holds_water);
        let level_8 = part_state(&mut server, block, &[("level", "8")]);
        let flowing = state_of(&mut server, block, flowing);
        for fluid in [source, flowing, level_8] {
            assert_fluid_stays(&mut self::server(), fluid);
        }
    }
}

fn brk_ack_005_a_fluid_above_level_8_changes_to_level_8() {
    for block in ["minecraft:water", "minecraft:lava"] {
        for level in ["9", "15"] {
            let mut server = server();
            let old = part_state(&mut server, block, &[("level", level)]);
            let new = part_state(&mut server, block, &[("level", "8")]);

            assert_break_leaves(&mut server, old, new, &format!("{block} {level}"));
        }
    }
}

fn brk_ack_003_a_block_that_holds_water_changes_to_a_water_source() {
    for block in [
        "minecraft:oak_slab",
        "minecraft:oak_stairs",
        "minecraft:oak_fence",
        "minecraft:sea_pickle",
        "minecraft:ladder",
        "minecraft:kelp",
        "minecraft:kelp_plant",
        "minecraft:seagrass",
        "minecraft:bubble_column",
    ] {
        let mut server = server();
        let old = state_of(&mut server, block, holds_water);
        let water = default_state(&mut server, "minecraft:water");

        assert_break_leaves(&mut server, old, water, block);
    }
}

fn answer_to(server: &mut PlayServer, kind: PlayerAction) -> (Breaker, Answer) {
    let stone = default_state(server, STONE);
    let breaker = breaker_at(server, GameMode::Creative, stone, NEAR);
    let out = send(server, &breaker, &action(kind, NEAR, 5));
    let answer = answers(&out, &breaker, NEAR);
    (breaker, answer)
}

fn brk_req_002_a_change_and_a_stop_get_only_the_ack() {
    for kind in [
        PlayerAction::ChangeDestroyDirection,
        PlayerAction::StopDestroyBlock,
    ] {
        let (_, answer) = answer_to(&mut server(), kind);

        assert_eq!(answer.breaker, ["ack 5"], "{kind:?}");
        assert_eq!(answer.watcher, Vec::<String>::new(), "{kind:?}");
    }
}

fn brk_req_002_an_abort_gets_the_ack_and_an_observer_gets_a_destruction_of_255() {
    let (breaker, answer) = answer_to(&mut server(), PlayerAction::AbortDestroyBlock);

    assert_eq!(answer.breaker, ["ack 5"]);
    assert_eq!(
        answer.watcher,
        [format!(
            "block_destruction {} -1",
            player_network_id(breaker.session)
        )]
    );
}

fn breaker_beside(
    server: &mut PlayServer,
    mode: GameMode,
    y: impl Fn(&DimensionTypeConfig) -> i32,
) -> (Breaker, BlockPos) {
    let breaker = join(server, mode);
    let player = server.player(breaker.anchor);
    let world = server.world();
    let pos = BlockPos::new(10, y(world.get(breaker.dimension).unwrap()), 8);
    world.get_mut::<Transform>(player).unwrap().translation =
        pos.as_dvec3() + DVec3::new(0.5, 2.0, 0.5);
    (breaker, pos)
}

fn above_the_world(config: &DimensionTypeConfig) -> i32 {
    config.min_y + config.height as i32
}

fn below_the_world(config: &DimensionTypeConfig) -> i32 {
    config.min_y - 1
}

fn brk_ref_001_each_action_above_the_height_limit_gets_void_air_and_then_the_ack() {
    for kind in [
        PlayerAction::StartDestroyBlock,
        PlayerAction::ChangeDestroyDirection,
        PlayerAction::AbortDestroyBlock,
        PlayerAction::StopDestroyBlock,
    ] {
        let mut server = server();
        let void_air = default_state(&mut server, "minecraft:void_air");
        let (breaker, pos) = breaker_beside(&mut server, GameMode::Creative, above_the_world);

        let answer = answers(
            &send(&mut server, &breaker, &action(kind, pos, 5)),
            &breaker,
            pos,
        );

        assert_eq!(
            answer.breaker,
            [
                format!("block_update {}", void_air.number()),
                "ack 5".to_owned()
            ],
            "{kind:?}"
        );
        assert_eq!(answer.watcher, Vec::<String>::new(), "{kind:?}");
    }
}

fn brk_ord_002_below_the_height_limit_an_observer_gets_a_level_event_of_void_air() {
    let mut server = server();
    let void_air = default_state(&mut server, "minecraft:void_air");
    let (breaker, pos) = breaker_beside(&mut server, GameMode::Creative, below_the_world);

    let out = send(&mut server, &breaker, &start_action(pos, 5));

    let answer = answers(&out, &breaker, pos);
    assert_eq!(answer.breaker, ["ack 5"]);
    assert_eq!(
        answer.watcher,
        [format!("level_event 2001 {}", void_air.number())]
    );
    assert!(
        !out.iter().any(|out| matches!(out, Out::Change(change)
            if matches!(change.payload, PacketPayload::BlockUpdate(_)))),
        "a position below the world changes nothing"
    );
}

fn brk_ord_001_below_the_height_limit_adventure_mode_gets_void_air() {
    let mut server = server();
    let void_air = default_state(&mut server, "minecraft:void_air");
    let (breaker, pos) = breaker_beside(&mut server, GameMode::Adventure, below_the_world);

    let answer = answers(
        &send(&mut server, &breaker, &start_action(pos, 5)),
        &breaker,
        pos,
    );

    assert_eq!(
        answer.breaker,
        [
            format!("block_update {}", void_air.number()),
            "ack 5".to_owned()
        ]
    );
    assert_eq!(answer.watcher, Vec::<String>::new());
}

fn brk_seq_005_a_negative_sequence_breaks_the_block_and_closes_the_connection() {
    let mut server = server();
    let stone = default_state(&mut server, STONE);
    let breaker = breaker_at(&mut server, GameMode::Creative, stone, NEAR);
    let (connection, mut sent) = server.connect(breaker.anchor);

    let answer = answers(
        &send(&mut server, &breaker, &start_action(NEAR, -1)),
        &breaker,
        NEAR,
    );

    assert_eq!(answer.breaker, ["disconnect", "block_update 0"]);
    assert_eq!(
        answer.watcher,
        [
            format!("level_event 2001 {}", stone.number()),
            "block_update 0".to_owned()
        ]
    );
    let world = server.app.world();
    assert!(world.get::<ServerSideConnection>(connection).is_none());
    let blob = sent.try_recv().expect("the disconnect packet");
    let key = b"disconnect.packetError";
    assert!(
        blob.windows(key.len()).any(|window| window == key),
        "{blob:?}"
    );
}

fn a_stop_in_adventure_mode_does_not_send_the_block() {
    let mut server = server();
    let stone = default_state(&mut server, STONE);
    let breaker = breaker_at(&mut server, GameMode::Adventure, stone, NEAR);

    let out = send(
        &mut server,
        &breaker,
        &action(PlayerAction::StopDestroyBlock, NEAR, 5),
    );

    assert_eq!(answers(&out, &breaker, NEAR).breaker, ["ack 5"]);
}

fn brk_seq_003_a_start_a_stop_and_an_abort_in_one_tick_break_with_one_ack() {
    let mut server = server();
    let stone = default_state(&mut server, STONE);
    let breaker = breaker_at(&mut server, GameMode::Creative, stone, NEAR);

    server.queue(
        breaker.anchor,
        &action(PlayerAction::StartDestroyBlock, NEAR, 8),
    );
    server.queue(
        breaker.anchor,
        &action(PlayerAction::StopDestroyBlock, NEAR, 9),
    );
    server.queue(
        breaker.anchor,
        &action(PlayerAction::AbortDestroyBlock, NEAR, 10),
    );

    assert_eq!(
        answers(&ticks(&mut server, 2), &breaker, NEAR).breaker,
        ["block_update 0", "ack 10"]
    );
}

fn brk_seq_003_the_same_start_three_times_in_one_tick_breaks_the_block_once() {
    let mut server = server();
    let stone = default_state(&mut server, STONE);
    let breaker = breaker_at(&mut server, GameMode::Creative, stone, NEAR);

    for sequence in [3, 4, 5] {
        server.queue(breaker.anchor, &start_action(NEAR, sequence));
    }

    let answer = answers(&ticks(&mut server, 2), &breaker, NEAR);
    assert_eq!(answer.breaker, ["block_update 0", "ack 5"]);
    assert_eq!(
        answer.watcher,
        [
            format!("level_event 2001 {}", stone.number()),
            "level_event 2001 0".to_owned(),
            "level_event 2001 0".to_owned(),
            "block_update 0".to_owned()
        ],
        "a later start of the tick finds the air that the first one left"
    );
}

fn brk_seq_001_requests_of_one_tick_get_one_ack_with_the_highest_sequence() {
    let mut server = server();
    let breaker = join(&mut server, GameMode::Creative);

    server.queue(breaker.anchor, &start_action(BlockPos::new(2, 0, 0), 31));
    server.queue(breaker.anchor, &start_action(BlockPos::new(2, 0, 1), 30));

    let acks: Vec<i32> = ticks(&mut server, 2)
        .iter()
        .filter_map(|out| match out {
            Out::Ack(ack) => Some(ack.sequence),
            _ => None,
        })
        .collect();
    assert_eq!(acks, [31]);
}

fn level_events(out: &[Out], client: Client) -> Vec<(BlockPos, i32)> {
    out.iter()
        .filter_map(|out| match (out, client) {
            (Out::Packet(packet), Client::Breaker(session))
                if matches!(packet.target, PacketTarget::SinglePlayer(target) if target == session) =>
            {
                Some(&packet.data)
            }
            (Out::Change(change), Client::Breaker(session)) if hears(session, change) => {
                Some(&change.payload)
            }
            (Out::Change(change), Client::Watcher) if hears(WATCHER, change) => Some(&change.payload),
            _ => None,
        })
        .filter_map(|payload| match payload {
            PacketPayload::LevelEvent(event) => Some((event.pos, event.effect_data)),
            _ => None,
        })
        .collect()
}

struct Part {
    pos: BlockPos,
    state: BlockStateId,
}

fn assert_pair_breaks(
    server: &mut PlayServer,
    breaker: &Breaker,
    main: Part,
    other: Part,
    hit_main: bool,
    after: BlockStateId,
) {
    place(server, breaker, main.pos, main.state);
    place(server, breaker, other.pos, other.state);
    let hit = if hit_main { main.pos } else { other.pos };

    let out = send(server, breaker, &start_action(hit, 5));

    let update = format!("section_blocks_update {}", after.number());
    let ack = "ack 5".to_owned();
    let main_event = (main.pos, i32::from(main.state.number()));
    let other_event = (other.pos, i32::from(other.state.number()));
    assert_eq!(
        level_events(&out, Client::Breaker(breaker.session)),
        [main_event],
        "the breaker gets the event of the main part only"
    );
    assert_eq!(
        answer_for(&out, Client::Breaker(breaker.session), other.pos),
        [update.clone(), ack]
    );

    let order = if hit_main {
        vec![main_event, other_event, main_event]
    } else {
        vec![other_event, main_event]
    };
    assert_eq!(level_events(&out, Client::Watcher), order);
    assert_eq!(
        answer_for(&out, Client::Watcher, other.pos),
        [format!("level_event 2001 {}", other.state.number()), update]
    );
}

fn upper_and_lower(server: &mut PlayServer, block: &str) -> (Part, Part) {
    (
        Part {
            pos: NEAR + IVec3::Y,
            state: part_state(server, block, &[("half", "upper")]),
        },
        Part {
            pos: NEAR,
            state: part_state(server, block, &[("half", "lower")]),
        },
    )
}

fn brk_prt_001_breaking_either_half_of_a_tall_block_removes_both() {
    let mut server = looting_server();
    let breaker = breaker_at(&mut server, GameMode::Creative, BlockStateId::AIR, NEAR);
    for block in [
        "minecraft:tall_grass",
        "minecraft:sunflower",
        "minecraft:oak_door",
        "minecraft:small_dripleaf",
    ] {
        for hit_main in [true, false] {
            let (main, other) = upper_and_lower(&mut server, block);
            assert_pair_breaks(
                &mut server,
                &breaker,
                main,
                other,
                hit_main,
                BlockStateId::AIR,
            );
        }
    }
}

fn brk_prt_001_breaking_either_part_of_a_bed_removes_both() {
    let mut server = looting_server();
    let breaker = breaker_at(&mut server, GameMode::Creative, BlockStateId::AIR, NEAR);
    for (facing, offset) in [
        ("south", IVec3::Z),
        ("north", IVec3::NEG_Z),
        ("east", IVec3::X),
        ("west", IVec3::NEG_X),
    ] {
        for hit_main in [true, false] {
            let foot = part_state(
                &mut server,
                "minecraft:red_bed",
                &[("part", "foot"), ("facing", facing)],
            );
            let head = part_state(
                &mut server,
                "minecraft:red_bed",
                &[("part", "head"), ("facing", facing)],
            );
            assert_pair_breaks(
                &mut server,
                &breaker,
                Part {
                    pos: NEAR,
                    state: foot,
                },
                Part {
                    pos: NEAR + offset,
                    state: head,
                },
                hit_main,
                BlockStateId::AIR,
            );
        }
    }
}

fn brk_prt_001_a_half_breaks_without_a_block_that_is_not_its_pair() {
    for (block, values, answer) in [
        (STONE, &[][..], &["ack 5"][..]),
        (
            "minecraft:oak_door",
            &[("half", "lower")],
            &["section_blocks_update 0", "ack 5"],
        ),
    ] {
        let mut server = looting_server();
        let below = part_state(&mut server, block, values);
        let upper = part_state(&mut server, "minecraft:tall_grass", &[("half", "upper")]);
        let above = NEAR + IVec3::Y;
        let breaker = breaker_at(&mut server, GameMode::Creative, below, NEAR);
        place(&mut server, &breaker, above, upper);

        let out = send(&mut server, &breaker, &start_action(above, 5));

        assert_eq!(answers(&out, &breaker, NEAR).breaker, answer, "{block}");
        assert_eq!(
            level_events(&out, Client::Watcher),
            [(above, i32::from(upper.number()))],
            "{block}: the block below loses its support and is no part of the break"
        );
    }
}

fn a_pair_across_two_sections_gets_one_block_update_for_each() {
    let upper_pos = BlockPos::new(10, 64, 8);
    let lower_pos = BlockPos::new(10, 63, 8);
    let mut server = looting_server();
    let upper = part_state(&mut server, "minecraft:oak_door", &[("half", "upper")]);
    let lower = part_state(&mut server, "minecraft:oak_door", &[("half", "lower")]);
    let breaker = breaker_at(&mut server, GameMode::Creative, upper, upper_pos);
    place(&mut server, &breaker, lower_pos, lower);

    let out = send(&mut server, &breaker, &start_action(lower_pos, 5));

    assert_eq!(
        answers(&out, &breaker, upper_pos).breaker,
        [
            format!("level_event 2001 {}", upper.number()),
            "block_update 0".to_owned(),
            "ack 5".to_owned()
        ]
    );
    assert_eq!(
        answers(&out, &breaker, lower_pos).breaker,
        ["block_update 0", "ack 5"]
    );
}

fn blocks_of_one_section_that_change_to_different_states_carry_each_state() {
    let mut server = server();
    let stone = default_state(&mut server, STONE);
    let dirt = default_state(&mut server, "minecraft:dirt");
    let breaker = breaker_at(&mut server, GameMode::Creative, BlockStateId::AIR, NEAR);
    let other = NEAR + IVec3::X;
    for (pos, state) in [(NEAR, stone), (other, dirt)] {
        write_block(server.world(), pos, state, BlockUpdateFlags::all());
    }

    let out = ticks(&mut server, 2);

    assert_eq!(
        answers(&out, &breaker, NEAR).watcher,
        [format!("section_blocks_update {}", stone.number())]
    );
    assert_eq!(
        answers(&out, &breaker, other).watcher,
        [format!("section_blocks_update {}", dirt.number())]
    );
}

fn block_entity_at(server: &mut PlayServer, breaker: &Breaker, pos: BlockPos) -> Entity {
    let world = server.world();
    let section = world
        .get::<SectionIndex>(breaker.dimension)
        .unwrap()
        .get(SectionPos::from(pos))
        .unwrap();
    world
        .spawn((
            BlockEntity(
                SavedBlockEntity::from_typed(TypedBlockEntity::chest(pos, "loot".to_owned(), 0))
                    .unwrap(),
            ),
            BlockEntityInSection(section),
        ))
        .id()
}

fn exists(server: &mut PlayServer, entity: Entity) -> bool {
    server.world().get_entity(entity).is_ok()
}

fn a_broken_block_takes_only_its_own_block_entity() {
    let mut server = server();
    let chest = default_state(&mut server, "minecraft:chest");
    let breaker = breaker_at(&mut server, GameMode::Creative, chest, NEAR);
    let other = NEAR + IVec3::X;
    place(&mut server, &breaker, other, chest);
    let broken = block_entity_at(&mut server, &breaker, NEAR);
    let kept = block_entity_at(&mut server, &breaker, other);

    send(&mut server, &breaker, &start_action(NEAR, 5));

    assert!(!exists(&mut server, broken));
    assert!(exists(&mut server, kept));
}

fn a_broken_bed_takes_the_block_entity_of_both_parts() {
    let mut server = looting_server();
    let foot = part_state(
        &mut server,
        "minecraft:red_bed",
        &[("part", "foot"), ("facing", "south")],
    );
    let head = part_state(
        &mut server,
        "minecraft:red_bed",
        &[("part", "head"), ("facing", "south")],
    );
    let breaker = breaker_at(&mut server, GameMode::Creative, foot, NEAR);
    let head_pos = NEAR + IVec3::Z;
    place(&mut server, &breaker, head_pos, head);
    let of_foot = block_entity_at(&mut server, &breaker, NEAR);
    let of_head = block_entity_at(&mut server, &breaker, head_pos);

    send(&mut server, &breaker, &start_action(NEAR, 5));

    assert!(!exists(&mut server, of_foot));
    assert!(!exists(&mut server, of_head));
}

fn a_new_state_of_the_same_block_keeps_the_block_entity() {
    let mut server = server();
    let north = part_state(&mut server, "minecraft:chest", &[("facing", "north")]);
    let east = part_state(&mut server, "minecraft:chest", &[("facing", "east")]);
    let breaker = breaker_at(&mut server, GameMode::Creative, north, NEAR);
    let block_entity = block_entity_at(&mut server, &breaker, NEAR);

    place(&mut server, &breaker, NEAR, east);

    assert!(exists(&mut server, block_entity));
}

const DIRT: &str = "minecraft:dirt";
const BESIDE: BlockPos = BlockPos::new(10, 64, 9);

fn digger_at(server: &mut PlayServer, state: BlockStateId, pos: BlockPos) -> Breaker {
    let breaker = breaker_at(server, GameMode::Survival, state, pos);
    let player = server.player(breaker.anchor);
    server.world().get_mut::<OnGround>(player).unwrap().0 = true;
    breaker
}

fn step(server: &mut PlayServer, breaker: &Breaker, action: &ServerboundPlayerAction) -> Vec<Out> {
    server.queue(breaker.anchor, action);
    ticks(server, 1)
}

fn dig_to(server: &mut PlayServer, breaker: &Breaker, pos: BlockPos, count: usize) -> Vec<Out> {
    let mut out = step(server, breaker, &start_action(pos, 10));
    out.extend(ticks(server, count - 1));
    out
}

fn finish_action(pos: BlockPos) -> ServerboundPlayerAction {
    action(PlayerAction::StopDestroyBlock, pos, 11)
}

fn move_out_of_reach(server: &mut PlayServer, breaker: &Breaker) {
    let player = server.player(breaker.anchor);
    let mut transform = server.world().get_mut::<Transform>(player).unwrap();
    transform.translation.y += 10.0;
}

fn crack(breaker: &Breaker, stage: i8) -> String {
    format!(
        "block_destruction {} {stage}",
        player_network_id(breaker.session)
    )
}

fn cracks(out: &[Out]) -> Vec<(BlockPos, i8)> {
    out.iter()
        .filter_map(|out| match out {
            Out::Change(ColumnChange {
                payload: PacketPayload::BlockDestruction(destruction),
                ..
            }) => Some((destruction.pos, destruction.progress)),
            _ => None,
        })
        .collect()
}

fn brk_srv_001_a_start_begins_a_dig_with_the_face_of_the_request() {
    let mut server = server();
    let stone = default_state(&mut server, STONE);
    let breaker = digger_at(&mut server, stone, NEAR);
    let start = ServerboundPlayerAction {
        direction: Direction::North,
        ..start_action(NEAR, 10)
    };

    let answer = answers(&step(&mut server, &breaker, &start), &breaker, NEAR);

    assert_eq!(answer.breaker, ["level_event 2019 2", "ack 10"]);
    assert_eq!(
        answer.watcher,
        [crack(&breaker, 0), "level_event 2019 2".to_owned()]
    );
}

fn brk_srv_003_a_start_at_a_new_position_replaces_the_dig() {
    let mut server = server();
    let stone = default_state(&mut server, STONE);
    let breaker = digger_at(&mut server, stone, NEAR);
    place(&mut server, &breaker, BESIDE, stone);
    dig_to(&mut server, &breaker, NEAR, 2);

    let out = send(&mut server, &breaker, &start_action(BESIDE, 11));

    let old = answers(&out, &breaker, NEAR);
    assert_eq!(
        old.breaker,
        [
            format!("block_update {}", stone.number()),
            "ack 11".to_owned()
        ]
    );
    assert_eq!(old.watcher, Vec::<String>::new());
    assert_eq!(
        answers(&out, &breaker, BESIDE).watcher,
        [
            crack(&breaker, 0),
            "level_event 2019 1".to_owned(),
            "level_event 2019 1".to_owned()
        ]
    );
}

fn brk_srv_004_each_tick_sends_a_hit_event_and_each_new_stage() {
    let mut server = server();
    let stone = default_state(&mut server, STONE);
    let breaker = digger_at(&mut server, stone, NEAR);
    let mut stages = Vec::new();

    server.queue(breaker.anchor, &start_action(NEAR, 10));
    for count in 1..=31 {
        let out = ticks(&mut server, 1);
        let answer = answers(&out, &breaker, NEAR);
        let hit = if [4, 8, 12, 16, 20, 24, 28].contains(&count) {
            "level_event 2020 1"
        } else {
            "level_event 2019 1"
        };
        assert_eq!(answer.breaker[0], hit, "tick count {count}");
        assert_eq!(answer.watcher.last().unwrap(), hit, "tick count {count}");
        stages.extend(cracks(&out).into_iter().map(|(_, stage)| (count, stage)));
    }

    let [(1, 0), (first, 1), (30, 2)] = stages[..] else {
        panic!("the stages were {stages:?}");
    };
    assert!((14..=15).contains(&first), "the stage 1 came at {first}");
}

fn brk_srv_005_the_stages_pass_9_and_the_hit_events_stop_above_a_progress_of_1() {
    let mut server = server();
    let dirt = default_state(&mut server, DIRT);
    let breaker = digger_at(&mut server, dirt, NEAR);
    let mut stages = Vec::new();

    server.queue(breaker.anchor, &start_action(NEAR, 10));
    for count in 1..=19 {
        let out = ticks(&mut server, 1);
        stages.extend(cracks(&out).into_iter().map(|(_, stage)| stage));
        let stage = *stages.last().unwrap();
        let hit = !level_events(&out, Client::Watcher).is_empty();
        if stage != 10 {
            assert_eq!(hit, stage < 10, "tick count {count}, stage {stage}");
        }
    }

    assert_eq!(stages, (0..=13).collect::<Vec<i8>>());
}

fn aborted(server: &mut PlayServer, breaker: &Breaker, at: BlockPos) -> Vec<(BlockPos, i8)> {
    let abort = action(PlayerAction::AbortDestroyBlock, at, 0);
    let out = send(server, breaker, &abort);
    assert_eq!(answers(&out, breaker, NEAR).breaker, ["ack 0"]);
    cracks(&out)
}

fn brk_srv_006_an_abort_ends_the_dig_and_removes_the_cracks() {
    let mut server = server();
    let stone = default_state(&mut server, STONE);
    let breaker = digger_at(&mut server, stone, NEAR);

    dig_to(&mut server, &breaker, NEAR, 2);
    assert_eq!(aborted(&mut server, &breaker, NEAR), [(NEAR, -1)]);
    dig_to(&mut server, &breaker, NEAR, 2);
    assert_eq!(
        aborted(&mut server, &breaker, BESIDE),
        [(NEAR, -1), (BESIDE, -1)]
    );
    assert_eq!(
        aborted(&mut server, &breaker, NEAR),
        [(NEAR, -1)],
        "with no dig"
    );
}

fn brk_srv_007_a_face_change_sets_the_face_of_the_dig_from_any_position() {
    let mut server = server();
    let stone = default_state(&mut server, STONE);
    let breaker = digger_at(&mut server, stone, NEAR);
    let change = ServerboundPlayerAction {
        direction: Direction::South,
        ..action(PlayerAction::ChangeDestroyDirection, BESIDE, 0)
    };

    let idle = answers(&send(&mut server, &breaker, &change), &breaker, NEAR);
    assert_eq!(idle.breaker, ["ack 0"], "with no dig");
    assert_eq!(idle.watcher, Vec::<String>::new(), "with no dig");

    dig_to(&mut server, &breaker, NEAR, 2);
    let answer = answers(&send(&mut server, &breaker, &change), &breaker, NEAR);
    assert_eq!(
        answer.breaker,
        ["level_event 2019 3", "ack 0", "level_event 2020 3"]
    );
    assert_eq!(answer.watcher, ["level_event 2019 3", "level_event 2020 3"]);
}

fn brk_srv_008_a_finish_at_a_progress_of_0_7_breaks_the_block() {
    let mut server = server();
    let dirt = default_state(&mut server, DIRT);
    let breaker = digger_at(&mut server, dirt, NEAR);
    dig_to(&mut server, &breaker, NEAR, 10);

    let out = send(&mut server, &breaker, &finish_action(NEAR));

    let answer = answers(&out, &breaker, NEAR);
    assert_eq!(answer.breaker, ["block_update 0", "ack 11"]);
    assert_eq!(
        answer.watcher,
        [
            crack(&breaker, -1),
            format!("level_event 2001 {}", dirt.number()),
            "block_update 0".to_owned()
        ]
    );
}

fn brk_srv_009_an_early_finish_breaks_the_block_when_the_progress_reaches_1() {
    let mut server = server();
    let dirt = default_state(&mut server, DIRT);
    let breaker = digger_at(&mut server, dirt, NEAR);
    dig_to(&mut server, &breaker, NEAR, 9);

    let mut out = step(&mut server, &breaker, &finish_action(NEAR));
    out.extend(ticks(&mut server, 7));

    let answer = answers(&out, &breaker, NEAR);
    assert_eq!(answer.breaker, ["ack 11", "block_update 0"]);
    assert_eq!(
        answer.watcher,
        [
            crack(&breaker, 7),
            crack(&breaker, 8),
            crack(&breaker, 9),
            crack(&breaker, 10),
            format!("level_event 2001 {}", dirt.number()),
            "block_update 0".to_owned()
        ]
    );
}

fn brk_srv_009_a_new_dig_and_the_delayed_break_both_do_their_steps() {
    let mut server = server();
    let stone = default_state(&mut server, STONE);
    let breaker = digger_at(&mut server, stone, NEAR);
    place(&mut server, &breaker, BESIDE, stone);
    dig_to(&mut server, &breaker, NEAR, 5);
    step(&mut server, &breaker, &finish_action(NEAR));
    step(&mut server, &breaker, &start_action(BESIDE, 12));

    let mut out = step(&mut server, &breaker, &finish_action(BESIDE));
    out.extend(ticks(&mut server, 8));

    assert_eq!(
        level_events(&out, Client::Watcher),
        [(BESIDE, 1); 9],
        "the dig goes on after its early finish"
    );
    assert_eq!(cracks(&out), [(NEAR, 1)], "the delayed break goes on");
}

fn brk_srv_009_a_delayed_break_ends_when_its_block_changes() {
    let mut server = server();
    let dirt = default_state(&mut server, DIRT);
    let glass = default_state(&mut server, "minecraft:glass");
    let breaker = digger_at(&mut server, dirt, NEAR);
    dig_to(&mut server, &breaker, NEAR, 9);
    step(&mut server, &breaker, &finish_action(NEAR));
    place(&mut server, &breaker, NEAR, glass);

    let out = ticks(&mut server, 5);

    let answer = answers(&out, &breaker, NEAR);
    assert_eq!(answer.breaker, Vec::<String>::new());
    assert_eq!(answer.watcher, Vec::<String>::new());
}

fn brk_srv_017_a_delayed_break_in_creative_mode_drops_nothing() {
    let mut server = looting_server();
    let dirt = default_state(&mut server, DIRT);
    let breaker = digger_at(&mut server, dirt, NEAR);
    dig_to(&mut server, &breaker, NEAR, 9);
    step(&mut server, &breaker, &finish_action(NEAR));
    let player = server.player(breaker.anchor);
    server.set_game_mode(player, GameMode::Creative);

    let out = ticks(&mut server, 7);

    assert_eq!(
        answers(&out, &breaker, NEAR).breaker,
        ["block_update 0"],
        "the block breaks"
    );
    assert_eq!(item_entities(&mut server), []);
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum RefusedFinish {
    NoDig,
    AnotherPosition,
    OutOfReach,
}

fn brk_srv_010_a_refused_finish_gets_only_the_ack_and_the_dig_continues() {
    for case in [
        RefusedFinish::NoDig,
        RefusedFinish::AnotherPosition,
        RefusedFinish::OutOfReach,
    ] {
        let mut server = server();
        let dirt = default_state(&mut server, DIRT);
        let breaker = digger_at(&mut server, dirt, NEAR);
        place(&mut server, &breaker, BESIDE, dirt);
        let mut stage = Vec::new();
        let mut hit = Vec::new();
        if case != RefusedFinish::NoDig {
            dig_to(&mut server, &breaker, NEAR, 12);
            stage.push(crack(&breaker, 9));
            hit.push("level_event 2019 1".to_owned());
        }
        if case == RefusedFinish::OutOfReach {
            move_out_of_reach(&mut server, &breaker);
        }
        let finish_at = if case == RefusedFinish::AnotherPosition {
            BESIDE
        } else {
            NEAR
        };

        let out = step(&mut server, &breaker, &finish_action(finish_at));

        let dug = answers(&out, &breaker, NEAR);
        assert_eq!(dug.watcher, [stage, hit.clone()].concat(), "{case:?}");
        assert_eq!(
            dug.breaker,
            [hit, vec!["ack 11".to_owned()]].concat(),
            "{case:?}"
        );
        assert_eq!(
            answers(&out, &breaker, BESIDE).watcher,
            Vec::<String>::new(),
            "{case:?}"
        );
    }
}

fn brk_srv_012_the_reach_is_5_5_blocks_in_survival_mode() {
    let mut server = server();
    let stone = default_state(&mut server, STONE);
    let breaker = digger_at(&mut server, stone, NEAR);
    let player = server.player(breaker.anchor);
    let dig = [crack(&breaker, 0), "level_event 2019 1".to_owned()];

    for (distance, watcher) in [
        (5.5, &[][..]),
        (5.51, &[]),
        (5.6, &[]),
        (5.4, &dig),
        (5.49, &dig),
    ] {
        let eye = NEAR.as_dvec3() + DVec3::new(-distance, 0.5, 0.5);
        server
            .world()
            .get_mut::<Transform>(player)
            .unwrap()
            .translation = eye - DVec3::new(0.0, 1.62, 0.0);

        let out = step(&mut server, &breaker, &start_action(NEAR, 10));

        let answer = answers(&out, &breaker, NEAR);
        assert_eq!(answer.watcher, watcher, "{distance}");
        assert_eq!(answer.breaker.last().unwrap(), "ack 10", "{distance}");
    }
}

fn atr_src_003_creative_mode_reaches_a_block_that_survival_mode_does_not() {
    let mut app = host_app::make_host_app();
    app.add_plugins((VanillaEntityAttributesPlugin, VanillaCreativeRangePlugin));
    let mut server = start(app);
    let stone = default_state(&mut server, STONE);
    let breaker = digger_at(&mut server, stone, NEAR);
    let player = server.player(breaker.anchor);
    let eye = NEAR.as_dvec3() + DVec3::new(-5.75, 0.5, 0.5);
    server
        .world()
        .get_mut::<Transform>(player)
        .unwrap()
        .translation = eye - DVec3::new(0.0, 1.62, 0.0);

    server.set_game_mode(player, GameMode::Creative);
    ticks(&mut server, 1);
    let creative = send(&mut server, &breaker, &start_action(NEAR, 5));
    place(&mut server, &breaker, NEAR, stone);
    server.set_game_mode(player, GameMode::Survival);
    ticks(&mut server, 1);
    let survival = step(&mut server, &breaker, &start_action(NEAR, 10));

    assert_eq!(
        answers(&creative, &breaker, NEAR).breaker,
        ["block_update 0", "ack 5"]
    );
    let survival = answers(&survival, &breaker, NEAR);
    assert_eq!(survival.breaker, ["ack 10"]);
    assert_eq!(survival.watcher, Vec::<String>::new());
}

fn brk_srv_013_a_dig_ends_when_its_block_becomes_air() {
    let mut server = server();
    let stone = default_state(&mut server, STONE);
    let breaker = digger_at(&mut server, stone, NEAR);
    dig_to(&mut server, &breaker, NEAR, 6);

    let out = place(&mut server, &breaker, NEAR, BlockStateId::AIR);

    let mut watcher = answers(&out, &breaker, NEAR).watcher;
    watcher.retain(|line| !line.starts_with("level_event"));
    assert_eq!(watcher, [crack(&breaker, -1), "block_update 0".to_owned()]);
    let later = answers(&ticks(&mut server, 3), &breaker, NEAR);
    assert_eq!(later.breaker, Vec::<String>::new());
    assert_eq!(later.watcher, Vec::<String>::new());
}

fn brk_srv_013_a_dig_continues_at_the_rate_of_a_new_block() {
    let mut server = server();
    let stone = default_state(&mut server, STONE);
    let dirt = default_state(&mut server, DIRT);
    let breaker = digger_at(&mut server, stone, NEAR);
    dig_to(&mut server, &breaker, NEAR, 5);

    let mut out = place(&mut server, &breaker, NEAR, dirt);
    out.extend(ticks(&mut server, 7));

    assert_eq!(
        cracks(&out),
        [
            (NEAR, 1),
            (NEAR, 2),
            (NEAR, 3),
            (NEAR, 4),
            (NEAR, 5),
            (NEAR, 6)
        ]
    );
}

fn brk_srv_014_a_start_on_air_sends_the_stage_10_and_the_dig_ends() {
    let mut server = server();
    let breaker = digger_at(&mut server, BlockStateId::AIR, NEAR);

    let mut out = step(&mut server, &breaker, &start_action(NEAR, 10));
    out.extend(ticks(&mut server, 2));

    let answer = answers(&out, &breaker, NEAR);
    assert_eq!(answer.breaker, ["ack 10"]);
    assert_eq!(answer.watcher, [crack(&breaker, 10), crack(&breaker, -1)]);
}

fn brk_srv_015_a_start_at_the_position_of_the_dig_restarts_it() {
    let mut server = server();
    let stone = default_state(&mut server, STONE);
    let breaker = digger_at(&mut server, stone, NEAR);
    dig_to(&mut server, &breaker, NEAR, 2);

    let mut out = step(&mut server, &breaker, &start_action(NEAR, 11));
    out.extend(ticks(&mut server, 3));

    let answer = answers(&out, &breaker, NEAR);
    assert_eq!(
        answer.breaker,
        [
            format!("block_update {}", stone.number()).as_str(),
            "level_event 2019 1",
            "ack 11",
            "level_event 2019 1",
            "level_event 2019 1",
            "level_event 2020 1"
        ]
    );
    assert_eq!(answer.watcher[0], crack(&breaker, 0));
}

fn brk_srv_015_a_start_that_breaks_at_once_keeps_the_dig_at_another_position() {
    let mut server = server();
    let stone = default_state(&mut server, STONE);
    let grass = default_state(&mut server, "minecraft:short_grass");
    let breaker = digger_at(&mut server, stone, NEAR);
    place(&mut server, &breaker, BESIDE, grass);
    dig_to(&mut server, &breaker, NEAR, 2);

    let out = send(&mut server, &breaker, &start_action(BESIDE, 11));

    assert_eq!(
        answers(&out, &breaker, NEAR).breaker,
        ["level_event 2019 1", "ack 11", "level_event 2020 1"]
    );
    assert_eq!(
        answers(&out, &breaker, BESIDE).watcher,
        [
            format!("level_event 2001 {}", grass.number()),
            "block_update 0".to_owned()
        ]
    );
}

fn brk_srv_016_an_abort_out_of_reach_ends_the_dig() {
    let mut server = server();
    let stone = default_state(&mut server, STONE);
    let breaker = digger_at(&mut server, stone, NEAR);
    dig_to(&mut server, &breaker, NEAR, 2);
    move_out_of_reach(&mut server, &breaker);

    assert_eq!(aborted(&mut server, &breaker, NEAR), [(NEAR, -1)]);
    assert_eq!(aborted(&mut server, &breaker, NEAR), [], "with no dig");
}

fn looting_server() -> PlayServer {
    let mut app = host_app::make_host_app();
    app.insert_resource(test_item_table());
    app.add_plugins((
        VanillaBlocksPlugin,
        VanillaEntityPhysicsPlugin,
        VanillaItemEntityPlugin,
    ));
    start(app)
}

fn item_entities(server: &mut PlayServer) -> Vec<(Kind, u8)> {
    ticks(server, 1);
    let world = server.world();
    let mut items = world.query_filtered::<(&Kind, &Count), With<Dropped>>();
    items
        .iter(world)
        .map(|(&kind, count)| (kind, count.get()))
        .collect()
}

fn one(item: Item) -> [(Kind, u8); 1] {
    [(Kind(item.id().number()), 1)]
}

fn brk_loot_001_a_survival_break_drops_its_block_table_as_item_entities() {
    let mut server = looting_server();
    let dandelion = default_state(&mut server, "minecraft:dandelion");

    break_at(&mut server, GameMode::Survival, dandelion, NEAR);

    assert_eq!(item_entities(&mut server), one(Item::Dandelion));
}

fn loot_src_006_a_peony_broken_at_either_part_drops_one_peony() {
    for broken in [NEAR + IVec3::Y, NEAR] {
        let mut server = looting_server();
        let lower = part_state(&mut server, "minecraft:peony", &[("half", "lower")]);
        let upper = part_state(&mut server, "minecraft:peony", &[("half", "upper")]);
        let breaker = breaker_at(&mut server, GameMode::Survival, lower, NEAR);
        place(&mut server, &breaker, NEAR + IVec3::Y, upper);

        send(&mut server, &breaker, &start_action(broken, 5));

        assert_eq!(item_entities(&mut server), one(Item::Peony), "{broken:?}");
    }
}

fn loot_src_006_breaking_either_part_of_a_door_or_bed_drops_one_item() {
    for (name, item, property, first, second, offset) in [
        (
            "minecraft:oak_door",
            Item::OakDoor,
            "half",
            "lower",
            "upper",
            IVec3::Y,
        ),
        (
            "minecraft:red_bed",
            Item::RedBed,
            "part",
            "foot",
            "head",
            IVec3::Z,
        ),
    ] {
        for hit in [NEAR, NEAR + offset] {
            let mut server = looting_server();
            let part = |server: &mut PlayServer, value| {
                part_state(server, name, &[(property, value), ("facing", "south")])
            };
            let main = part(&mut server, first);
            let other = part(&mut server, second);
            let breaker = digger_at(&mut server, main, NEAR);
            place(&mut server, &breaker, NEAR + offset, other);
            dig_to(&mut server, &breaker, hit, 90);
            send(&mut server, &breaker, &finish_action(hit));
            assert_eq!(item_entities(&mut server), one(item), "{name} {hit:?}");
        }
    }
}

fn brk_prt_003_a_creative_break_of_the_upper_part_of_a_peony_drops_nothing() {
    let mut server = looting_server();
    let lower = part_state(&mut server, "minecraft:peony", &[("half", "lower")]);
    let upper = part_state(&mut server, "minecraft:peony", &[("half", "upper")]);
    let above = NEAR + IVec3::Y;
    let breaker = breaker_at(&mut server, GameMode::Creative, lower, NEAR);
    place(&mut server, &breaker, above, upper);

    send(&mut server, &breaker, &start_action(above, 5));

    assert_eq!(item_entities(&mut server), []);
}

fn brk_drp_001_a_creative_break_drops_nothing() {
    let mut server = looting_server();
    let dandelion = default_state(&mut server, "minecraft:dandelion");

    break_at(&mut server, GameMode::Creative, dandelion, NEAR);

    assert_eq!(item_entities(&mut server), []);
}

fn loot_out_003_no_item_entity_appears_while_block_drops_is_off() {
    let mut server = looting_server();
    server
        .world()
        .resource_mut::<GameRules>()
        .set(GameRule::BlockDrops, 0);
    let dandelion = default_state(&mut server, "minecraft:dandelion");

    break_at(&mut server, GameMode::Survival, dandelion, NEAR);

    assert_eq!(item_entities(&mut server), []);
}

#[derive(Resource, Default)]
struct Destroyed(Vec<(BlockPos, BlockStateId, Option<Entity>)>);

fn clear_stacks(mut drops: On<BlockDestroyDrops>) {
    drops.stacks.retain(|_| false);
}

fn add_a_feather(mut drops: On<BlockDestroyDrops>, mut commands: Commands) {
    let feather = ItemStack::new(Kind(Item::Feather.id().number()), Count::ONE);
    drops.stacks.push(commands.spawn_stack(feather).id());
}

fn add_a_feather_then_clear(mut drops: On<BlockDestroyDrops>, mut commands: Commands) {
    let feather = ItemStack::new(Kind(Item::Feather.id().number()), Count::ONE);
    drops.stacks.push(commands.spawn_stack(feather).id());
    drops.stacks.retain(|_| false);
}

fn double_the_count(drops: On<BlockDestroyDrops>, mut commands: Commands) {
    for &stack in &drops.stacks {
        commands.entity(stack).insert(Count::new(2).unwrap());
    }
}

fn an_observer_edits_the_stacks_of_a_broken_block() {
    type Watch = fn(&mut bevy_ecs::world::World);
    let dandelion_and = |count| (Kind(Item::Dandelion.id().number()), count);
    let feather = (Kind(Item::Feather.id().number()), 1);
    let cases: [(&str, &str, Watch, Vec<(Kind, u8)>); 5] = [
        (
            "add to a block that rolls nothing",
            "minecraft:glass",
            |world| {
                world.add_observer(add_a_feather);
            },
            vec![feather],
        ),
        (
            "clear",
            "minecraft:dandelion",
            |world| {
                world.add_observer(clear_stacks);
            },
            vec![],
        ),
        (
            "add",
            "minecraft:dandelion",
            |world| {
                world.add_observer(add_a_feather);
            },
            vec![dandelion_and(1), feather],
        ),
        (
            "change",
            "minecraft:dandelion",
            |world| {
                world.add_observer(double_the_count);
            },
            vec![dandelion_and(2)],
        ),
        (
            "add then clear",
            "minecraft:dandelion",
            |world| {
                world.add_observer(add_a_feather_then_clear);
            },
            vec![],
        ),
    ];
    for (name, block, watch, mut expected) in cases {
        let mut server = looting_server();
        watch(server.world());
        let block = default_state(&mut server, block);

        breaker_at(&mut server, GameMode::Survival, block, NEAR);
        server
            .world()
            .commands()
            .apply_blocks(BlockTurn::Break(BlockBreak {
                pos: NEAR,
                breaker: None,
                drops: true,
                expected: None,
            }));
        server.world().flush();
        ticks(&mut server, 1);

        let mut items = item_entities(&mut server);
        items.sort_by_key(|(kind, _)| kind.0);
        expected.sort_by_key(|(kind, _)| kind.0);
        assert_eq!(items, expected, "{name}");
        let world = server.world();
        let stacks = world.query::<&Kind>().iter(world).count();
        assert_eq!(stacks, expected.len(), "{name}");
    }
}

fn a_block_destroyed_by_a_neighbour_update_sends_the_drops_event() {
    let mut server = looting_server();
    let dirt = default_state(&mut server, "minecraft:dirt");
    let dandelion = default_state(&mut server, "minecraft:dandelion");
    let below = NEAR - IVec3::Y;
    let breaker = breaker_at(&mut server, GameMode::Survival, dirt, below);
    place(&mut server, &breaker, NEAR, dandelion);
    server.world().init_resource::<Destroyed>();
    server.world().add_observer(
        |drops: On<BlockDestroyDrops>, mut destroyed: ResMut<Destroyed>| {
            destroyed.0.push((drops.at, drops.state, drops.breaker));
        },
    );

    server
        .world()
        .commands()
        .apply_blocks(BlockTurn::set(below, BlockStateId::AIR));
    server.world().flush();
    ticks(&mut server, 1);

    assert_eq!(
        server.world().resource::<Destroyed>().0,
        [(NEAR, dandelion, None)]
    );
    assert_eq!(item_entities(&mut server), one(Item::Dandelion));
}

fn a_break_with_no_breaker_drops_its_loot_and_each_near_player_gets_the_effect() {
    let mut server = looting_server();
    let stone = default_state(&mut server, STONE);
    let near = breaker_at(&mut server, GameMode::Survival, stone, NEAR);

    server
        .world()
        .commands()
        .apply_blocks(BlockTurn::Break(BlockBreak {
            pos: NEAR,
            breaker: None,
            drops: true,
            expected: None,
        }));
    server.world().flush();

    let answer = answers(&ticks(&mut server, 2), &near, NEAR);
    let effect = format!("level_event 2001 {}", stone.number());
    assert_eq!(answer.breaker, [effect.as_str(), "block_update 0"]);
    assert_eq!(answer.watcher, [effect.as_str(), "block_update 0"]);
    assert_eq!(item_entities(&mut server), one(Item::Cobblestone));
}

#[test]
fn break_packet_order() {
    let mut failed = Vec::new();
    run_case(
        &mut failed,
        brk_brk_001_003_009_srv_002_a_block_that_breaks_at_once_gives_its_event_and_the_new_state,
    );
    run_case(
        &mut failed,
        brk_ack_002_air_gets_only_the_ack_and_an_observer_gets_a_level_event,
    );
    rows_hold(failed);
}

#[test]
fn refused_break_answers() {
    let mut failed = Vec::new();
    run_case(
        &mut failed,
        brk_ref_001_adventure_and_spectator_modes_get_the_current_state_and_then_the_ack,
    );
    run_case(
        &mut failed,
        brk_ref_001_each_action_above_the_height_limit_gets_void_air_and_then_the_ack,
    );
    run_case(&mut failed, brk_ord_001_reach_comes_before_the_game_mode);
    run_case(
        &mut failed,
        brk_ord_001_an_abort_out_of_reach_gets_only_the_ack,
    );
    run_case(
        &mut failed,
        brk_ord_001_below_the_height_limit_adventure_mode_gets_void_air,
    );
    run_case(
        &mut failed,
        brk_ord_002_below_the_height_limit_an_observer_gets_a_level_event_of_void_air,
    );
    run_case(
        &mut failed,
        brk_srv_012_range_modifier_allows_break_beyond_base_reach,
    );
    run_case(
        &mut failed,
        atr_src_003_creative_mode_reaches_a_block_that_survival_mode_does_not,
    );
    run_case(
        &mut failed,
        a_stop_in_adventure_mode_does_not_send_the_block,
    );
    rows_hold(failed);
}

#[test]
fn requests_of_one_tick() {
    let mut failed = Vec::new();
    run_case(
        &mut failed,
        brk_req_002_a_change_and_a_stop_get_only_the_ack,
    );
    run_case(
        &mut failed,
        brk_req_002_an_abort_gets_the_ack_and_an_observer_gets_a_destruction_of_255,
    );
    run_case(
        &mut failed,
        brk_seq_001_requests_of_one_tick_get_one_ack_with_the_highest_sequence,
    );
    run_case(
        &mut failed,
        brk_seq_003_a_start_a_stop_and_an_abort_in_one_tick_break_with_one_ack,
    );
    run_case(
        &mut failed,
        brk_seq_003_the_same_start_three_times_in_one_tick_breaks_the_block_once,
    );
    run_case(
        &mut failed,
        brk_seq_005_a_negative_sequence_breaks_the_block_and_closes_the_connection,
    );
    rows_hold(failed);
}

#[test]
fn two_part_blocks() {
    let mut failed = Vec::new();
    run_case(
        &mut failed,
        brk_prt_001_breaking_either_half_of_a_tall_block_removes_both,
    );
    run_case(
        &mut failed,
        brk_prt_001_breaking_either_part_of_a_bed_removes_both,
    );
    run_case(
        &mut failed,
        brk_prt_001_a_half_breaks_without_a_block_that_is_not_its_pair,
    );
    run_case(
        &mut failed,
        a_pair_across_two_sections_gets_one_block_update_for_each,
    );
    run_case(
        &mut failed,
        blocks_of_one_section_that_change_to_different_states_carry_each_state,
    );
    rows_hold(failed);
}

#[test]
fn block_entities_on_change() {
    let mut failed = Vec::new();
    run_case(&mut failed, a_broken_block_takes_only_its_own_block_entity);
    run_case(
        &mut failed,
        a_broken_bed_takes_the_block_entity_of_both_parts,
    );
    run_case(
        &mut failed,
        a_new_state_of_the_same_block_keeps_the_block_entity,
    );
    rows_hold(failed);
}

#[test]
fn fluids_and_water_holders() {
    let mut failed = Vec::new();
    run_case(
        &mut failed,
        brk_ack_003_a_block_that_holds_water_changes_to_a_water_source,
    );
    run_case(&mut failed, brk_ack_004_a_fluid_at_a_level_up_to_8_stays);
    run_case(
        &mut failed,
        brk_ack_005_a_fluid_above_level_8_changes_to_level_8,
    );
    rows_hold(failed);
}

#[test]
fn dig_lifecycle() {
    let mut failed = Vec::new();
    run_case(
        &mut failed,
        brk_srv_001_a_start_begins_a_dig_with_the_face_of_the_request,
    );
    run_case(
        &mut failed,
        brk_srv_003_a_start_at_a_new_position_replaces_the_dig,
    );
    run_case(
        &mut failed,
        brk_srv_004_each_tick_sends_a_hit_event_and_each_new_stage,
    );
    run_case(
        &mut failed,
        brk_srv_005_the_stages_pass_9_and_the_hit_events_stop_above_a_progress_of_1,
    );
    run_case(
        &mut failed,
        brk_srv_006_an_abort_ends_the_dig_and_removes_the_cracks,
    );
    run_case(
        &mut failed,
        brk_srv_007_a_face_change_sets_the_face_of_the_dig_from_any_position,
    );
    run_case(
        &mut failed,
        brk_srv_008_a_finish_at_a_progress_of_0_7_breaks_the_block,
    );
    run_case(
        &mut failed,
        brk_srv_009_an_early_finish_breaks_the_block_when_the_progress_reaches_1,
    );
    run_case(
        &mut failed,
        brk_srv_009_a_new_dig_and_the_delayed_break_both_do_their_steps,
    );
    run_case(
        &mut failed,
        brk_srv_009_a_delayed_break_ends_when_its_block_changes,
    );
    run_case(
        &mut failed,
        brk_srv_010_a_refused_finish_gets_only_the_ack_and_the_dig_continues,
    );
    run_case(
        &mut failed,
        brk_srv_012_the_reach_is_5_5_blocks_in_survival_mode,
    );
    run_case(
        &mut failed,
        brk_srv_013_a_dig_ends_when_its_block_becomes_air,
    );
    run_case(
        &mut failed,
        brk_srv_013_a_dig_continues_at_the_rate_of_a_new_block,
    );
    run_case(
        &mut failed,
        brk_srv_014_a_start_on_air_sends_the_stage_10_and_the_dig_ends,
    );
    run_case(
        &mut failed,
        brk_srv_015_a_start_at_the_position_of_the_dig_restarts_it,
    );
    run_case(
        &mut failed,
        brk_srv_015_a_start_that_breaks_at_once_keeps_the_dig_at_another_position,
    );
    run_case(&mut failed, brk_srv_016_an_abort_out_of_reach_ends_the_dig);
    run_case(
        &mut failed,
        brk_srv_017_a_delayed_break_in_creative_mode_drops_nothing,
    );
    rows_hold(failed);
}

#[test]
fn break_drops() {
    let mut failed = Vec::new();
    run_case(
        &mut failed,
        brk_loot_001_a_survival_break_drops_its_block_table_as_item_entities,
    );
    run_case(
        &mut failed,
        loot_src_006_a_peony_broken_at_either_part_drops_one_peony,
    );
    run_case(
        &mut failed,
        loot_src_006_breaking_either_part_of_a_door_or_bed_drops_one_item,
    );
    run_case(
        &mut failed,
        brk_prt_003_a_creative_break_of_the_upper_part_of_a_peony_drops_nothing,
    );
    run_case(&mut failed, brk_drp_001_a_creative_break_drops_nothing);
    run_case(
        &mut failed,
        loot_out_003_no_item_entity_appears_while_block_drops_is_off,
    );
    run_case(&mut failed, an_observer_edits_the_stacks_of_a_broken_block);
    run_case(
        &mut failed,
        a_block_destroyed_by_a_neighbour_update_sends_the_drops_event,
    );
    run_case(
        &mut failed,
        a_break_with_no_breaker_drops_its_loot_and_each_near_player_gets_the_effect,
    );
    rows_hold(failed);
}
